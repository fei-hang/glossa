//! 设置页内容：左侧“常规”侧边栏，右侧各项设置。

use rune::{El, ScrollSpec, Tx, col, el, row, text};

use super::theme::{
    BUTTON_HEIGHT, BUTTON_TEXT, CONTENT_MARGIN, CONTENT_PADDING_X, FIELD_HEIGHT, FIELD_TEXT,
    NAV_TEXT, PAGE_TITLE, Palette, ROW_DESC, ROW_TITLE, RUNTIME_SELECT_WIDTH, SHORTCUT_TEXT,
    SIDEBAR_WIDTH,
};
use crate::app::{self, State, Status};
use crate::shortcut::{self, ShortcutInput};

pub fn page(state: &State, p: &Palette) -> El {
    row()
        .key("settings-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(sidebar(p))
        .child(content(state, p))
}

fn sidebar(p: &Palette) -> El {
    col()
        .key("sidebar")
        .w(SIDEBAR_WIDTH)
        .h_full()
        .pt(14.0)
        .px(10.0)
        .child(
            el().key("nav-general")
                .h(36.0)
                .px(12.0)
                .items_center()
                .radius(6.0)
                .fill(p.accent.alpha(0.14))
                .child(text("常规").font(NAV_TEXT).color(p.accent)),
        )
}

fn content(state: &State, p: &Palette) -> El {
    let mut panel = col()
        .key("general-panel")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .mt(CONTENT_MARGIN)
        .mr(CONTENT_MARGIN)
        .mb(CONTENT_MARGIN)
        .px(CONTENT_PADDING_X)
        .pt(22.0)
        .pb(20.0)
        .gap(12.0)
        .radius(8.0)
        .fill(p.t.card)
        .border(p.hair, p.t.card_border)
        .scroll(ScrollSpec::default())
        .child(
            text("常规")
                .key("general-heading")
                .font(PAGE_TITLE)
                .color(p.t.text),
        )
        .child(setting_row(
            p,
            "model-row",
            "模型文件",
            Some("GGUF 文件或所在目录"),
            model_controls(p, state),
        ))
        .child(divider(p))
        .child(setting_row(
            p,
            "model-config-row",
            "模型配置文件夹",
            Some("空目录时使用 GGUF 内嵌配置"),
            model_config_controls(p, state),
        ))
        .child(divider(p))
        .child(setting_row(
            p,
            "runtime-row",
            "运行模型",
            Some("自动：先 GPU，后 CPU"),
            right_aligned(runtime_control(p, state)),
        ))
        .child(divider(p))
        .child(setting_row(
            p,
            "shortcut-row",
            "打开翻译窗口快捷键",
            None,
            right_aligned(shortcut_control(p, state)),
        ))
        .child(divider(p))
        .child(setting_row(
            p,
            "config-row",
            "配置文件位置",
            Some("设置保存在此文件里"),
            config_controls(p, state),
        ));
    if let Some(status) = status_line(p, &state.status) {
        panel = panel.child(status);
    }
    panel
}

fn setting_row(
    p: &Palette,
    key: &'static str,
    title: &'static str,
    hint: Option<&'static str>,
    control: El,
) -> El {
    row()
        .key(key)
        .w_full()
        .items_center()
        .gap(14.0)
        .child(
            col()
                .w(150.0)
                .gap(3.0)
                .child(text(title).font(ROW_TITLE).color(p.t.text))
                .children(
                    hint.map(|hint| text(hint).font(ROW_DESC).color(p.t.text_secondary).wrap()),
                ),
        )
        .child(control)
}

/// 把宽度固定的选择框推到设置行右侧。
fn right_aligned(control: El) -> El {
    row().grow(1.0).min_w(0.0).justify_end().child(control)
}

fn divider(p: &Palette) -> El {
    el().w_full().h(p.hair).fill(p.t.separator)
}

fn model_controls(p: &Palette, state: &State) -> El {
    let path = if state.settings.model_file.trim().is_empty() {
        "未设置".to_owned()
    } else {
        state.settings.model_file.clone()
    };
    row()
        .key("model-controls")
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(8.0)
        .child(path_field(p, "model-file-path", &path))
        .child(button(
            p,
            "model-choose-file",
            "选择文件…",
            app::choose_model_file,
        ))
        .child(button(
            p,
            "model-choose-folder",
            "选择目录…",
            app::choose_model_folder,
        ))
}

fn config_controls(p: &Palette, state: &State) -> El {
    let path = state.config_file.display().to_string();
    row()
        .key("config-controls")
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(8.0)
        .child(path_field(p, "config-file-path", &path))
        .child(button(
            p,
            "config-choose",
            "更改位置…",
            app::choose_config_file,
        ))
}

fn model_config_controls(p: &Palette, state: &State) -> El {
    let path = if state.settings.model_config_dir.trim().is_empty() {
        "未设置".to_owned()
    } else {
        state.settings.model_config_dir.clone()
    };
    row()
        .key("model-config-controls")
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(8.0)
        .child(path_field(p, "model-config-dir-path", &path))
        .child(button(
            p,
            "model-config-choose",
            "选择目录…",
            app::choose_model_config_folder,
        ))
}

fn path_field(p: &Palette, key: &'static str, value: &str) -> El {
    el().key(key)
        .grow(1.0)
        .min_w(0.0)
        .h(FIELD_HEIGHT)
        .px(10.0)
        .items_center()
        .radius(4.0)
        .fill(p.t.control_track)
        .selection_color(p.selection())
        .child(
            text(value.to_owned())
                .font(FIELD_TEXT)
                .color(p.t.text_secondary)
                .truncate_middle(),
        )
}

/// “运行模型”选择框：点击后弹出系统原生菜单，选择自动 / CPU / GPU。
fn runtime_control(p: &Palette, state: &State) -> El {
    let runtime = state.settings.model_runtime;
    row()
        .key("runtime-select")
        .role("button")
        .label(format!("运行模型：{}，点击选择", runtime.label()))
        .focusable(true)
        .h(FIELD_HEIGHT)
        .min_w(RUNTIME_SELECT_WIDTH)
        .px(12.0)
        .items_center()
        .gap(8.0)
        .radius(4.0)
        .fill(p.t.control_track)
        .border(p.hair, p.t.card_border)
        .hover(p.t.hover)
        .press(p.t.press)
        .on_press(app::open_runtime_menu)
        .child(
            text(runtime.label())
                .font(FIELD_TEXT)
                .color(p.t.text)
                .a11y_hidden(),
        )
        .child(el().grow(1.0))
        .child(
            text("▾")
                .font(FIELD_TEXT)
                .color(p.t.text_secondary)
                .a11y_hidden(),
        )
}

/// 快捷键显示为一个整体按钮：点一下开始录入，再按下新组合键即生效；录入中再点一下或按 Esc 取消。
fn shortcut_control(p: &Palette, state: &State) -> El {
    let recording = state.shortcut_input == ShortcutInput::Recording;
    let keys = if recording {
        "请按下快捷键…".to_owned()
    } else {
        shortcut::display(&state.settings.translate_shortcut)
    };
    let (label, action): (String, fn(&mut State, &mut Tx)) = if recording {
        (
            "正在等待新的快捷键，再点一次或按 Esc 取消".to_owned(),
            cancel_recording,
        )
    } else {
        (
            format!("打开翻译窗口快捷键：{keys}，点击后按下新的快捷键"),
            start_recording,
        )
    };
    el().key("shortcut-change")
        .role("button")
        .label(label)
        .focusable(true)
        .h(FIELD_HEIGHT)
        .min_w(140.0)
        .px(14.0)
        .center()
        .radius(6.0)
        .fill(if recording {
            p.accent.alpha(0.12)
        } else {
            p.t.control_track
        })
        .border(p.hair, if recording { p.accent } else { p.t.card_border })
        .hover(p.t.hover)
        .press(p.t.press)
        .on_press(action)
        .child(
            text(keys)
                .font(SHORTCUT_TEXT)
                .color(if recording { p.accent } else { p.t.text })
                .a11y_hidden(),
        )
}

fn button(
    p: &Palette,
    key: &'static str,
    label: &'static str,
    action: fn(&mut State, &mut Tx),
) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .h(BUTTON_HEIGHT)
        .px(12.0)
        .center()
        .radius(4.0)
        .fill(p.t.control_track)
        .hover(p.t.hover)
        .press(p.t.press)
        .on_press(action)
        .child(text(label).font(BUTTON_TEXT).color(p.t.text).a11y_hidden())
}

