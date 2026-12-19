//! Windows 平台集成：命名管道单实例、托盘常驻、全局快捷键与开机自启。
//!
//! 托盘/热键在独立隐藏窗口线程中处理消息循环，通过 channel 将 UI 事件送回主线程。
//! 本模块仅在 Windows 目标编译。

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use eframe::egui;
use transgo_core::config::EffectiveHotkeys;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, GENERIC_WRITE, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, LRESULT,
    WPARAM,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, OPEN_EXISTING,
    PIPE_ACCESS_INBOUND,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, LoadIconW,
    PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow, TrackPopupMenu,
    TranslateMessage, HICON, IDI_APPLICATION, MF_CHECKED, MF_STRING, MSG, TPM_RETURNCMD, WM_APP,
    WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP,
    WNDCLASSW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{MF_POPUP, TPM_RIGHTBUTTON};

use super::{decode_message, encode_message, AppMessage, HandleExt};

const TRAY_UID: u32 = 1;
const WM_TRAY: u32 = WM_APP + 1;
const WM_CMD_REHOTKEY: u32 = WM_APP + 2;
const WM_CMD_QUIT: u32 = WM_APP + 3;
const CMD_OPEN: u32 = 1001;
const CMD_TRANSLATE_CLIP: u32 = 1002;
const CMD_COMPARE_CLIP: u32 = 1003;
const CMD_HISTORY: u32 = 1004;
const CMD_SETTINGS: u32 = 1005;
const CMD_AUTOSTART: u32 = 1006;
const CMD_EXIT: u32 = 1007;
const HOTKEY_ID_SUMMON: i32 = 1;
const HOTKEY_ID_PASTE: i32 = 2;

static MSG_TX: Mutex<Option<Sender<AppMessage>>> = Mutex::new(None);
static WAKE_CTX: Mutex<Option<Arc<Mutex<Option<egui::Context>>>>> = Mutex::new(None);
static PENDING_HOTKEYS: Mutex<Option<EffectiveHotkeys>> = Mutex::new(None);
static AUTOSTART_ON: AtomicBool = AtomicBool::new(false);
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static TRAY_ICON: AtomicIsize = AtomicIsize::new(0);

pub struct PlatformHandle {
    rx: Receiver<AppMessage>,
    ctx: Arc<Mutex<Option<egui::Context>>>,
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn pipe_name() -> Vec<u16> {
    wide("\\\\.\\pipe\\transgo-gui")
}

fn wake_ui() {
    if let Ok(guard) = WAKE_CTX.lock() {
        if let Some(ctx_arc) = guard.as_ref() {
            if let Some(ctx) = ctx_arc.lock().ok().and_then(|g| g.clone()) {
                ctx.request_repaint();
            }
        }
    }
}

fn send_msg(msg: AppMessage) {
    if let Ok(guard) = MSG_TX.lock() {
        if let Some(tx) = guard.as_ref() {
            let _ = tx.send(msg);
        }
    }
    wake_ui();
}

pub fn try_forward_existing(msg: &AppMessage) -> bool {
    let Some(encoded) = encode_message(msg) else {
        return false;
    };
    let name = pipe_name();
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_READ,
            null_mut(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return false;
    }
    let bytes = encoded.as_bytes();
    let mut written = 0u32;
    let ok = unsafe {
        WriteFile(
            handle,
            bytes.as_ptr(),
            bytes.len() as u32,
            &mut written,
            null_mut(),
        )
    } != 0
        && written as usize == bytes.len();
    unsafe { CloseHandle(handle) };
    ok
}

fn spawn_pipe_thread() {
    let name = pipe_name();
    thread::spawn(move || loop {
        let pipe: HANDLE = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                4096,
                4096,
                0,
                null_mut(),
            )
        };
        if pipe == INVALID_HANDLE_VALUE || pipe.is_null() {
            thread::sleep(Duration::from_millis(200));
            continue;
        }
        let connected = unsafe { ConnectNamedPipe(pipe, null_mut()) };
        // ERROR_PIPE_CONNECTED (535) 也算已连接
        let ok = connected != 0 || unsafe { GetLastError() } == 535;
        if ok {
            let mut buf = vec![0u8; 64 * 1024];
            let mut read = 0u32;
            let ok = unsafe {
                ReadFile(
                    pipe,
                    buf.as_mut_ptr(),
                    buf.len() as u32,
                    &mut read,
                    null_mut(),
                )
            } != 0;
            if ok && read > 0 {
                if let Ok(raw) = String::from_utf8(buf[..read as usize].to_vec()) {
                    let msg = decode_message(&raw).unwrap_or(AppMessage::Show);
                    send_msg(msg);
                }
            }
            unsafe {
                DisconnectNamedPipe(pipe);
                CloseHandle(pipe);
            }
        } else {
            unsafe { CloseHandle(pipe) };
        }
    });
}

