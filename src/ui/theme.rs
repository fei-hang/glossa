//! 设置页的颜色、字号与尺寸。

use rune::tok::{TextStyle, Theme, accent as tok_accent, theme as tok_theme};
use rune::{Color, oklch};

pub const TITLEBAR_HEIGHT: f32 = 40.0;
pub const CONTENT_MARGIN: f32 = 10.0;
pub const CONTENT_PADDING_X: f32 = 24.0;
pub const BUTTON_HEIGHT: f32 = 30.0;
pub const FIELD_HEIGHT: f32 = 32.0;
/// 设置页“运行模型”选择框的宽度。
pub const RUNTIME_SELECT_WIDTH: f32 = 150.0;
/// 设置页滑动开关的轨道尺寸、滑块尺寸和轨道内边距。
pub const SWITCH_WIDTH: f32 = 38.0;
pub const SWITCH_HEIGHT: f32 = 22.0;
pub const SWITCH_KNOB_SIZE: f32 = 18.0;
pub const SWITCH_INSET: f32 = 2.0;
/// 翻译窗口的初始尺寸与最小尺寸。
pub const TRANSLATE_WINDOW_SIZE: (f32, f32) = (470.0, 420.0);
pub const TRANSLATE_WINDOW_MIN_SIZE: (f32, f32) = (360.0, 300.0);
pub const TRANSLATE_INPUT_HEIGHT: f32 = 44.0;
pub const TRANSLATE_CLOSE_SIZE: f32 = 28.0;
/// 翻译窗口方向下拉框的最小宽度。
pub const DIRECTION_SELECT_WIDTH: f32 = 116.0;
/// 翻译窗口里系统信息行的高度。
pub const INFO_LINE_HEIGHT: f32 = 18.0;
/// 词典面板里每个词性分组之间的间距。
pub const DICT_GROUP_GAP: f32 = 10.0;

pub const ROW_TITLE: TextStyle = TextStyle::new(14.0, 500.0);
pub const ROW_DESC: TextStyle = TextStyle::new(12.0, 400.0);
/// 词典面板里的词头。
pub const DICT_HEADWORD: TextStyle = TextStyle::new(18.0, 600.0);
/// 词典面板里的音标。
pub const DICT_PHONETIC: TextStyle = TextStyle::new(13.0, 400.0);
/// 词典面板里的词性标题。
pub const DICT_POS: TextStyle = TextStyle::new(13.0, 600.0);
/// 词典面板里的释义正文。
pub const DICT_MEANING: TextStyle = TextStyle::new(13.0, 400.0);
/// 词典面板里的词形变化、近反义词等补充信息。
pub const DICT_NOTE: TextStyle = TextStyle::new(12.0, 400.0);
/// 翻译窗口里运行设备这类次要信息。
pub const DEVICE_TEXT: TextStyle = TextStyle::new(11.0, 400.0);
pub const FIELD_TEXT: TextStyle = TextStyle::new(12.0, 400.0);
pub const BUTTON_TEXT: TextStyle = TextStyle::new(13.0, 500.0);
pub const SHORTCUT_TEXT: TextStyle = TextStyle::new(13.0, 600.0);
pub const TITLE_TEXT: TextStyle = TextStyle::new(13.0, 600.0);
pub const APP_MARK_TEXT: TextStyle = TextStyle::new(12.0, 700.0);
pub const INPUT_TEXT: TextStyle = TextStyle::new(14.0, 400.0);
pub const RESULT_TEXT: TextStyle = TextStyle::new(16.0, 400.0);
pub const CLOSE_TEXT: TextStyle = TextStyle::new(13.0, 600.0);

/// 一套外观下的颜色与发丝线宽度。
pub struct Palette {
    pub t: Theme,
    pub accent: Color,
    pub error: Color,
    pub hair: f32,
    /// 标题栏用的黑灰色，深浅主题下都与内容区区分开。
    pub titlebar: Color,
    /// 标题栏文字与窗口按钮符号的颜色。
    pub titlebar_text: Color,
    /// 翻译窗口右上角关闭按钮的底色与悬停色。
    pub close: Color,
    pub close_hover: Color,
}

impl Palette {
    /// 选中文字的高亮底色：输入框和译文共用同一种，避免深浅主题下不一致。
    pub fn selection(&self) -> Color {
        self.accent.alpha(0.32)
    }

    pub fn new(dark: bool, scale: f32) -> Self {
        Self {
            t: tok_theme(dark),
            accent: tok_accent(0, dark),
            error: if dark {
                oklch(0.72, 0.16, 25.0)
            } else {
                oklch(0.56, 0.2, 25.0)
            },
            hair: 1.0 / scale.max(1.0),
            // 暗色用深灰底浅色字，亮色用浅灰底深色字，两者都和内容区区分开。
            titlebar: if dark {
                oklch(0.245, 0.006, 265.0)
            } else {
                oklch(0.955, 0.004, 265.0)
            },
            titlebar_text: if dark {
                oklch(0.95, 0.003, 265.0)
            } else {
                oklch(0.26, 0.008, 265.0)
            },
            close: oklch(0.58, 0.2, 25.0),
            close_hover: oklch(0.65, 0.2, 25.0),
        }
    }
}
