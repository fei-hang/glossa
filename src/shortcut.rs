//! 全局快捷键：解析、显示、录入校验与注册状态。

use rune::{AppHandle, Mods, PhysicalKeyCode, Shortcut, ShortcutError, ShortcutId};

/// 是否正在等待用户按下新的快捷键。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShortcutInput {
    #[default]
    Idle,
    Recording,
}

/// 全局快捷键在系统里的注册状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HotkeyState {
    /// 还没有注册（例如无窗口的测试环境）。
    Inactive,
    Registered {
        id: ShortcutId,
        chord: String,
    },
    Failed(String),
}

pub fn parse(chord: &str) -> Result<Shortcut, ShortcutError> {
    chord.parse()
}

/// 全局快捷键至少要带 Ctrl、Alt、Win 之一；F1–F24 与 PrintScreen 可以单独使用。
pub fn validate(chord: &Shortcut) -> Result<(), ShortcutError> {
    chord.require_modifier()
}

/// 配置里的快捷键文本转成界面显示，例如 `Ctrl + Alt + T`；解析失败时原样返回。
pub fn display(chord: &str) -> String {
    match parse(chord) {
        Ok(shortcut) => shortcut.keycaps().join(" + "),
        Err(_) => chord.to_owned(),
    }
}

/// 录入时按下的物理键与修饰键转成快捷键；不支持的键位返回 `None`。
pub fn from_key_event(physical: Option<PhysicalKeyCode>, mods: Mods) -> Option<Shortcut> {
    Shortcut::from_physical_key(physical?, mods).ok()
}

/// 录入阶段校验失败时的中文说明。
pub fn describe_invalid(chord: &Shortcut, error: &ShortcutError) -> String {
    let keys = display(&chord.to_string());
    match error {
        ShortcutError::InvalidAccelerator(_) => {
            format!(
                "快捷键 {keys} 需要至少一个修饰键：Ctrl、Alt 或 Win（F1–F24 与 PrintScreen 可单独使用）"
            )
        }
        other => format!("快捷键 {keys} 不可用：{other}"),
    }
}

/// 向系统注册失败时的中文说明；冲突时尽量说出占用者。
pub fn describe_registration_error<S: 'static>(
    handle: Option<&AppHandle<S>>,
    chord: &Shortcut,
    error: &ShortcutError,
) -> String {
    let keys = display(&chord.to_string());
    match error {
        ShortcutError::Conflict => match handle.and_then(|handle| handle.shortcut_owner(chord)) {
            Some(owner) => format!("快捷键 {keys} 已被占用（{owner}）"),
            None => format!("快捷键 {keys} 已被其他程序占用"),
        },
        ShortcutError::Unsupported => "当前系统不支持全局快捷键".to_owned(),
        ShortcutError::InvalidAccelerator(_) => {
            format!("快捷键 {keys} 需要至少一个修饰键：Ctrl、Alt 或 Win")
        }
        ShortcutError::NotRunning => "应用尚未运行，无法注册全局快捷键".to_owned(),
        ShortcutError::UnknownId => "找不到原来的快捷键注册".to_owned(),
        ShortcutError::PermissionDenied => "系统拒绝了全局快捷键权限".to_owned(),
        ShortcutError::Backend(message) => format!("全局快捷键注册失败：{message}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_uses_keycap_names_and_falls_back_to_raw_text() {
        assert_eq!(display("ctrl+alt+t"), "Ctrl + Alt + T");
        assert_eq!(display("not-a-chord"), "not-a-chord");
    }

    #[test]
    fn from_key_event_builds_a_registerable_chord() {
        let mods = Mods {
            ctrl: true,
            alt: true,
            ..Mods::NONE
        };
        let chord = from_key_event(Some(PhysicalKeyCode::KeyT), mods).expect("supported key");
        assert_eq!(chord.to_string(), "ctrl+alt+t");
        assert!(validate(&chord).is_ok());

        let bare = from_key_event(Some(PhysicalKeyCode::KeyT), Mods::NONE).expect("supported key");
        assert!(validate(&bare).is_err());
        assert!(from_key_event(None, mods).is_none());
    }
}