fn hotkey_from_str(value: &str) -> Option<(u32, u32)> {
    let parts: Vec<&str> = value
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    let mut modifiers = 0u32;
    let mut vk: Option<u32> = None;
    for (i, part) in parts.iter().enumerate() {
        let lower = part.to_ascii_lowercase();
        if i + 1 < parts.len() {
            match lower.as_str() {
                "ctrl" | "control" => modifiers |= MOD_CONTROL,
                "alt" => modifiers |= MOD_ALT,
                "shift" => modifiers |= MOD_SHIFT,
                "meta" | "super" | "win" => modifiers |= MOD_WIN,
                _ => return None,
            }
        } else {
            let code = if lower.len() == 1 && lower.chars().all(|c| c.is_ascii_alphanumeric()) {
                lower.to_ascii_uppercase().as_bytes()[0] as u32
            } else if let Some(num) = lower.strip_prefix('f') {
                let n = num.parse::<u32>().ok()?;
                if (1..=24).contains(&n) {
                    0x70 + n - 1
                } else {
                    return None;
                }
            } else {
                match lower.as_str() {
                    "space" => 0x20,
                    "tab" => 0x09,
                    "enter" => 0x0D,
                    "backspace" => 0x08,
                    "escape" | "esc" => 0x1B,
                    "delete" => 0x2E,
                    "insert" => 0x2D,
                    "home" => 0x24,
                    "end" => 0x23,
                    "pageup" => 0x21,
                    "pagedown" => 0x22,
                    "up" => 0x26,
                    "down" => 0x28,
                    "left" => 0x25,
                    "right" => 0x27,
                    _ => return None,
                }
            };
            vk = Some(code);
        }
    }
    Some((modifiers, vk?))
}

fn register_current_hotkeys(hwnd: HWND) {
    unsafe {
        UnregisterHotKey(hwnd, HOTKEY_ID_SUMMON);
        UnregisterHotKey(hwnd, HOTKEY_ID_PASTE);
    }
    let Some(hotkeys) = PENDING_HOTKEYS.lock().ok().and_then(|g| g.clone()) else {
        return;
    };
    if !hotkeys.enabled {
        return;
    }
    if let Some(summon) = hotkeys.summon.as_deref() {
        if let Some((mods, vk)) = hotkey_from_str(summon) {
            unsafe {
                RegisterHotKey(hwnd, HOTKEY_ID_SUMMON, mods, vk);
            }
        }
    }
    if let Some(paste) = hotkeys.paste.as_deref() {
        if let Some((mods, vk)) = hotkey_from_str(paste) {
            unsafe {
                RegisterHotKey(hwnd, HOTKEY_ID_PASTE, mods, vk);
            }
        }
    }
}

/// 生成 16x16 单色线条托盘图标（气泡轮廓），在浅色/深色任务栏上自适应反色。
fn create_tray_icon(hinstance: windows_sys::Win32::Foundation::HINSTANCE) -> HICON {
    let rows: [u16; 16] = [
        0x0000, 0x0000, 0x1FF8, 0x1008, 0x1008, 0x1008, 0x1008, 0x1008, 0x1008, 0x1FF8, 0x0C00,
        0x0800, 0x0000, 0x0000, 0x0000, 0x0000,
    ];
    let and_bits = [0xFFu8; 32];
    let mut xor_bits = [0x00u8; 32];
    for (i, row) in rows.iter().enumerate() {
        // 1 位平面：AND 全 1 保留背景，XOR=1 在气泡线条处反色（深浅任务栏均可见）。
        xor_bits[i * 2] = (*row >> 8) as u8;
        xor_bits[i * 2 + 1] = *row as u8;
    }
    unsafe {
        CreateIcon(
            hinstance,
            16,
            16,
            1,
            1,
            and_bits.as_ptr(),
            xor_bits.as_ptr(),
        )
    }
}

