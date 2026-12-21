//! Kokoro-82M 模型朗读：sherpa-onnx 合成语音，rodio 播放。
//!
//! 模型文件与 sherpa-onnx 运行库都放在 exe 同目录；模型目录可在设置里修改。

use std::num::{NonZeroU16, NonZeroU32};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, Player};
use sherpa_onnx::{
    GenerationConfig, OfflineTts, OfflineTtsConfig, OfflineTtsKokoroModelConfig,
    OfflineTtsModelConfig,
};

use super::CHINESE;

const MODEL_FILE_NAMES: [&str; 2] = ["model.onnx", "model.int8.onnx"];
const REQUIRED_FILES: [&str; 4] = [
    "voices.bin",
    "tokens.txt",
    "lexicon-us-en.txt",
    "lexicon-zh.txt",
];
const RULE_FILES: [&str; 3] = ["date-zh.fst", "phone-zh.fst", "number-zh.fst"];
const ENGLISH_SPEAKER: i32 = 0;
const CHINESE_SPEAKER_V1_1: i32 = 3;
const CHINESE_SPEAKER_V1_0: i32 = 45;
const NUM_THREADS: i32 = 2;

struct LoadedModel {
    dir: PathBuf,
    tts: OfflineTts,
}

static MODEL: OnceLock<Mutex<Option<LoadedModel>>> = OnceLock::new();

fn model_cache() -> &'static Mutex<Option<LoadedModel>> {
    MODEL.get_or_init(|| Mutex::new(None))
}

fn find_model_file(dir: &Path) -> Option<PathBuf> {
    MODEL_FILE_NAMES
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())
}

fn validate_model_dir(dir: &Path) -> Result<PathBuf, String> {
    if !dir.is_dir() {
        return Err(format!(
            "找不到 TTS 模型文件夹：{}；请在设置中选择正确的 TTS 模型位置",
            dir.display()
        ));
    }
    let model = find_model_file(dir);
    let mut missing: Vec<&str> = REQUIRED_FILES
        .iter()
        .copied()
        .filter(|name| !dir.join(name).is_file())
        .collect();
    if model.is_none() {
        missing.insert(0, "model.onnx（或 model.int8.onnx）");
    }
    if !missing.is_empty() {
        return Err(format!(
            "TTS 模型文件夹 {} 缺少文件：{}",
            dir.display(),
            missing.join("、")
        ));
    }
    model.ok_or_else(|| format!("TTS 模型文件夹 {} 缺少模型文件", dir.display()))
}

fn build_config(dir: &Path, model: &Path) -> OfflineTtsConfig {
    let path = |name: &str| dir.join(name).display().to_string();
    let lexicon = format!("{},{}", path("lexicon-us-en.txt"), path("lexicon-zh.txt"));
    let dict = dir.join("dict");
    let rules: Vec<String> = RULE_FILES
        .iter()
        .map(|name| dir.join(name))
        .filter(|path| path.is_file())
        .map(|path| path.display().to_string())
        .collect();
    OfflineTtsConfig {
        model: OfflineTtsModelConfig {
            kokoro: OfflineTtsKokoroModelConfig {
                model: Some(model.display().to_string()),
                voices: Some(path("voices.bin")),
                tokens: Some(path("tokens.txt")),
                lexicon: Some(lexicon),
                dict_dir: dict.is_dir().then(|| dict.display().to_string()),
                ..Default::default()
            },
            num_threads: NUM_THREADS,
            debug: false,
            ..Default::default()
        },
        rule_fsts: (!rules.is_empty()).then(|| rules.join(",")),
        ..Default::default()
    }
}

fn speaker_for(num_speakers: i32, language: &str) -> i32 {
    if language == CHINESE {
        if num_speakers >= 103 {
            CHINESE_SPEAKER_V1_1
        } else {
            CHINESE_SPEAKER_V1_0
        }
    } else {
        ENGLISH_SPEAKER
    }
}

fn play(samples: &[f32], sample_rate: i32) -> Result<(), String> {
    let rate = u32::try_from(sample_rate)
        .ok()
        .and_then(NonZeroU32::new)
        .ok_or_else(|| format!("TTS 模型返回了无效采样率：{sample_rate}"))?;
    let channels = NonZeroU16::new(1).ok_or_else(|| "无效的音频声道数".to_owned())?;
    let mut stream = DeviceSinkBuilder::open_default_sink()
        .map_err(|error| format!("无法打开音频输出设备：{error}"))?;
    stream.log_on_drop(false);
    let player = Player::connect_new(stream.mixer());
    player.append(SamplesBuffer::new(channels, rate, samples.to_vec()));
    player.sleep_until_end();
    Ok(())
}

