//! 设置页内容：各项设置按行排列，快捷键在最上方，开机自启在最下方。

use rune::tok::motion;
use rune::{El, ScrollSpec, Tx, col, el, row, text};

use super::theme::{
    BUTTON_HEIGHT, BUTTON_TEXT, CONTENT_MARGIN, CONTENT_PADDING_X, FIELD_HEIGHT, FIELD_TEXT,
    Palette, ROW_DESC, ROW_TITLE, RUNTIME_SELECT_WIDTH, SHORTCUT_TEXT, SWITCH_HEIGHT, SWITCH_INSET,
    SWITCH_KNOB_SIZE, SWITCH_WIDTH,
};
use crate::app::{self, State, Status};
use crate::shortcut::{self, ShortcutInput};

pub fn page(state: &State, p: &Palette) -> El {
    content(state, p)
}

fn content(state: &State, p: &Palette) -> El {
    let mut panel = col()
        .key("general-panel")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .mx(CONTENT_MARGIN)
        .my(CONTENT_MARGIN)
        .px(CONTENT_PADDING_X)
        .pt(22.0)
        .pb(20.0)
        .gap(12.0)
        .radius(8.0)
        .fill(p.t.card)
        .border(p.hair, p.t.card_border)
        .scroll(ScrollSpec::default())
        .child(setting_row(
            p,
            "shortcut-row",
            "打开翻译窗口快捷键",
            right_aligned(shortcut_control(p, state)),
        ))
        .child(divider(p))
        .child(setting_row(
            p,
            "model-row",
            "模型文件",
            model_controls(p, state),
        ))
        .child(divider(p))
        .child(setting_row(
            p,
            "model-config-row",
            "模型配置文件夹",
            model_config_controls(p, state),
        ))
        .child(divider(p))
        .child(setting_row(
            p,
            "runtime-row",
            "运行模型",
            right_aligned(runtime_control(p, state)),
        ))
        .child(divider(p))
        .child(setting_row(
            p,
            "tts-engine-row",
            "朗读方案",
            right_aligned(tts_engine_control(p, state)),
        ))
        .child(divider(p))
        .child(setting_row(
            p,
            "tts-model-row",
            "TTS 模型位置",
            tts_model_controls(p, state),
        ))
        .child(divider(p))
        .child(setting_row(
            p,
            "config-row",
            "配置文件位置",
            config_controls(p, state),
        ))
        .child(divider(p))
        .child(setting_row(
            p,
            "autostart-row",
            "开机自启",
            right_aligned(auto_start_control(p, state)),
        ));
    if let Some(status) = status_line(p, &state.status) {
        panel = panel.child(status);
    }
    panel
}

