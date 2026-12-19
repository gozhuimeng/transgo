//! 平台集成：单实例、Linux 本地 socket IPC；Windows 托盘/热键/单实例见子模块。

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::sync::mpsc::Receiver;

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum AppMessage {
    Show,
    /// 预填文本并立即翻译（来自 `--clip` / 第二实例）。
    Translate(String),
    /// 翻译剪贴板内容；`compare` 为 true 时进入对比模式。
    TranslateClipboard {
        compare: bool,
    },
    OpenHistory,
    OpenSettings,
    ToggleAutostart,
    /// Windows 全局快捷键：唤出/收起翻译窗口。
    HotkeySummon,
    /// Windows 可选快捷键：唤出并粘贴剪贴板。
    HotkeyPaste,
    Quit,
}

/// 跨实例文本协议（Unix socket 与 Windows 命名管道共用）。
pub fn encode_message(msg: &AppMessage) -> Option<String> {
    match msg {
        AppMessage::Show => Some("show".to_string()),
        AppMessage::Translate(text) => Some(format!("translate\n{text}")),
        _ => None,
    }
}

pub fn decode_message(raw: &str) -> Option<AppMessage> {
    let raw = raw.trim_end_matches(['\r', '\n']);
    match raw {
        "show" => Some(AppMessage::Show),
        _ => raw
            .strip_prefix("translate\n")
            .map(|text| AppMessage::Translate(text.to_string())),
    }
}

#[cfg(unix)]
pub use unix::PlatformHandle;
#[cfg(windows)]
pub use windows::PlatformHandle;

#[cfg(unix)]
pub fn try_forward_existing(msg: &AppMessage) -> bool {
    unix::try_forward_existing(msg)
}

#[cfg(windows)]
pub fn try_forward_existing(msg: &AppMessage) -> bool {
    windows::try_forward_existing(msg)
}

/// 供 main 启动平台句柄（Unix 忽略 Windows 专属参数）。
#[cfg(unix)]
pub fn start(
    _initial_hidden: bool,
    _hotkeys: &transgo_core::config::EffectiveHotkeys,
    _autostart: bool,
) -> Result<PlatformHandle, String> {
    unix::start()
}

#[cfg(windows)]
pub fn start(
    initial_hidden: bool,
    hotkeys: &transgo_core::config::EffectiveHotkeys,
    autostart: bool,
) -> Result<PlatformHandle, String> {
    windows::start(initial_hidden, hotkeys, autostart)
}

/// 平台句柄的通用能力封装（poll / 唤醒上下文）。
#[allow(dead_code)]
pub trait HandleExt {
    fn set_context(&self, ctx: eframe::egui::Context);
    fn poll(&self) -> Vec<AppMessage>;
    fn supports_tray(&self) -> bool;
    fn update_hotkeys(
        &self,
        hotkeys: &transgo_core::config::EffectiveHotkeys,
    ) -> Result<(), String>;
    fn set_autostart(&self, enabled: bool) -> Result<(), String>;
    fn quit(&self);
}

#[allow(dead_code)]
fn _assert_receiver_send_sync(_: &Receiver<AppMessage>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_roundtrip_for_show_and_translate() {
        let show = encode_message(&AppMessage::Show).unwrap();
        assert_eq!(decode_message(&show), Some(AppMessage::Show));
        let msg = AppMessage::Translate("你好\nworld".to_string());
        let raw = encode_message(&msg).unwrap();
        assert_eq!(decode_message(&raw), Some(msg));
        assert_eq!(encode_message(&AppMessage::Quit), None);
    }
}