fn build_menu(hwnd: HWND) -> windows_sys::Win32::UI::WindowsAndMessaging::HMENU {
    unsafe {
        let menu = CreatePopupMenu();
        let items: [(u32, &str, bool); 7] = [
            (CMD_OPEN, "打开翻译窗口 / Open transgo", false),
            (
                CMD_TRANSLATE_CLIP,
                "翻译剪贴板 / Translate clipboard",
                false,
            ),
            (
                CMD_COMPARE_CLIP,
                "翻译并对比 / Translate and compare",
                false,
            ),
            (CMD_HISTORY, "历史记录 / History", false),
            (CMD_SETTINGS, "设置… / Settings…", false),
            (
                CMD_AUTOSTART,
                "开机自启 / Launch at startup",
                AUTOSTART_ON.load(Ordering::Relaxed),
            ),
            (CMD_EXIT, "退出 / Exit", false),
        ];
        let _ = MF_POPUP;
        for (id, label, checked) in items {
            let text = wide(label);
            let flags = MF_STRING | if checked { MF_CHECKED } else { 0 };
            AppendMenuW(menu, flags, id as usize, text.as_ptr());
        }
        let _ = hwnd;
        menu
    }
}

fn show_tray_menu(hwnd: HWND) {
    unsafe {
        let menu = build_menu(hwnd);
        let mut pt = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        ) as u32;
        DestroyMenu(menu);
        match cmd {
            CMD_OPEN => send_msg(AppMessage::Show),
            CMD_TRANSLATE_CLIP => send_msg(AppMessage::TranslateClipboard { compare: false }),
            CMD_COMPARE_CLIP => send_msg(AppMessage::TranslateClipboard { compare: true }),
            CMD_HISTORY => send_msg(AppMessage::OpenHistory),
            CMD_SETTINGS => send_msg(AppMessage::OpenSettings),
            CMD_AUTOSTART => send_msg(AppMessage::ToggleAutostart),
            CMD_EXIT => send_msg(AppMessage::Quit),
            _ => {}
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_HOTKEY => {
                match wparam as i32 {
                    HOTKEY_ID_SUMMON => send_msg(AppMessage::HotkeySummon),
                    HOTKEY_ID_PASTE => send_msg(AppMessage::HotkeyPaste),
                    _ => {}
                }
                0
            }
            WM_TRAY => {
                let event = lparam as u32;
                if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                    send_msg(AppMessage::Show);
                } else if event == WM_RBUTTONUP {
                    show_tray_menu(hwnd);
                }
                0
            }
            WM_CMD_REHOTKEY => {
                register_current_hotkeys(hwnd);
                0
            }
            WM_CMD_QUIT => {
                DestroyWindow(hwnd);
                0
            }
            WM_COMMAND => 0,
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                nid.hWnd = hwnd;
                nid.uID = TRAY_UID;
                Shell_NotifyIconW(NIM_DELETE, &nid);
                let icon = TRAY_ICON.swap(0, Ordering::SeqCst);
                if icon != 0 {
                    DestroyIcon(icon as HICON);
                }
                UnregisterHotKey(hwnd, HOTKEY_ID_SUMMON);
                UnregisterHotKey(hwnd, HOTKEY_ID_PASTE);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

fn spawn_tray_thread(initial_hotkeys: EffectiveHotkeys) -> Result<(), String> {
    *PENDING_HOTKEYS.lock().unwrap() = Some(initial_hotkeys);
    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(0);
    thread::spawn(move || unsafe {
        let class_name = wide("transgo_tray_hidden");
        let hinstance = GetModuleHandleW(null());
        let wndclass = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            lpszClassName: class_name.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&wndclass);
        let title = wide("transgo");
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            hinstance,
            null_mut(),
        );
        if hwnd.is_null() {
            let _ = ready_tx.send(Err("创建托盘隐藏窗口失败".to_string()));
            return;
        }
        TRAY_HWND.store(hwnd as isize, Ordering::SeqCst);
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        let mut icon = create_tray_icon(hinstance);
        if icon.is_null() {
            icon = LoadIconW(null_mut(), IDI_APPLICATION);
        } else {
            TRAY_ICON.store(icon as isize, Ordering::SeqCst);
        }
        nid.hIcon = icon;
        for (dst, src) in nid.szTip.iter_mut().zip("transgo".encode_utf16()) {
            *dst = src;
        }
        if Shell_NotifyIconW(NIM_ADD, &nid) == 0 {
            let _ = ready_tx.send(Err("添加托盘图标失败".to_string()));
        } else {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
            register_current_hotkeys(hwnd);
            let _ = ready_tx.send(Ok(()));
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    ready_rx
        .recv_timeout(Duration::from_secs(3))
        .map_err(|_| "Windows 平台初始化超时".to_string())?
}

pub fn start(
    _initial_hidden: bool,
    hotkeys: &EffectiveHotkeys,
    autostart: bool,
) -> Result<PlatformHandle, String> {
    let (tx, rx) = mpsc::channel::<AppMessage>();
    let ctx: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    *MSG_TX.lock().unwrap() = Some(tx);
    *WAKE_CTX.lock().unwrap() = Some(ctx.clone());
    AUTOSTART_ON.store(autostart, Ordering::SeqCst);
    let _ = set_autostart_registry(autostart);
    spawn_pipe_thread();
    spawn_tray_thread(hotkeys.clone())?;
    Ok(PlatformHandle { rx, ctx })
}

fn autostart_command() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(format!("\"{}\" --tray", exe.display()))
}

fn set_autostart_registry(enabled: bool) -> Result<(), String> {
    const ERROR_FILE_NOT_FOUND: u32 = 2;
    unsafe {
        let subkey = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let value_name = wide("transgo");
        let mut key: HKEY = null_mut();
        if enabled {
            let res = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                null_mut(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                null_mut(),
                &mut key,
                null_mut(),
            );
            if res != 0 {
                return Err(format!("打开自启动注册表项失败：{res}"));
            }
            let result = (|| {
                let cmd = wide(&autostart_command()?);
                let bytes: &[u8] = std::slice::from_raw_parts(
                    cmd.as_ptr() as *const u8,
                    cmd.len() * std::mem::size_of::<u16>(),
                );
                let res = RegSetValueExW(
                    key,
                    value_name.as_ptr(),
                    0,
                    REG_SZ,
                    bytes.as_ptr(),
                    bytes.len() as u32,
                );
                if res != 0 {
                    Err(format!("写入自启动注册表失败：{res}"))
                } else {
                    Ok(())
                }
            })();
            RegCloseKey(key);
            result
        } else {
            let res = RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_SET_VALUE,
                &mut key,
            );
            if res != 0 {
                return if res == ERROR_FILE_NOT_FOUND {
                    Ok(())
                } else {
                    Err(format!("打开自启动注册表项失败：{res}"))
                };
            }
            let del = RegDeleteValueW(key, value_name.as_ptr());
            RegCloseKey(key);
            if del != 0 && del != ERROR_FILE_NOT_FOUND {
                Err(format!("删除自启动注册表项失败：{del}"))
            } else {
                Ok(())
            }
        }
    }
}

