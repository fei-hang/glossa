//! 朗读按钮：词条和译文共用同一套图标、尺寸与点击行为。

use rune::{El, Icon, Tx, el, icon};

use super::theme::Palette;
use crate::app::State;

/// 扬声器图标：16×16 画布上的喇叭加两道声波。
pub const SPEAK_ICON: Icon = Icon {
    name: "speaker",
    view: 16.0,
    body: r#"<path d="M2.5 6H5L8.5 3.5V12.5L5 10H2.5Z" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M11 6L13 8L11 10" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M13 4L15.5 8L13 12" fill="none" stroke="currentColor" stroke-width="1.4"/>"#,
};

/// 生成一个朗读按钮：点击后在后台用系统 TTS 朗读 `text`。
pub fn button(key: &str, label: String, text: String, language: String, p: &Palette) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .size(24.0, 24.0)
        .center()
        .radius(6.0)
        .hover(p.t.hover)
        .press(p.t.press)
        .on_press(move |state: &mut State, tx: &mut Tx| {
            crate::app::speak_text(state, &text, &language, tx);
        })
        .child(
            icon(&SPEAK_ICON, 16.0)
                .color(p.t.text_secondary)
                .a11y_hidden(),
        )
}
