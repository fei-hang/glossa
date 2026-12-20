//! 自绘标题栏：左侧是应用标记和“翻译”，右侧的窗口按钮由 Rune 绘制。

use rune::{ChromeInsets, Color, El, el, row, text};

use super::theme::{APP_MARK_TEXT, Palette, TITLE_TEXT, TITLEBAR_HEIGHT};

pub fn titlebar(p: &Palette, insets: ChromeInsets) -> El {
    let leading = insets.leading.max(12.0);
    let trailing = insets.trailing.max(12.0);
    row()
        .key("titlebar")
        .w_full()
        .h(TITLEBAR_HEIGHT)
        .pl(leading)
        .pr(trailing)
        .items_center()
        .gap(10.0)
        .fill(p.titlebar)
        .window_drag()
        .child(
            el().key("app-mark")
                .size(20.0, 20.0)
                .radius(4.0)
                .center()
                .fill(p.accent)
                .child(text("G").font(APP_MARK_TEXT).color(Color::WHITE)),
        )
        .child(
            text("翻译")
                .key("titlebar-title")
                .font(TITLE_TEXT)
                .color(p.titlebar_text),
        )
}