impl PlatformHandle {
    pub fn set_context(&self, ctx: egui::Context) {
        *self.ctx.lock().unwrap() = Some(ctx);
    }

    pub fn poll(&self) -> Vec<AppMessage> {
        let mut out = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            out.push(msg);
        }
        out
    }

    pub fn supports_tray(&self) -> bool {
        true
    }

    pub fn update_hotkeys(&self, hotkeys: &EffectiveHotkeys) -> Result<(), String> {
        *PENDING_HOTKEYS.lock().unwrap() = Some(hotkeys.clone());
        let hwnd = TRAY_HWND.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd as HWND, WM_CMD_REHOTKEY, 0, 0);
            }
        }
        Ok(())
    }

    pub fn set_autostart(&self, enabled: bool) -> Result<(), String> {
        set_autostart_registry(enabled)?;
        AUTOSTART_ON.store(enabled, Ordering::SeqCst);
        Ok(())
    }

    pub fn quit(&self) {
        let hwnd = TRAY_HWND.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd as HWND, WM_CMD_QUIT, 0, 0);
            }
        }
    }
}

impl HandleExt for PlatformHandle {
    fn set_context(&self, ctx: egui::Context) {
        PlatformHandle::set_context(self, ctx);
    }
    fn poll(&self) -> Vec<AppMessage> {
        PlatformHandle::poll(self)
    }
    fn supports_tray(&self) -> bool {
        PlatformHandle::supports_tray(self)
    }
    fn update_hotkeys(&self, hotkeys: &EffectiveHotkeys) -> Result<(), String> {
        PlatformHandle::update_hotkeys(self, hotkeys)
    }
    fn set_autostart(&self, enabled: bool) -> Result<(), String> {
        PlatformHandle::set_autostart(self, enabled)
    }
    fn quit(&self) {
        PlatformHandle::quit(self);
    }
}

impl Drop for PlatformHandle {
    fn drop(&mut self) {
        self.quit();
    }
}