fn status_line(p: &Palette, status: &Status) -> Option<El> {
    match status {
        Status::None => None,
        Status::Info(message) => Some(
            text(message.clone())
                .key("status")
                .font(ROW_DESC)
                .color(p.t.text_secondary)
                .wrap(),
        ),
        Status::Error(message) => Some(
            text(message.clone())
                .key("status")
                .font(ROW_DESC)
                .color(p.error)
                .wrap(),
        ),
    }
}

fn start_recording(state: &mut State, _: &mut Tx) {
    state.start_shortcut_recording();
}

fn cancel_recording(state: &mut State, _: &mut Tx) {
    state.cancel_shortcut_recording();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::TranslateStatus;
    use crate::settings::{ModelRuntime, Settings};
    use crate::test_support::TempDir;
    use rune::{Env, Key, KeyEvent, Mods, PhysicalKeyCode, Runtime};

    fn state(config_dir: &std::path::Path) -> State {
        State {
            settings: Settings {
                model_file: "D:\\models\\qwen.gguf".to_owned(),
                model_config_dir: "D:\\models\\modelConfig".to_owned(),
                translate_shortcut: "ctrl+alt+t".to_owned(),
                model_runtime: ModelRuntime::Auto,
            },
            config_file: config_dir.join("glossaConfig.toml"),
            app_handle: None,
            shortcut_input: ShortcutInput::Idle,
            hotkey: crate::shortcut::HotkeyState::Inactive,
            status: Status::None,
            translate_input: rune::TextEdit::new(""),
            translate_direction: crate::app::DirectionChoice::Auto,
            translate_status: TranslateStatus::Idle,
            dict_status: crate::app::DictStatus::Hidden,
            translate_generation: 0,
            device_note: String::new(),
            model_cache: std::sync::Arc::new(std::sync::Mutex::new(
                crate::model::ModelCache::default(),
            )),
            translation_window: None,
            translation_open: false,
        }
    }

    #[test]
    fn page_shows_sidebar_and_settings_rows_without_big_heading() {
        let dir = TempDir::new("ui");
        let mut rt = Runtime::new(
            state(dir.path()),
            crate::ui::view,
            (760.0, 460.0),
            Env::new(false, 1.0),
        );
        rt.frame(0.0);
        assert!(rt.find("sidebar").is_some());
        assert!(rt.find("nav-general").is_some());
        assert!(rt.find("general-heading").is_some());
        assert!(rt.find("page-title").is_none());
        assert!(rt.find("model-file-path").is_some());
        assert!(rt.find("model-config-dir-path").is_some());
        assert!(rt.find("model-config-choose").is_some());
        assert!(rt.find("runtime-select").is_some());
        assert!(rt.find("shortcut-change").is_some());
        assert!(rt.find("config-file-path").is_some());

        let (x, y) = rt.find("shortcut-change").expect("shortcut control");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.shortcut_input, ShortcutInput::Recording);

        let (x, y) = rt.find("shortcut-change").expect("shortcut control");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert_eq!(rt.state.shortcut_input, ShortcutInput::Idle);
    }

    #[test]
    fn recording_a_chord_updates_and_saves_the_shortcut() {
        let dir = TempDir::new("record");
        let mut rt = Runtime::new(
            state(dir.path()),
            crate::ui::view,
            (760.0, 460.0),
            Env::new(false, 1.0),
        );
        rt.hooks.on_key_capture = Some(crate::app::on_key_capture);
        rt.frame(0.0);
        rt.update(|state, _| state.start_shortcut_recording());
        rt.frame(0.0);
        rt.key_with(
            KeyEvent {
                key: Key::Text("k".to_owned()),
                mods: Mods {
                    ctrl: true,
                    alt: true,
                    ..Mods::NONE
                },
            },
            PhysicalKeyCode::KeyK,
            Some('k'),
        );
        rt.frame(0.0);
        assert_eq!(rt.state.settings.translate_shortcut, "ctrl+alt+k");
        assert_eq!(rt.state.shortcut_input, ShortcutInput::Idle);
        let saved = crate::settings::load(&rt.state.config_file).expect("saved config");
        assert_eq!(saved.translate_shortcut, "ctrl+alt+k");
        assert_eq!(saved.model_file, "D:\\models\\qwen.gguf");
    }

    #[test]
    fn escape_cancels_recording_without_changing_the_shortcut() {
        let dir = TempDir::new("cancel");
        let mut rt = Runtime::new(
            state(dir.path()),
            crate::ui::view,
            (760.0, 460.0),
            Env::new(false, 1.0),
        );
        rt.hooks.on_key_capture = Some(crate::app::on_key_capture);
        rt.frame(0.0);
        rt.update(|state, _| state.start_shortcut_recording());
        rt.frame(0.0);
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::NONE,
        });
        rt.frame(0.0);
        assert_eq!(rt.state.shortcut_input, ShortcutInput::Idle);
        assert_eq!(rt.state.settings.translate_shortcut, "ctrl+alt+t");
    }

    #[test]
    fn runtime_and_shortcut_selects_align_to_the_right_of_their_rows() {
        let dir = TempDir::new("align");
        let mut rt = Runtime::new(
            state(dir.path()),
            crate::ui::view,
            (760.0, 460.0),
            Env::new(false, 1.0),
        );
        rt.frame(0.0);
        let elements = rt.elements();
        let rect = |key: &str| {
            elements
                .iter()
                .find(|element| element.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        };
        let right = |rect: [f32; 4]| rect[0] + rect[2];
        assert!((right(rect("runtime-select")) - right(rect("runtime-row"))).abs() < 0.5);
        assert!((right(rect("shortcut-change")) - right(rect("shortcut-row"))).abs() < 0.5);
    }
}
