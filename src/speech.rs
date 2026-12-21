//! 系统语音合成：用 Windows 自带的 SAPI 5 朗读单词和译文。
//!
//! 语音引擎是进程内共享的单个实例，首次点击播放时才启动，平时不占用 SAPI 资源。

use std::sync::OnceLock;

use rune::AppHandle;
use rune::speech::{Speech, SpeechOptions};

use crate::app::State;

/// 美式英语语音标签：朗读英文单词固定用它。
pub const US_ENGLISH: &str = "en-US";
/// 中文语音标签：译文是中文时使用。
pub const CHINESE: &str = "zh-CN";

static ENGINE: OnceLock<Speech> = OnceLock::new();

fn engine() -> &'static Speech {
    ENGINE.get_or_init(Speech::new)
}

/// 按文本内容选择朗读语言：含汉字用中文语音，其余用美式英语语音。
pub fn language_for(text: &str) -> &'static str {
    if text.chars().any(is_han) {
        CHINESE
    } else {
        US_ENGLISH
    }
}

fn is_han(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2A6DF
    )
}

/// 指定语言的朗读选项；系统没有精确匹配时由 SAPI 选择同语种的其它语音。
pub fn options_for(language: &str) -> SpeechOptions {
    SpeechOptions::new().language(language)
}

/// 朗读一段文本；在后台线程执行，避免首次启动 SAPI 时卡住界面。
///
/// 失败原因通过 `AppHandle::update_if` 写回 `State::speech_error`，界面据此提示。
pub fn speak(text: String, language: String, handle: Option<AppHandle<State>>) {
    let spawn_error_handle = handle.clone();
    let spawned = rune::task::spawn("glossa speech", move || {
        let outcome =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| speak_now(&text, &language)))
                .unwrap_or_else(|_| Err("语音播放任务异常退出".to_owned()));
        if let Err(message) = outcome
            && let Some(handle) = handle
        {
            handle.update_if(move |state, tx| {
                state.speech_error = Some(message);
                tx.instant();
                true
            });
        }
    });
    if let Err(error) = spawned {
        // 连后台线程都开不出来时直接写回失败原因。
        if let Some(handle) = spawn_error_handle {
            let message = format!("无法启动语音播放任务：{error}");
            handle.update_if(move |state, tx| {
                state.speech_error = Some(message);
                tx.instant();
                true
            });
        }
    }
}

/// 同步执行一次朗读，返回失败原因；测试直接调用它。
pub fn speak_now(text: &str, language: &str) -> Result<(), String> {
    let speech = engine();
    if !speech.is_available() {
        return Err("系统语音合成不可用；请确认 Windows 的语音功能已安装".to_owned());
    }
    // 没有对应语种的语音时宁可报错，也不要用别的语言去念。
    let primary = language.split(['-', '_']).next().unwrap_or(language);
    let has_voice = speech.voices().iter().any(|voice| {
        voice
            .language
            .split(['-', '_'])
            .next()
            .is_some_and(|part| part.eq_ignore_ascii_case(primary))
    });
    if !has_voice {
        return Err(format!(
            "未找到 {language} 语音；请在 Windows 设置中安装对应语音"
        ));
    }
    speech.speak(text.to_owned(), &options_for(language));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::speech::SpeechEvent;

    #[test]
    fn picks_chinese_for_han_text_and_us_english_otherwise() {
        assert_eq!(language_for("hello"), US_ENGLISH);
        assert_eq!(language_for("免费的"), CHINESE);
        assert_eq!(language_for("你好 world"), CHINESE);
        assert_eq!(language_for("123"), US_ENGLISH);
        assert_eq!(options_for(US_ENGLISH).language_tag(), Some(US_ENGLISH));
        assert_eq!(options_for(CHINESE).language_tag(), Some(CHINESE));
    }

    /// 手动验证真实播放（英文、中文各一次）：
    /// `cargo test speech::tests::sapi_speaks_english_and_chinese -- --ignored`。
    #[test]
    #[ignore = "会实际调用系统 TTS 并播放声音"]
    fn sapi_speaks_english_and_chinese() {
        let speech = engine();
        assert!(speech.is_available(), "Windows SAPI 语音不可用");
        let voices = speech.voices();
        assert!(
            voices
                .iter()
                .any(|voice| voice.language.eq_ignore_ascii_case("en-US")),
            "系统未安装 en-US 语音"
        );
        assert!(
            voices
                .iter()
                .any(|voice| voice.language.eq_ignore_ascii_case("zh-CN")),
            "系统未安装 zh-CN 语音"
        );
        speak_and_wait(speech, "hello", US_ENGLISH);
        speak_and_wait(speech, "你好", CHINESE);
    }

    fn speak_and_wait(speech: &Speech, text: &str, language: &str) {
        speak_now(text, language).expect("调用朗读");
        let mut started = false;
        for _ in 0..100 {
            for event in speech.take_events() {
                match event {
                    SpeechEvent::Started { .. } => started = true,
                    SpeechEvent::Finished { .. } => {
                        assert!(started, "还没开始就结束了");
                        return;
                    }
                    SpeechEvent::Failed { error, .. } => panic!("语音播放失败：{error}"),
                    _ => {}
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("{language} 语音没有在预期时间内完成");
    }
}
