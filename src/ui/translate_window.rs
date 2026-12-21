//! 翻译副窗口：标题栏只有“翻译”和关闭叉号，上方输入，下方显示译文或明确原因。

use rune::{
    Color, Cx, El, Key, KeyEvent, ScrollSpec, SharedWindowSpec, Titlebar, Tx, col, el, row, text,
    text_input,
};

use super::speak_button;
use super::theme::{
    CLOSE_TEXT, DEVICE_TEXT, DICT_NOTE, DIRECTION_SELECT_WIDTH, FIELD_TEXT, INFO_LINE_HEIGHT,
    INPUT_TEXT, Palette, RESULT_TEXT, ROW_DESC, ROW_TITLE, TITLE_TEXT, TITLEBAR_HEIGHT,
    TRANSLATE_CLOSE_SIZE, TRANSLATE_INPUT_HEIGHT, TRANSLATE_WINDOW_MIN_SIZE, TRANSLATE_WINDOW_SIZE,
};
use crate::app::{self, DictStatus, State, TranslateStatus};
use crate::ui::dict_panel;

/// 翻译副窗口用于聚焦和关闭的稳定 key。
pub const WINDOW_KEY: &str = "translate";
/// 任务栏与窗口切换器里的名字；窗口内部标题栏写“翻译”。
const WINDOW_TITLE: &str = "翻译";

pub fn spec() -> SharedWindowSpec<State> {
    SharedWindowSpec::new(WINDOW_KEY, WINDOW_TITLE, TRANSLATE_WINDOW_SIZE, view)
        .titlebar(Titlebar::new(TITLEBAR_HEIGHT).controls(false))
        .min_size(TRANSLATE_WINDOW_MIN_SIZE)
        .centered()
        .on_focus(focus_input)
        .on_key_capture(on_key_capture)
        .on_close(app::translation_window_closed)
        .on_open_failed(app::translation_window_open_failed)
}

pub fn view(state: &State, cx: &mut Cx<State>) -> El {
    let palette = Palette::new(cx.system_dark(), cx.env().scale);
    // 标题栏自带底色，窗口按钮符号要用与底色对比的颜色。
    cx.caption_color(palette.titlebar_text);
    col()
        .key("translate-window")
        .role("window")
        .w_full()
        .h_full()
        .fill(palette.t.bg)
        .child(titlebar(&palette))
        .child(body(state, &palette))
}

fn titlebar(p: &Palette) -> El {
    row()
        .key("translate-titlebar")
        .w_full()
        .h(TITLEBAR_HEIGHT)
        .pl(14.0)
        .pr(8.0)
        .items_center()
        .gap(8.0)
        .fill(p.titlebar)
        .window_drag()
        .child(
            text("翻译")
                .key("translate-title")
                .font(TITLE_TEXT)
                .color(p.titlebar_text),
        )
        .child(el().grow(1.0))
        .child(
            el().key("translate-close")
                .role("button")
                .label("关闭翻译窗口")
                .focusable(true)
                .size(TRANSLATE_CLOSE_SIZE, TRANSLATE_CLOSE_SIZE)
                .center()
                .radius(6.0)
                .fill(p.close)
                .hover(p.close_hover)
                .press(p.close_hover)
                .on_press(app::close_translation_window)
                .child(text("✕").font(CLOSE_TEXT).color(Color::WHITE).a11y_hidden()),
        )
}

