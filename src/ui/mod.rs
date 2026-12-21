//! 设置页界面。

pub mod dict_panel;
pub mod settings_page;
pub mod speak_button;
pub mod theme;
pub mod titlebar;
pub mod translate_window;

use rune::{Cx, El, col};

use crate::app::State;
use theme::Palette;

pub fn view(state: &State, cx: &mut Cx<State>) -> El {
    let palette = Palette::new(cx.system_dark(), cx.env().scale);
    // 标题栏是深灰底，窗口按钮符号固定用浅色，深浅主题下都清楚。
    cx.caption_color(palette.titlebar_text);
    col()
        .key("window")
        .role("window")
        .w_full()
        .h_full()
        .fill(palette.t.bg)
        .child(titlebar::titlebar(&palette, cx.chrome_insets()))
        .child(settings_page::page(state, &palette))
}
