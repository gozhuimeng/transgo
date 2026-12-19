//! Linux/Unix 单实例：XDG_RUNTIME_DIR 下的 Unix domain socket。

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use eframe::egui;
use transgo_core::config::EffectiveHotkeys;

use super::{decode_message, encode_message, AppMessage, HandleExt};

pub struct PlatformHandle {
    rx: Receiver<AppMessage>,
    ctx: Arc<Mutex<Option<egui::Context>>>,
    socket_path: PathBuf,
    quit: Arc<Mutex<bool>>,
}

fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join("transgo-gui.sock")
}

pub fn try_forward_existing(msg: &AppMessage) -> bool {
    let Some(encoded) = encode_message(msg) else {
        return false;
    };
    let path = socket_path();
    let Ok(mut stream) = UnixStream::connect(&path) else {
        return false;
    };
    stream.write_all(encoded.as_bytes()).is_ok() && stream.flush().is_ok()
}

pub fn start() -> Result<PlatformHandle, String> {
    let path = socket_path();
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(_) => {
            let _ = std::fs::remove_file(&path);
            UnixListener::bind(&path).map_err(|e| format!("监听 {} 失败: {e}", path.display()))?
        }
    };
    let (tx, rx) = mpsc::channel::<AppMessage>();
    let ctx: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    let quit = Arc::new(Mutex::new(false));
    let ctx_thread = ctx.clone();
    let quit_thread = quit.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            if *quit_thread.lock().unwrap() {
                break;
            }
            if *quit_thread.lock().unwrap() {
                break;
            }
            let Ok(mut stream) = stream else { continue };
            let mut raw = String::new();
            if stream.read_to_string(&mut raw).is_err() {
                continue;
            }
            if *quit_thread.lock().unwrap() {
                break;
            }
            let decoded = decode_message(&raw).unwrap_or(AppMessage::Show);
            let _ = tx.send(decoded);
            if let Some(ctx) = ctx_thread.lock().unwrap().clone() {
                ctx.request_repaint();
            }
        }
    });
    Ok(PlatformHandle {
        rx,
        ctx,
        socket_path: path,
        quit,
    })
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
        false
    }

    pub fn update_hotkeys(&self, _hotkeys: &EffectiveHotkeys) -> Result<(), String> {
        Ok(())
    }

    pub fn set_autostart(&self, _enabled: bool) -> Result<(), String> {
        Ok(())
    }

    pub fn quit(&self) {
        *self.quit.lock().unwrap() = true;
        let _ = UnixStream::connect(&self.socket_path);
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
        PlatformHandle::quit(self)
    }
}

impl Drop for PlatformHandle {
    fn drop(&mut self) {
        *self.quit.lock().unwrap() = true;
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

#[allow(dead_code)]
fn _sender_type_check(_: &Sender<AppMessage>) {}