fn setting_row(p: &Palette, key: &'static str, title: &'static str, control: El) -> El {
    row()
        .key(key)
        .w_full()
        .items_center()
        .gap(14.0)
        .child(
            col()
                .w(150.0)
                .child(text(title).font(ROW_TITLE).color(p.t.text)),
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
                .color(p.t.text)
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
        .child(text("▾").font(FIELD_TEXT).color(p.t.text).a11y_hidden())
}

/// “朗读方案”选择框：点击后弹出系统原生菜单，选择 Windows 语音 / Kokoro 模型。
fn tts_engine_control(p: &Palette, state: &State) -> El {
    let engine = state.settings.tts_engine;
    row()
        .key("tts-engine-select")
        .role("button")
        .label(format!("朗读方案：{}，点击选择", engine.label()))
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
        .on_press(app::open_tts_engine_menu)
        .child(
            text(engine.label())
                .font(FIELD_TEXT)
                .color(p.t.text)
                .a11y_hidden(),
        )
        .child(el().grow(1.0))
        .child(text("▾").font(FIELD_TEXT).color(p.t.text).a11y_hidden())
}

fn tts_model_controls(p: &Palette, state: &State) -> El {
    let path = if state.settings.tts_model_dir.trim().is_empty() {
        "未设置".to_owned()
    } else {
        state.settings.tts_model_dir.clone()
    };
    row()
        .key("tts-model-controls")
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(8.0)
        .child(path_field(p, "tts-model-dir-path", &path))
        .child(button(
            p,
            "tts-model-choose",
            "选择目录…",
            app::choose_tts_model_folder,
        ))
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

/// “开机自启”滑动开关：开启时滑块滑到右侧并填充强调色。
fn auto_start_control(p: &Palette, state: &State) -> El {
    let on = state.settings.auto_start;
    let knob_x = if on {
        SWITCH_WIDTH - SWITCH_KNOB_SIZE - SWITCH_INSET
    } else {
        SWITCH_INSET
    };
    el().key("autostart-switch")
        .role("switch")
        .label(format!(
            "开机自启：{}",
            if on { "已开启" } else { "已关闭" }
        ))
        .checked(on)
        .focusable(true)
        .size(SWITCH_WIDTH, SWITCH_HEIGHT)
        .radius(SWITCH_HEIGHT / 2.0)
        .fill(if on { p.accent } else { p.t.control_off })
        .motion(motion::SNAPPY)
        .on_press(app::toggle_auto_start)
        .child(
            el().key("autostart-knob")
                .size(SWITCH_KNOB_SIZE, SWITCH_KNOB_SIZE)
                .radius(SWITCH_KNOB_SIZE / 2.0)
                .fill(p.t.knob)
                .absolute(knob_x, SWITCH_INSET),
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
        Status::None | Status::Info(_) => None,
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
    use crate::settings::{ModelRuntime, Settings, TtsEngine};
    use crate::test_support::TempDir;
    use rune::{Env, Key, KeyEvent, Mods, PhysicalKeyCode, Runtime};

    fn state(config_dir: &std::path::Path) -> State {
        State {
            settings: Settings {
                model_file: "D:\\models\\qwen.gguf".to_owned(),
                model_config_dir: "D:\\models\\modelConfig".to_owned(),
                translate_shortcut: "ctrl+alt+t".to_owned(),
                model_runtime: ModelRuntime::Auto,
                auto_start: false,
                tts_engine: TtsEngine::Windows,
                tts_model_dir: "D:\\models\\kokoro".to_owned(),
            },
            config_file: config_dir.join("glossaConfig.toml"),
            app_handle: None,
            startup_dir: Some(config_dir.join("Startup")),
            shortcut_input: ShortcutInput::Idle,
            hotkey: crate::shortcut::HotkeyState::Inactive,
            status: Status::None,
            translate_input: rune::TextEdit::new(""),
            translate_direction: crate::app::DirectionChoice::Auto,
            translate_status: TranslateStatus::Idle,
            dict_status: crate::app::DictStatus::Hidden,
            speech_error: None,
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
    fn page_has_no_sidebar_or_heading_and_orders_shortcut_first_autostart_last() {
        let dir = TempDir::new("ui");
        let mut rt = Runtime::new(
            state(dir.path()),
            crate::ui::view,
            (760.0, 460.0),
            Env::new(false, 1.0),
        );
        rt.frame(0.0);
        assert!(rt.find("sidebar").is_none());
        assert!(rt.find("nav-general").is_none());
        assert!(rt.find("general-heading").is_none());
        assert!(rt.find("page-title").is_none());
        assert!(rt.find("model-file-path").is_some());
        assert!(rt.find("model-config-dir-path").is_some());
        assert!(rt.find("model-config-choose").is_some());
        assert!(rt.find("runtime-select").is_some());
        assert!(rt.find("tts-engine-select").is_some());
        assert!(rt.find("tts-model-dir-path").is_some());
        assert!(rt.find("tts-model-choose").is_some());
        assert!(rt.find("shortcut-change").is_some());
        assert!(rt.find("autostart-switch").is_some());
        assert!(rt.find("config-file-path").is_some());

        let elements = rt.elements();
        let rect = |key: &str| {
            elements
                .iter()
                .find(|element| element.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        };
        let top = |key: &str| rect(key)[1];
        let bottom = |key: &str| rect(key)[1] + rect(key)[3];
        let rows = [
            "shortcut-row",
            "model-row",
            "model-config-row",
            "runtime-row",
            "tts-engine-row",
            "tts-model-row",
            "config-row",
            "autostart-row",
        ];
        for pair in rows.windows(2) {
            assert!(
                bottom(pair[0]) <= top(pair[1]),
                "{} must be above {}",
                pair[0],
                pair[1]
            );
        }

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
    fn info_messages_stay_hidden_while_errors_are_shown() {
        let dir = TempDir::new("ui-status");
        let mut rt = Runtime::new(
            state(dir.path()),
            crate::ui::view,
            (760.0, 460.0),
            Env::new(false, 1.0),
        );
        rt.update(|state, _| {
            state.status = Status::Info("已开启开机自启".to_owned());
        });
        rt.frame(0.0);
        assert!(rt.find("status").is_none());

        rt.update(|state, _| {
            state.status = Status::Error("保存配置失败".to_owned());
        });
        rt.frame(0.0);
        assert!(rt.find("status").is_some());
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
        assert!((right(rect("tts-engine-select")) - right(rect("tts-engine-row"))).abs() < 0.5);
        assert!((right(rect("shortcut-change")) - right(rect("shortcut-row"))).abs() < 0.5);
        assert!((right(rect("autostart-switch")) - right(rect("autostart-row"))).abs() < 0.5);
    }

    #[test]
    fn auto_start_switch_slides_and_writes_the_startup_launcher() {
        let dir = TempDir::new("ui-autostart");
        let mut rt = Runtime::new(
            state(dir.path()),
            crate::ui::view,
            (760.0, 460.0),
            Env::new(false, 1.0),
        );
        rt.frame(0.0);
        // 设置项变多后“开机自启”在 460 高的窗口里位于滚动区域下方，先滚到底再点。
        let panel = "general-panel".to_owned();
        rt.update(move |_, tx| tx.scroll_to_y(&panel, 10_000.0));
        rt.frame(0.016);
        rt.frame(0.016);
        let knob_left = |rt: &Runtime<State>| {
            rt.elements()
                .iter()
                .find(|element| element.key.as_deref() == Some("autostart-knob"))
                .unwrap_or_else(|| panic!("missing autostart knob"))
                .rect[0]
        };
        let off = knob_left(&rt);

        let (x, y) = rt.find("autostart-switch").expect("autostart switch");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.state.settings.auto_start);
        assert!(
            rt.state
                .startup_dir
                .as_deref()
                .is_some_and(|dir| { crate::autostart::is_enabled_in(dir) })
        );
        let saved = crate::settings::load(&rt.state.config_file).expect("saved config");
        assert!(saved.auto_start);
        let on = knob_left(&rt);
        assert!((on - off - 16.0).abs() < 0.01, "knob moved {off} -> {on}");

        let (x, y) = rt.find("autostart-switch").expect("autostart switch");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        assert!(!rt.state.settings.auto_start);
        assert!(
            !rt.state
                .startup_dir
                .as_deref()
                .is_some_and(|dir| { crate::autostart::is_enabled_in(dir) })
        );
    }
}