/// 用 Kokoro 模型同步朗读一段文本；失败时返回中文原因。
pub(super) fn speak_now(text: &str, language: &str, dir: &Path) -> Result<(), String> {
    let dir = if dir.as_os_str().is_empty() {
        PathBuf::from(crate::settings::default_tts_model_dir())
    } else {
        dir.to_path_buf()
    };
    let model = validate_model_dir(&dir)?;

    let mut cache = model_cache()
        .lock()
        .map_err(|_| "TTS 模型缓存锁异常，请重试".to_owned())?;
    let needs_load = cache.as_ref().is_none_or(|loaded| loaded.dir != dir);
    if needs_load {
        let config = build_config(&dir, &model);
        let tts = OfflineTts::create(&config).ok_or_else(|| {
            format!(
                "无法加载 Kokoro 模型：请检查 {} 下的模型文件是否完整",
                dir.display()
            )
        })?;
        *cache = Some(LoadedModel {
            dir: dir.clone(),
            tts,
        });
    }
    let Some(loaded) = cache.as_ref() else {
        return Err("TTS 模型尚未加载".to_owned());
    };
    let config = GenerationConfig {
        sid: speaker_for(loaded.tts.num_speakers(), language),
        speed: 1.0,
        ..Default::default()
    };
    let audio = loaded
        .tts
        .generate_with_config(text, &config, None::<fn(&[f32], f32) -> bool>)
        .ok_or_else(|| "Kokoro 模型没有生成语音；请检查朗读文本和模型文件".to_owned())?;
    let samples = audio.samples();
    if samples.is_empty() {
        return Err("Kokoro 模型生成的语音为空".to_owned());
    }
    play(samples, audio.sample_rate())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use std::fs;

    fn touch(path: &Path) {
        fs::write(path, b"").expect("touch");
    }

    #[test]
    fn reports_missing_directory() {
        let dir = TempDir::new("kokoro-missing-dir");
        let missing = dir.path().join("missing");
        let error = validate_model_dir(&missing).expect_err("missing dir");
        assert!(error.contains("找不到 TTS 模型文件夹"), "{error}");
    }

    #[test]
    fn lists_all_missing_model_files() {
        let dir = TempDir::new("kokoro-missing-files");
        let error = validate_model_dir(dir.path()).expect_err("empty dir");
        assert!(error.contains("model.onnx"), "{error}");
        assert!(error.contains("voices.bin"), "{error}");
        assert!(error.contains("tokens.txt"), "{error}");
        assert!(error.contains("lexicon-us-en.txt"), "{error}");
        assert!(error.contains("lexicon-zh.txt"), "{error}");
    }

    #[test]
    fn accepts_full_precision_or_int8_model_files() {
        for model in MODEL_FILE_NAMES {
            let dir = TempDir::new("kokoro-model-file");
            touch(&dir.path().join(model));
            for required in REQUIRED_FILES {
                touch(&dir.path().join(required));
            }
            assert_eq!(
                validate_model_dir(dir.path()).expect("valid model dir"),
                dir.path().join(model)
            );
        }
    }

    #[test]
    fn picks_speaker_by_language_and_model_version() {
        assert_eq!(speaker_for(103, "en-US"), ENGLISH_SPEAKER);
        assert_eq!(speaker_for(103, CHINESE), CHINESE_SPEAKER_V1_1);
        assert_eq!(speaker_for(54, CHINESE), CHINESE_SPEAKER_V1_0);
    }

    /// 手动验证真实模型和音频设备（英文、中文各一次）：
    /// `$env:GLOSSA_TTS_MODEL_DIR='D:\Tools\Glossa'; cargo test speech::model::tests::kokoro_speaks_english_and_chinese -- --ignored`。
    #[test]
    #[ignore = "会加载 Kokoro 模型并实际播放声音"]
    fn kokoro_speaks_english_and_chinese() {
        let dir = std::env::var_os("GLOSSA_TTS_MODEL_DIR")
            .expect("请用 GLOSSA_TTS_MODEL_DIR 指定 Kokoro 模型文件夹");
        let dir = PathBuf::from(dir);
        speak_now("hello", super::super::US_ENGLISH, &dir).expect("英文朗读");
        speak_now("你好", super::super::CHINESE, &dir).expect("中文朗读");
    }
}
