//! 朗读：Windows SAPI 与 sherpa-onnx Kokoro 模型两种方案。
//!
//! 界面只调用这里的 [`speak`]，具体使用哪种方案由设置 `tts_engine` 决定。

mod model;
mod windows;

use std::path::PathBuf;

use rune::AppHandle;

use crate::app::State;
use crate::settings::TtsEngine;

pub use windows::{CHINESE, US_ENGLISH};

/// 按文本内容选择朗读语言：含汉字用中文，其余用美式英语。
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

/// 朗读一段文本；在后台线程执行，避免模型加载或音频合成卡住界面。
///
/// 失败原因通过 `AppHandle::update_if` 写回 `State::speech_error`，界面据此提示。
pub fn speak(
    text: String,
    language: String,
    engine: TtsEngine,
    model_dir: PathBuf,
    handle: Option<AppHandle<State>>,
) {
    let spawn_error_handle = handle.clone();
    let spawned = rune::task::spawn("glossa speech", move || {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            speak_now(&text, &language, engine, &model_dir)
        }))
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
pub fn speak_now(
    text: &str,
    language: &str,
    engine: TtsEngine,
    model_dir: &std::path::Path,
) -> Result<(), String> {
    match engine {
        TtsEngine::Windows => windows::speak_now(text, language),
        TtsEngine::Model => model::speak_now(text, language, model_dir),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_chinese_for_han_text_and_us_english_otherwise() {
        assert_eq!(language_for("hello"), US_ENGLISH);
        assert_eq!(language_for("免费的"), CHINESE);
        assert_eq!(language_for("你好 world"), CHINESE);
        assert_eq!(language_for("123"), US_ENGLISH);
    }

    #[test]
    fn model_engine_reports_a_missing_directory_before_loading() {
        let dir = crate::test_support::TempDir::new("speech-model-missing");
        let missing = dir.path().join("no-such-model-dir");
        let error = speak_now("hello", US_ENGLISH, TtsEngine::Model, &missing)
            .expect_err("missing model dir should fail");
        assert!(error.contains("TTS 模型文件夹"), "{error}");
    }
}