fn body(state: &State, p: &Palette) -> El {
    let input = text_input(&state.translate_input, INPUT_TEXT)
        .key("translate-input")
        .label("翻译输入")
        .placeholder("输入中文或英文，按 Enter 翻译", p.t.text_secondary)
        .color(p.t.text)
        .selection_color(p.selection())
        .grow(1.0)
        .min_w(0.0)
        .h(TRANSLATE_INPUT_HEIGHT)
        .padding(12.0)
        .radius(8.0)
        .fill(p.t.card)
        .border(p.hair, p.t.card_border)
        .single_line()
        .on_edit(|state: &mut State| &mut state.translate_input)
        .on_input_change(app::on_input_changed)
        .on_submit(app::start_translate);
    let body = col()
        .key("translate-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(18.0)
        .pt(12.0)
        .pb(14.0)
        .gap(6.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(input)
                .child(direction_control(p, state)),
        )
        .child(info_line(state, p));
    // 词典结果和模型译文共用同一个输出区，用户不必分辨内容来自哪条路径。
    body.child(result_panel(state, p))
}

/// 输入框与输出区之间的一行：只显示运行设备，靠右。
///
/// 音标已经跟着各自词头显示，这里不再重复，避免同一份音标出现两次。
fn info_line(state: &State, p: &Palette) -> El {
    row()
        .key("translate-info")
        .w_full()
        .h(INFO_LINE_HEIGHT)
        .items_center()
        .gap(12.0)
        .px(2.0)
        .child(el().grow(1.0))
        .child(
            text(state.device_note.clone())
                .key("translate-device")
                .font(DEVICE_TEXT)
                .color(p.t.text_secondary)
                .truncate()
                .selectable(true)
                .selection_color(p.selection()),
        )
}

/// 翻译方向选择框：默认“自动”，点击后可选固定方向。
fn direction_control(p: &Palette, state: &State) -> El {
    let label = state
        .translate_direction
        .label_for(state.translate_direction_hint());
    row()
        .key("translate-direction-select")
        .role("button")
        .label(format!("翻译方向：{label}，点击选择"))
        .focusable(true)
        .h(TRANSLATE_INPUT_HEIGHT)
        .min_w(DIRECTION_SELECT_WIDTH)
        .px(10.0)
        .items_center()
        .gap(6.0)
        .radius(8.0)
        .fill(p.t.control_track)
        .border(p.hair, p.t.card_border)
        .hover(p.t.hover)
        .press(p.t.press)
        .on_press(app::open_direction_menu)
        .child(text(label).font(FIELD_TEXT).color(p.t.text).a11y_hidden())
        .child(el().grow(1.0))
        .child(
            text("▾")
                .font(FIELD_TEXT)
                .color(p.t.text_secondary)
                .a11y_hidden(),
        )
}

/// 翻译窗口里按 Esc 关闭窗口；带修饰键的 Esc 留给系统。
fn on_key_capture(state: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if event.key == Key::Escape && event.mods.is_empty() {
        app::dismiss_translation_window(state, tx);
        return true;
    }
    if is_paste_without_formatting(event) {
        if !tx.key_repeat() {
            tx.request_paste();
        }
        return true;
    }
    false
}

/// 窗口获得焦点时把焦点放到输入框，快捷键唤出后可直接输入。
fn focus_input(_state: &mut State, focused: bool, tx: &mut Tx) {
    if focused {
        tx.focus_when_shown("translate-input", false);
    }
}

/// Ctrl+Shift+V：作为纯文本粘贴交给当前输入框。
fn is_paste_without_formatting(event: &KeyEvent) -> bool {
    if !(event.mods.ctrl && event.mods.shift && !event.mods.alt && !event.mods.logo) {
        return false;
    }
    match &event.key {
        Key::Command('v') => true,
        Key::Text(text) => text.eq_ignore_ascii_case("v"),
        _ => false,
    }
}

fn result_panel(state: &State, p: &Palette) -> El {
    let mut panel = col()
        .key("translate-output")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(16.0)
        .pt(12.0)
        .pb(14.0)
        .gap(8.0)
        .radius(8.0)
        .fill(p.t.card)
        .border(p.hair, p.t.card_border)
        .scroll(ScrollSpec::default());
    // 译文固定占第一行：句子译完后，下面是逐个单词的词条。
    let has_entries =
        matches!(&state.dict_status, DictStatus::Found(entries) if !entries.entries.is_empty());
    match &state.translate_status {
        TranslateStatus::Idle => {
            // 只有词条时不再叠一句提示，免得看起来像两段内容。
            if !has_entries {
                panel = panel.child(selectable_text(
                    "输入英文单词查词典，输入句子交给模型翻译。",
                    "translate-hint",
                    ROW_DESC,
                    p.t.text_secondary,
                    p,
                ));
            }
        }
        TranslateStatus::Loading { direction: _ } => {
            panel = panel.child(selectable_text(
                "正在翻译…",
                "translate-loading",
                ROW_TITLE,
                p.t.text_secondary,
                p,
            ));
            panel = panel.child(selectable_text(
                "首次运行会自动加载模型",
                "translate-loading-hint",
                ROW_DESC,
                p.t.text_secondary,
                p,
            ));
        }
        TranslateStatus::Ready {
            direction,
            text: translated,
            device,
        } => {
            let _ = (direction, device);
            // 译文和词条一样带朗读按钮：按译文语言选中文或美式英语语音。
            let language = crate::speech::language_for(translated);
            panel = panel.child(
                row()
                    .key("translate-result-row")
                    .w_full()
                    .items_start()
                    .gap(8.0)
                    .child(
                        selectable_text(translated, "translate-result", RESULT_TEXT, p.t.text, p)
                            .grow(1.0)
                            .min_w(0.0),
                    )
                    .child(speak_button::button(
                        "translate-result-speak",
                        "朗读译文".to_owned(),
                        translated.clone(),
                        language.to_owned(),
                        p,
                    )),
            );
            // 译文和下面词条之间用一条 1px 细线隔开；没有词条时不画。
            if has_entries {
                panel = panel.child(divider(p));
            }
        }
        TranslateStatus::Error { direction, message } => {
            let _ = direction;
            panel = panel
                .child(
                    text("暂时无法翻译")
                        .key("translate-error-title")
                        .font(ROW_TITLE)
                        .color(p.error)
                        .selectable(true)
                        .selection_color(p.selection()),
                )
                .child(selectable_text(
                    message,
                    "translate-error",
                    ROW_DESC,
                    p.error,
                    p,
                ));
        }
    }
    // 词条按出现顺序排在译文下面。
    if let DictStatus::Found(entries) = &state.dict_status {
        for entry in &entries.entries {
            panel = panel.child(dict_panel::entry_view(entry, p));
        }
        if !entries.missing.is_empty() {
            panel = panel.child(selectable_text(
                &format!("词库未收录：{}", entries.missing.join("、")),
                "dict-missing",
                DICT_NOTE,
                p.t.text_secondary,
                p,
            ));
        }
    }
    // 查词过程中的提示与失败原因同样留在输出区里。
    match &state.dict_status {
        DictStatus::Loading { word } => {
            panel = panel.child(selectable_text(
                &format!("正在查词典：{word}"),
                "dict-note",
                DICT_NOTE,
                p.t.text_secondary,
                p,
            ));
        }
        DictStatus::Failed { message } => {
            panel = panel
                .child(selectable_text(
                    "词典不可用",
                    "dict-error-title",
                    ROW_TITLE,
                    p.error,
                    p,
                ))
                .child(selectable_text(message, "dict-error", ROW_DESC, p.error, p));
        }
        DictStatus::Hidden | DictStatus::Found(_) => {}
    }
    // 朗读失败时把原因留在输出区里，不打断译文和词条。
    if let Some(message) = &state.speech_error {
        panel = panel.child(selectable_text(
            &format!("语音播放失败：{message}"),
            "dict-speech-error",
            DICT_NOTE,
            p.error,
            p,
        ));
    }
    panel
}

/// 译文与词条之间的分隔线：1px 高、铺满宽度，用卡片描边色。
fn divider(p: &Palette) -> El {
    el().key("translate-divider")
        .w_full()
        .h(1.0)
        .fill(p.t.card_border)
}

/// 输出区里一行可选中的文字：灰色提示语同样能选中复制。
fn selectable_text(
    content: &str,
    key: &str,
    font: rune::tok::TextStyle,
    color: Color,
    p: &Palette,
) -> El {
    text(content.to_owned())
        .key(key)
        .font(font)
        .color(color)
        .wrap()
        .selectable(true)
        .selection_color(p.selection())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state_for_test;
    use crate::model::Direction;
    use crate::test_support::TempDir;
    use rune::{Env, Key, KeyEvent, Mods, PhysicalKeyCode, Runtime, TextEdit};

    fn runtime(state: State) -> Runtime<State> {
        Runtime::new(state, view, TRANSLATE_WINDOW_SIZE, Env::new(false, 1.0))
    }

    /// 把一个词条包成界面上用的多词条状态。
    fn found(entry: crate::dictionary::Entry) -> crate::app::DictStatus {
        crate::app::DictStatus::Found(Box::new(crate::app::DictEntries {
            entries: vec![entry],
            ..crate::app::DictEntries::default()
        }))
    }

    /// 模拟用户把光标放进输入框并按回车；界面只支持这一种提交方式。
    fn press_enter(rt: &mut Runtime<State>) {
        let (x, y) = rt.find("translate-input").expect("input field");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: rune::Mods::NONE,
        });
        rt.frame(0.0);
    }

    #[test]
    fn view_has_title_only_close_and_input_output() {
        let dir = TempDir::new("translate-ui");
        let mut rt = runtime(state_for_test(dir.path().join("glossaConfig.toml")));
        rt.frame(0.0);
        assert!(rt.find("translate-window").is_some());
        assert!(rt.find("translate-title").is_some());
        assert!(rt.find("translate-close").is_some());
        assert!(rt.find("translate-input").is_some());
        // 界面不再有“翻译”按钮，只支持回车提交。
        assert!(rt.find("translate-submit").is_none());
        assert!(rt.find("translate-output").is_some());
        assert!(rt.find("translate-hint").is_some());
    }

    #[test]
    fn device_line_shows_the_startup_probe_result() {
        let dir = TempDir::new("translate-device");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.device_note = "运行设备：GPU（自动）".to_owned();
        let mut rt = runtime(state);
        rt.frame(0.0);
        // 还没点翻译，设备信息就已经显示。
        let device = rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("translate-device"))
            .expect("device line");
        assert_eq!(device.label.as_deref(), None);
        assert!(rt.find("translate-device").is_some());
        assert_eq!(rt.state.translate_status, TranslateStatus::Idle);
    }

    #[test]
    fn light_and_dark_themes_use_different_titlebar_colors() {
        let dark = Palette::new(true, 1.0);
        let light = Palette::new(false, 1.0);
        assert_ne!(dark.titlebar, light.titlebar);
        assert_ne!(dark.titlebar_text, light.titlebar_text);
    }

    #[test]
    fn idle_state_has_no_dictionary_panel() {
        let dir = TempDir::new("translate-dict-idle");
        let mut rt = runtime(state_for_test(dir.path().join("glossaConfig.toml")));
        rt.frame(0.0);
        assert!(rt.find("dict-panel").is_none());
    }

    /// 词条内容必须画在输出区里面，而不是另起一块面板。
    #[test]
    fn dictionary_content_lives_inside_the_single_output_panel() {
        let dir = TempDir::new("translate-dict-inside");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.dict_status = found(sample_entry());
        let mut rt = runtime(state);
        rt.frame(0.0);
        let rect_of = |rt: &Runtime<State>, key: &str| {
            rt.elements()
                .into_iter()
                .find(|element| element.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("{key} 必须存在"))
                .rect
        };
        let output = rect_of(&rt, "translate-output");
        let panel = rect_of(&rt, "dict-panel");
        // 词条矩形完整落在输出区矩形之内，说明它嵌在输出区里而不是另起一块。
        assert!(
            panel[0] >= output[0]
                && panel[1] >= output[1]
                && panel[0] + panel[2] <= output[0] + output[2]
                && panel[1] + panel[3] <= output[1] + output[3],
            "词条 {panel:?} 应完整落在输出区 {output:?} 之内"
        );
        // 只剩一个输出区：词条有内容时不再显示空提示。
        assert!(rt.find("translate-hint").is_none());
    }

    /// 音标跟着词头显示在词条里，位于单词右侧；输入与输出之间的那一行只留运行设备。
    #[test]
    fn phonetics_sit_next_to_the_headword_inside_the_entry() {
        let dir = TempDir::new("translate-phonetics");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.device_note = "运行设备：CPU".to_owned();
        state.dict_status = found(sample_entry());
        let mut rt = runtime(state);
        rt.frame(0.0);
        let rect_of = |rt: &Runtime<State>, key: &str| {
            rt.elements()
                .into_iter()
                .find(|element| element.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("{key} 必须存在"))
                .rect
        };
        let headword = rect_of(&rt, "dict-headword");
        let us = rect_of(&rt, "dict-phonetic-US");
        let info = rect_of(&rt, "translate-info");
        // 音标在词头右侧、同一行。
        assert!(
            us[0] + 0.5 >= headword[0] + headword[2],
            "音标应在词头右侧：词头 {headword:?}，音标 {us:?}"
        );
        assert!(
            (us[1] - headword[1]).abs() < 8.0,
            "音标与词头应在同一行：词头 {headword:?}，音标 {us:?}"
        );
        // 信息行在输出区之上，音标不应再出现在那里。
        assert!(
            us[1] > info[1],
            "音标应在信息行之下（词条内），信息行 {info:?}，音标 {us:?}"
        );
        // 音标必须是灰色次要文字，而不是和词头同色的正文。
        // 这里沿用 `runtime()` 的浅色外观，保证取值和界面实际渲染一致。
        let palette = Palette::new(false, 1.0);
        let color_of = |rt: &Runtime<State>, key: &str| {
            rt.elements()
                .into_iter()
                .find(|element| element.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("{key} 必须存在"))
                .text_color
        };
        assert_eq!(
            color_of(&rt, "dict-phonetic-US"),
            Some(palette.t.text_secondary)
        );
        assert_eq!(color_of(&rt, "dict-headword"), Some(palette.t.text));
    }

    /// 朗读按钮在词头行最右侧、音标右边；没有音标时同样靠右。
    #[test]
    fn speak_button_sits_at_the_right_end_of_the_headword_row() {
        let dir = TempDir::new("translate-speak");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.dict_status = found(sample_entry());
        let mut rt = runtime(state);
        rt.frame(0.0);
        let element_of = |rt: &Runtime<State>, key: &str| {
            rt.elements()
                .into_iter()
                .find(|element| element.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("{key} 必须存在"))
        };
        let headword = element_of(&rt, "dict-headword").rect;
        let us = element_of(&rt, "dict-phonetic-US").rect;
        let row = element_of(&rt, "dict-headword-row").rect;
        let speak = element_of(&rt, "dict-speak");
        // 按钮在音标右侧、和词头同一行。
        assert!(
            speak.rect[0] > us[0] + us[2],
            "朗读按钮应在音标右侧：音标 {us:?}，按钮 {:?}",
            speak.rect
        );
        assert!(
            (speak.rect[1] - headword[1]).abs() < 12.0,
            "朗读按钮应与词头同一行：词头 {headword:?}，按钮 {:?}",
            speak.rect
        );
        // 按钮右边缘贴住词头行右边缘，也就是整行最右侧。
        let row_right = row[0] + row[2];
        let speak_right = speak.rect[0] + speak.rect[2];
        assert!(
            (row_right - speak_right).abs() < 1.5,
            "朗读按钮应靠到行最右侧：行右 {row_right}，按钮右 {speak_right}"
        );
        assert_eq!(speak.role, "button");
        assert_eq!(speak.label.as_deref(), Some("朗读 knot"));
    }

    /// 词条没有音标时，朗读按钮仍然存在并靠右。
    #[test]
    fn speak_button_stays_right_aligned_without_phonetics() {
        let dir = TempDir::new("translate-speak-no-ipa");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        let mut entry = sample_entry();
        entry.pronunciations.clear();
        state.dict_status = found(entry);
        let mut rt = runtime(state);
        rt.frame(0.0);
        let rect_of = |rt: &Runtime<State>, key: &str| {
            rt.elements()
                .into_iter()
                .find(|element| element.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("{key} 必须存在"))
                .rect
        };
        assert!(
            rt.find("dict-phonetic-US").is_none(),
            "没有音标时不应显示音标"
        );
        let row = rect_of(&rt, "dict-headword-row");
        let speak = rect_of(&rt, "dict-speak");
        let row_right = row[0] + row[2];
        let speak_right = speak[0] + speak[2];
        assert!(
            (row_right - speak_right).abs() < 1.5,
            "没有音标时朗读按钮仍应靠右：行右 {row_right}，按钮右 {speak_right}"
        );
    }

    /// 语音播放失败的原因显示在输出区里。
    #[test]
    fn speech_failure_is_shown_in_the_output_panel() {
        let dir = TempDir::new("translate-speech-error");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.speech_error = Some("系统语音合成不可用".to_owned());
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("dict-speech-error").is_some());
    }

    /// 译文占第一行，下面一条 1px 分隔线，再往下才是词条。
    #[test]
    fn translation_sits_above_a_divider_and_the_entries() {
        let dir = TempDir::new("translate-order");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_status = TranslateStatus::Ready {
            direction: Direction::EnToZh,
            text: "免费的".to_owned(),
            device: "运行设备：CPU".to_owned(),
        };
        state.dict_status = found(sample_entry());
        let mut rt = runtime(state);
        rt.frame(0.0);
        let y_of = |rt: &Runtime<State>, key: &str| {
            rt.elements()
                .into_iter()
                .find(|element| element.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("{key} 必须存在"))
                .rect[1]
        };
        let translated = y_of(&rt, "translate-result");
        let divider = y_of(&rt, "translate-divider");
        let headword = y_of(&rt, "dict-headword");
        assert!(translated < divider, "译文必须在分隔线之上");
        assert!(divider < headword, "词条必须在分隔线之下");
    }

    /// 模型译文右侧也有朗读按钮，位于译文行、词条上方。
    #[test]
    fn translation_result_has_a_speak_button_above_the_entries() {
        let dir = TempDir::new("translate-result-speak");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_status = TranslateStatus::Ready {
            direction: Direction::ZhToEn,
            text: "The weather is very nice today.".to_owned(),
            device: "运行设备：CPU".to_owned(),
        };
        state.dict_status = found(sample_entry());
        let mut rt = runtime(state);
        rt.frame(0.0);
        let element_of = |rt: &Runtime<State>, key: &str| {
            rt.elements()
                .into_iter()
                .find(|element| element.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("{key} 必须存在"))
        };
        let result = element_of(&rt, "translate-result").rect;
        let speak = element_of(&rt, "translate-result-speak");
        let divider = element_of(&rt, "translate-divider").rect;
        let headword = element_of(&rt, "dict-headword").rect;
        assert_eq!(speak.role, "button");
        assert_eq!(speak.label.as_deref(), Some("朗读译文"));
        assert!(
            speak.rect[0] > result[0],
            "朗读按钮应在译文右侧：译文 {result:?}，按钮 {:?}",
            speak.rect
        );
        assert!(
            (speak.rect[1] - result[1]).abs() < 12.0,
            "朗读按钮应与译文同一行：译文 {result:?}，按钮 {:?}",
            speak.rect
        );
        assert!(
            speak.rect[1] < divider[1] && divider[1] < headword[1],
            "朗读按钮应在词条上方：按钮 {:?}，分隔线 {divider:?}，词头 {headword:?}",
            speak.rect
        );
    }

    /// 没有词条时，译文右侧的朗读按钮仍然显示。
    #[test]
    fn translation_result_speak_button_shows_without_entries() {
        let dir = TempDir::new("translate-result-speak-alone");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_status = TranslateStatus::Ready {
            direction: Direction::EnToZh,
            text: "免费的".to_owned(),
            device: "运行设备：CPU".to_owned(),
        };
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("translate-result-speak").is_some());
        assert!(rt.find("translate-divider").is_none());
    }

    /// 没有词条时不画分隔线，避免输出区里出现一条孤零零的横线。
    #[test]
    fn the_divider_is_absent_when_no_entries_were_found() {
        let dir = TempDir::new("translate-no-divider");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_status = TranslateStatus::Ready {
            direction: Direction::ZhToEn,
            text: "free".to_owned(),
            device: "运行设备：CPU".to_owned(),
        };
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("translate-divider").is_none());
    }

    /// 灰色补充信息也要能选中复制。
    #[test]
    fn muted_text_in_the_output_panel_is_selectable() {
        let dir = TempDir::new("translate-muted-select");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.dict_status = found(sample_entry());
        let mut rt = runtime(state);
        rt.frame(0.0);
        for key in ["dict-summary", "dict-forms", "dict-relations"] {
            let rect = rt
                .elements()
                .into_iter()
                .find(|element| element.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("{key} 必须存在"))
                .rect;
            let y = rect[1] + rect[3] * 0.5;
            rt.pointer_down(rect[0] + 1.0, y);
            rt.pointer_move(rect[0] + rect[2] * 0.5, y);
            rt.pointer_up(rect[0] + rect[2] * 0.5, y);
            rt.frame(0.0);
            let selected = rt
                .elements()
                .into_iter()
                .find(|element| element.key.as_deref() == Some(key))
                .expect("text");
            assert!(
                selected.selected.is_some_and(|text| !text.is_empty()),
                "{key} 必须能选中"
            );
        }
    }

    /// 供上面几条测试复用的词条。
    fn sample_entry() -> crate::dictionary::Entry {
        crate::dictionary::Entry {
            headword: "knot".to_owned(),
            summary: "名词：绳结或难题".to_owned(),
            pos_groups: vec![crate::dictionary::PosGroup {
                pos: "noun".to_owned(),
                meanings: vec![crate::dictionary::Meaning {
                    priority: crate::dictionary::Priority::Core,
                    gloss: Some("绳结".to_owned()),
                    explanation: "绳子绕成的结".to_owned(),
                }],
                forms: vec![crate::dictionary::Form {
                    text: "knots".to_owned(),
                    tags: vec!["plural".to_owned()],
                }],
                relations: vec![crate::dictionary::Relation {
                    kind: "synonym".to_owned(),
                    word: "tie".to_owned(),
                }],
            }],
            pronunciations: vec![
                crate::dictionary::Pronunciation {
                    region: Some("US".to_owned()),
                    ipa: "/nɑt/".to_owned(),
                },
                crate::dictionary::Pronunciation {
                    region: Some("UK".to_owned()),
                    ipa: "/nɒt/".to_owned(),
                },
            ],
        }
    }

    #[test]
    fn a_found_word_shows_pos_meanings_and_both_phonetics() {
        let dir = TempDir::new("translate-dict-found");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.dict_status = found(sample_entry());
        let mut rt = runtime(state);
        rt.frame(0.0);
        // 词条内容渲染在唯一输出区里：词性、释义都要出现。
        assert!(rt.find("dict-panel").is_some());
        assert!(rt.find("dict-headword").is_some());
        assert!(rt.find("dict-pos").is_some());
        assert!(rt.find("dict-gloss").is_some());
        assert!(rt.find("dict-explanation").is_some());
        assert!(rt.find("dict-forms").is_some());
        assert!(rt.find("dict-relations").is_some());
        assert!(rt.find("dict-phonetics").is_some());
        let phonetics = rt
            .elements()
            .into_iter()
            .filter(|element| {
                element
                    .key
                    .as_deref()
                    .is_some_and(|key| key.starts_with("dict-phonetic-"))
            })
            .count();
        assert_eq!(phonetics, 2, "US 和 UK 两条音标都要显示");
    }

    #[test]
    fn a_word_missing_from_the_dictionary_falls_back_to_the_model() {
        let dir = TempDir::new("translate-dict-fallback");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.settings.model_file = dir.path().join("missing.gguf").display().to_string();
        state.dict_status = crate::app::DictStatus::Loading {
            word: "absent".to_owned(),
        };
        // 代号与当前一致，模拟刚刚完成的查词任务。
        let generation = state.translate_generation;
        let completed = crate::app::Completed {
            generation,
            outcome: crate::app::Outcome::Dictionary(Box::new(crate::app::DictEntries {
                missing: vec!["absent".to_owned()],
                ..crate::app::DictEntries::default()
            })),
        };
        let mut rt = runtime(state);
        // 后台回调在界面线程上应用结局；这里直接调用同一个函数。
        rt.update(move |state, tx| {
            assert!(crate::app::apply_completed(state, completed));
            tx.instant();
        });
        // 词库没有这个词时自动交给模型，界面直接进入“正在翻译”。
        assert_eq!(
            rt.state.translate_status,
            TranslateStatus::Loading {
                direction: Direction::EnToZh
            }
        );
    }

    #[test]
    fn ready_state_shows_detected_direction_and_result() {
        let dir = TempDir::new("translate-ready");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_status = TranslateStatus::Ready {
            direction: Direction::EnToZh,
            text: "免费".to_owned(),
            device: "运行设备：CPU".to_owned(),
        };
        let mut rt = runtime(state);
        rt.frame(0.0);
        // 方向显示在上方下拉框里，结果区不再重复；运行设备单独占输入框下方一行。
        assert!(rt.find("translate-direction-select").is_some());
        assert!(rt.find("translate-direction").is_none());
        assert!(rt.find("translate-device").is_some());
        assert!(rt.find("translate-result").is_some());
        assert!(rt.find("translate-hint").is_none());
        assert_eq!(rt.state.translate_direction_hint(), Some(Direction::EnToZh));
    }

    #[test]
    fn result_text_can_be_selected_for_copying() {
        let dir = TempDir::new("translate-select");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_status = TranslateStatus::Ready {
            direction: Direction::EnToZh,
            text: "免费使用".to_owned(),
            device: "运行设备：CPU".to_owned(),
        };
        let mut rt = runtime(state);
        rt.frame(0.0);
        let rect = rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("translate-result"))
            .expect("result text")
            .rect;
        let y = rect[1] + rect[3] * 0.5;
        rt.pointer_down(rect[0] + 1.0, y);
        rt.pointer_move(rect[0] + rect[2] * 0.5, y);
        rt.pointer_up(rect[0] + rect[2] * 0.5, y);
        rt.frame(0.0);
        let selected = rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("translate-result"))
            .expect("result text")
            .selected;
        assert!(
            selected.is_some_and(|text| !text.is_empty()),
            "译文必须能选中"
        );
    }

    /// 改输入框内容时，旧译文和旧词条立刻消失，不再依赖逐帧 poll。
    #[test]
    fn editing_the_input_clears_the_result_without_polling() {
        let dir = TempDir::new("translate-edit-ui");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_input = TextEdit::new("knot");
        state.translate_status = TranslateStatus::Ready {
            direction: Direction::EnToZh,
            text: "结".to_owned(),
            device: "运行设备：CPU".to_owned(),
        };
        state.dict_status = found(sample_entry());
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("translate-result").is_some());
        let (x, y) = rt.find("translate-input").expect("input field");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        rt.key(KeyEvent {
            key: Key::Text("x".into()),
            mods: rune::Mods::NONE,
        });
        rt.frame(0.0);
        assert_eq!(rt.state.translate_status, TranslateStatus::Idle);
        assert_eq!(rt.state.dict_status, DictStatus::Hidden);
        assert!(rt.find("translate-result").is_none());
    }

    #[test]
    fn error_without_direction_shows_only_the_error() {
        let dir = TempDir::new("translate-error");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_status = TranslateStatus::Error {
            direction: None,
            message: "只支持中文、英文和数字".to_owned(),
        };
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("translate-error").is_some());
        assert!(rt.find("translate-direction").is_none());
    }

    #[test]
    fn auto_direction_shows_the_detected_direction_in_the_select() {
        let dir = TempDir::new("translate-auto-label");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_input = TextEdit::new("免费");
        state.settings.model_file = dir.path().join("missing.gguf").display().to_string();
        let mut rt = runtime(state);
        rt.frame(0.0);
        press_enter(&mut rt);
        // 自动模式下识别出中文后，下拉框直接显示该方向，而不是“自动”。
        assert_eq!(rt.state.translate_direction_hint(), Some(Direction::ZhToEn));
        let label = rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("translate-direction-select"))
            .and_then(|element| element.label)
            .unwrap_or_default();
        assert!(label.contains("中文 → 英文"), "{label}");
    }

    #[test]
    fn pressing_translate_auto_detects_english_and_starts_work() {
        let dir = TempDir::new("translate-submit");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_input = TextEdit::new("free");
        state.settings.model_file = dir.path().join("missing.gguf").display().to_string();
        let mut rt = runtime(state);
        rt.frame(0.0);
        press_enter(&mut rt);
        // 单个英文单词先查离线词典，不启动模型。
        assert_eq!(
            rt.state.dict_status,
            crate::app::DictStatus::Loading {
                word: "free".to_owned()
            }
        );
        assert_eq!(rt.state.translate_status, TranslateStatus::Idle);
    }

    #[test]
    fn enter_in_input_submits_the_text() {
        let dir = TempDir::new("translate-enter");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_input = TextEdit::new("免费");
        state.settings.model_file = dir.path().join("missing.gguf").display().to_string();
        let mut rt = runtime(state);
        rt.frame(0.0);
        let (x, y) = rt.find("translate-input").expect("input field");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        rt.key(KeyEvent {
            key: rune::Key::Enter,
            mods: rune::Mods::NONE,
        });
        rt.frame(0.0);
        assert_eq!(
            rt.state.translate_status,
            TranslateStatus::Loading {
                direction: Direction::ZhToEn
            }
        );
    }

    #[test]
    fn direction_select_shows_auto_by_default_and_a_fixed_choice_wins() {
        let dir = TempDir::new("translate-direction");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_input = TextEdit::new("免费");
        state.settings.model_file = dir.path().join("missing.gguf").display().to_string();
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("translate-direction-select").is_some());
        assert_eq!(
            rt.state
                .translate_direction
                .label_for(rt.state.translate_direction_hint()),
            "自动"
        );

        // 选成“英文 → 中文”后，即使输入是中文也按所选方向翻译。
        rt.update(|state, _| {
            state.translate_direction = crate::app::DirectionChoice::Fixed(Direction::EnToZh)
        });
        rt.frame(0.0);
        press_enter(&mut rt);
        assert_eq!(
            rt.state.translate_status,
            TranslateStatus::Loading {
                direction: Direction::EnToZh
            }
        );
    }

    #[test]
    fn escape_closes_the_translate_window() {
        let dir = TempDir::new("translate-escape");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_input = TextEdit::new("免费");
        state.translate_direction = crate::app::DirectionChoice::Fixed(Direction::ZhToEn);
        state.translate_status = TranslateStatus::Ready {
            direction: Direction::ZhToEn,
            text: "free".to_owned(),
            device: "运行设备：CPU".to_owned(),
        };
        let mut rt = runtime(state);
        rt.update(|state, tx| {
            assert!(on_key_capture(
                state,
                &KeyEvent {
                    key: Key::Escape,
                    mods: rune::Mods::NONE,
                },
                tx,
            ));
            assert_eq!(state.translate_input.text, "");
            assert_eq!(state.translate_direction, crate::app::DirectionChoice::Auto);
            assert_eq!(state.translate_status, TranslateStatus::Idle);
        });
        assert_eq!(rt.take_shell_request(), Some(rune::Shell::Close));
    }

    #[test]
    fn modified_escape_does_not_close_the_translate_window() {
        let dir = TempDir::new("translate-modified-escape");
        let mut rt = runtime(state_for_test(dir.path().join("glossaConfig.toml")));
        rt.update(|state, tx| {
            assert!(!on_key_capture(
                state,
                &KeyEvent {
                    key: Key::Escape,
                    mods: rune::Mods {
                        shift: true,
                        ..rune::Mods::NONE
                    },
                },
                tx,
            ));
        });
        assert_eq!(rt.take_shell_request(), None);
    }

    #[test]
    fn focusing_the_window_moves_focus_to_the_input() {
        let dir = TempDir::new("translate-focus");
        let mut rt = runtime(state_for_test(dir.path().join("glossaConfig.toml")));
        rt.frame(0.0);
        rt.update(|state, tx| focus_input(state, true, tx));
        rt.frame(0.0);
        let input = rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("translate-input"))
            .expect("input field");
        assert!(input.focused);
    }

    #[test]
    fn ctrl_shift_v_pastes_the_clipboard_into_the_input() {
        let dir = TempDir::new("translate-paste");
        let mut rt = runtime(state_for_test(dir.path().join("glossaConfig.toml")));
        rt.hooks.on_key_capture = Some(on_key_capture);
        let clipboard = rune::clipboard::memory();
        clipboard.set_text("粘贴内容");
        rt.use_clipboard(&clipboard);
        rt.frame(0.0);
        rt.update(|state, _| state.translate_input.focused = true);
        rt.frame(0.0);
        rt.key_with(
            KeyEvent {
                key: Key::Command('v'),
                mods: Mods {
                    shift: true,
                    ctrl: true,
                    cmd: true,
                    ..Mods::NONE
                },
            },
            PhysicalKeyCode::KeyV,
            Some('v'),
        );
        rt.frame(0.0);
        rt.frame(0.0);
        assert_eq!(rt.state.translate_input.text, "粘贴内容");
    }
}
