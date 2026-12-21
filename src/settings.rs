//! 用户设置与配置文件的读写。
//!
//! 配置文件默认位于 `glossa.exe` 同级的 `glossaConfig.toml`；它本身的位置也可以修改，
//! 自定义位置记在同一目录的 `config-location.txt` 里，启动时先读这个指针文件。

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

pub const CONFIG_FILE_NAME: &str = "glossaConfig.toml";
pub const DEFAULT_TRANSLATE_SHORTCUT: &str = "ctrl+alt+q";
/// 可执行文件目录下的提示词模板文件名。
pub const PROMPT_FILE_NAME: &str = "translatePrompt.txt";

const LOCATION_FILE_NAME: &str = "config-location.txt";
const MODELS_DIR_NAME: &str = "models";
const MODEL_CONFIG_DIR_NAME: &str = "modelConfig";
const TTS_DIR_NAME: &str = "tts";
const KEY_MODEL_FILE: &str = "model_file";
const KEY_MODEL_RUNTIME: &str = "model_runtime";
const KEY_MODEL_CONFIG_DIR: &str = "model_config_dir";
const KEY_TRANSLATE_SHORTCUT: &str = "translate_shortcut";
const KEY_AUTO_START: &str = "auto_start";
const KEY_TTS_ENGINE: &str = "tts_engine";
const KEY_TTS_MODEL_DIR: &str = "tts_model_dir";

/// 运行模型使用的计算设备。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModelRuntime {
    /// 先尝试 GPU，不可用时再尝试 CPU。
    #[default]
    Auto,
    Cpu,
    Gpu,
}

impl ModelRuntime {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Cpu, Self::Gpu];

    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Cpu => "cpu",
            Self::Gpu => "gpu",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "自动",
            Self::Cpu => "CPU",
            Self::Gpu => "GPU",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "auto" => Some(Self::Auto),
            "cpu" => Some(Self::Cpu),
            "gpu" => Some(Self::Gpu),
            _ => None,
        }
    }
}

/// 朗读单词和译文使用的方案。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TtsEngine {
    /// Windows 自带的 SAPI 5 语音。
    #[default]
    Windows,
    /// 本地 sherpa-onnx 加载 Kokoro-82M 模型合成语音。
    Model,
}

impl TtsEngine {
    pub const ALL: [Self; 2] = [Self::Windows, Self::Model];

    pub fn key(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Model => "model",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Windows => "Windows 语音",
            Self::Model => "Kokoro 模型",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "windows" => Some(Self::Windows),
            "model" => Some(Self::Model),
            _ => None,
        }
    }
}

/// 设置页里的各项设置。配置文件位置由 [`load_config_location`] 单独管理。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// GGUF 模型文件或存放 GGUF 的目录；默认是 `glossa.exe` 同级的 `models` 目录。
    pub model_file: String,
    /// 传给 mistral.rs 的模型配置文件夹；默认是 `glossa.exe` 同级的 `models\modelConfig`。
    pub model_config_dir: String,
    /// 打开翻译窗口的全局快捷键，保存 Rune 的规范写法，例如 `ctrl+alt+t`。
    pub translate_shortcut: String,
    /// 运行模型使用的 CPU / GPU（默认自动）。
    pub model_runtime: ModelRuntime,
    /// 登录 Windows 后是否自动启动 Glossa。
    pub auto_start: bool,
    /// 朗读使用 Windows 语音还是 Kokoro 模型。
    pub tts_engine: TtsEngine,
    /// Kokoro 模型文件所在文件夹；默认是 `glossa.exe` 同级的 `tts` 目录。
    pub tts_model_dir: String,
}

impl Settings {
    /// 当前生效的 TTS 模型文件夹；设置为空时回退到 exe 同级的 `tts` 目录。
    pub fn tts_model_dir_path(&self) -> PathBuf {
        let text = self.tts_model_dir.trim();
        if text.is_empty() {
            PathBuf::from(default_tts_model_dir())
        } else {
            let path = PathBuf::from(text);
            if path.is_absolute() {
                path
            } else {
                exe_dir().map(|dir| dir.join(&path)).unwrap_or(path)
            }
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            model_file: default_model_file(),
            model_config_dir: default_model_config_dir(),
            translate_shortcut: DEFAULT_TRANSLATE_SHORTCUT.to_owned(),
            model_runtime: ModelRuntime::Auto,
            auto_start: false,
            tts_engine: TtsEngine::Windows,
            tts_model_dir: default_tts_model_dir(),
        }
    }
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
}

/// 默认模型位置：`glossa.exe` 同级的 `models` 目录。
pub fn default_model_file() -> String {
    exe_dir()
        .map(|dir| dir.join(MODELS_DIR_NAME).display().to_string())
        .unwrap_or_default()
}

/// 默认模型配置文件夹：`glossa.exe` 同级的 `models\modelConfig`。
pub fn default_model_config_dir() -> String {
    exe_dir()
        .map(|dir| {
            dir.join(MODELS_DIR_NAME)
                .join(MODEL_CONFIG_DIR_NAME)
                .display()
                .to_string()
        })
        .unwrap_or_default()
}

/// 默认 TTS 模型位置：`glossa.exe` 同级的 `tts` 目录。
pub fn default_tts_model_dir() -> String {
    exe_dir()
        .map(|dir| dir.join(TTS_DIR_NAME).display().to_string())
        .unwrap_or_default()
}

/// 提示词模板文件：`glossa.exe` 同级的 `translatePrompt.txt`。
pub fn prompt_file_path() -> String {
    exe_dir()
        .map(|dir| dir.join(PROMPT_FILE_NAME).display().to_string())
        .unwrap_or_default()
}

#[derive(Debug)]
pub enum SettingsError {
    Io { path: PathBuf, source: io::Error },
    Invalid { path: PathBuf, reason: String },
    MissingExeDir,
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "无法读写 {}：{source}", path.display()),
            Self::Invalid { path, reason } => {
                write!(f, "配置文件 {} 格式不正确：{reason}", path.display())
            }
            Self::MissingExeDir => f.write_str("找不到 glossa.exe 所在目录，无法确定配置文件位置"),
        }
    }
}

impl std::error::Error for SettingsError {}

/// 默认配置文件：`glossa.exe` 同级的 `glossaConfig.toml`。
pub fn default_config_path() -> Result<PathBuf, SettingsError> {
    exe_dir()
        .map(|dir| dir.join(CONFIG_FILE_NAME))
        .ok_or(SettingsError::MissingExeDir)
}

/// 当前生效的配置文件位置。指针文件不存在、为空或读不到时使用默认位置。
pub fn load_config_location(default_config: &Path) -> PathBuf {
    let location_file = default_config.with_file_name(LOCATION_FILE_NAME);
    let Ok(text) = fs::read_to_string(&location_file) else {
        return default_config.to_path_buf();
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return default_config.to_path_buf();
    }
    let path = PathBuf::from(trimmed);
    if path.is_absolute() {
        path
    } else {
        default_config
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(path)
    }
}

/// 记住配置文件位置；改回默认位置时删除指针文件。
pub fn save_config_location(default_config: &Path, active: &Path) -> Result<(), SettingsError> {
    let location_file = default_config.with_file_name(LOCATION_FILE_NAME);
    if active == default_config {
        return match fs::remove_file(&location_file) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(SettingsError::Io {
                path: location_file,
                source,
            }),
        };
    }
    write_atomic(&location_file, active.display().to_string().as_bytes())
}

/// 把设置写到新位置并记住它；`default_config` 用来定位指针文件。
pub fn switch_config_file(
    default_config: &Path,
    new_path: &Path,
    settings: &Settings,
) -> Result<(), SettingsError> {
    save(new_path, settings)?;
    save_config_location(default_config, new_path)
}

/// 读取配置；文件不存在时返回默认设置。
pub fn load(path: &Path) -> Result<Settings, SettingsError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(source) => {
            return Err(SettingsError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let table = text
        .parse::<Table>()
        .map_err(|error| invalid(path, error.to_string()))?;
    let mut settings = Settings::default();
    for (key, value) in table {
        match key.as_str() {
            KEY_MODEL_FILE => match value {
                Value::String(text) => settings.model_file = text,
                _ => return Err(invalid(path, format!("字段 {KEY_MODEL_FILE} 必须是字符串"))),
            },
            KEY_MODEL_CONFIG_DIR => match value {
                Value::String(text) => settings.model_config_dir = text,
                _ => {
                    return Err(invalid(
                        path,
                        format!("字段 {KEY_MODEL_CONFIG_DIR} 必须是字符串"),
                    ));
                }
            },
            KEY_TRANSLATE_SHORTCUT => match value {
                Value::String(text) => settings.translate_shortcut = text,
                _ => {
                    return Err(invalid(
                        path,
                        format!("字段 {KEY_TRANSLATE_SHORTCUT} 必须是字符串"),
                    ));
                }
            },
            KEY_MODEL_RUNTIME => match value {
                Value::String(text) => match ModelRuntime::from_key(&text) {
                    Some(runtime) => settings.model_runtime = runtime,
                    None => {
                        return Err(invalid(
                            path,
                            format!("字段 {KEY_MODEL_RUNTIME} 必须是 auto、cpu 或 gpu"),
                        ));
                    }
                },
                _ => {
                    return Err(invalid(
                        path,
                        format!("字段 {KEY_MODEL_RUNTIME} 必须是字符串"),
                    ));
                }
            },
            KEY_AUTO_START => match value {
                Value::Boolean(enabled) => settings.auto_start = enabled,
                _ => {
                    return Err(invalid(
                        path,
                        format!("字段 {KEY_AUTO_START} 必须是布尔值 true 或 false"),
                    ));
                }
            },
            KEY_TTS_ENGINE => match value {
                Value::String(text) => match TtsEngine::from_key(&text) {
                    Some(engine) => settings.tts_engine = engine,
                    None => {
                        return Err(invalid(
                            path,
                            format!("字段 {KEY_TTS_ENGINE} 必须是 windows 或 model"),
                        ));
                    }
                },
                _ => {
                    return Err(invalid(path, format!("字段 {KEY_TTS_ENGINE} 必须是字符串")));
                }
            },
            KEY_TTS_MODEL_DIR => match value {
                Value::String(text) => settings.tts_model_dir = text,
                _ => {
                    return Err(invalid(
                        path,
                        format!("字段 {KEY_TTS_MODEL_DIR} 必须是字符串"),
                    ));
                }
            },
            _ => {}
        }
    }
    Ok(settings)
}

/// 把设置写入 TOML 文件（先写临时文件再改名，避免写到一半损坏）。
pub fn save(path: &Path, settings: &Settings) -> Result<(), SettingsError> {
    let mut table = Table::new();
    table.insert(
        KEY_MODEL_FILE.to_owned(),
        Value::String(settings.model_file.clone()),
    );
    table.insert(
        KEY_MODEL_CONFIG_DIR.to_owned(),
        Value::String(settings.model_config_dir.clone()),
    );
    table.insert(
        KEY_TRANSLATE_SHORTCUT.to_owned(),
        Value::String(settings.translate_shortcut.clone()),
    );
    table.insert(
        KEY_MODEL_RUNTIME.to_owned(),
        Value::String(settings.model_runtime.key().to_owned()),
    );
    table.insert(
        KEY_AUTO_START.to_owned(),
        Value::Boolean(settings.auto_start),
    );
    table.insert(
        KEY_TTS_ENGINE.to_owned(),
        Value::String(settings.tts_engine.key().to_owned()),
    );
    table.insert(
        KEY_TTS_MODEL_DIR.to_owned(),
        Value::String(settings.tts_model_dir.clone()),
    );
    let mut text =
        toml::to_string_pretty(&table).map_err(|error| invalid(path, error.to_string()))?;
    text.push('\n');
    write_atomic(path, text.as_bytes())
}

fn invalid(path: &Path, reason: String) -> SettingsError {
    SettingsError::Invalid {
        path: path.to_path_buf(),
        reason,
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), SettingsError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| SettingsError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let tmp = tmp_path(path);
    fs::write(&tmp, bytes).map_err(|source| SettingsError::Io {
        path: tmp.clone(),
        source,
    })?;
    fs::rename(&tmp, path).map_err(|source| {
        let _ = fs::remove_file(&tmp);
        SettingsError::Io {
            path: path.to_path_buf(),
            source,
        }
    })
}

fn tmp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "glossaConfig".to_owned());
    path.with_file_name(format!(".{name}.tmp"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn sample() -> Settings {
        Settings {
            model_file: "D:\\models\\qwen.gguf".to_owned(),
            model_config_dir: "D:\\models\\modelConfig".to_owned(),
            translate_shortcut: "ctrl+alt+t".to_owned(),
            model_runtime: ModelRuntime::Cpu,
            auto_start: true,
            tts_engine: TtsEngine::Model,
            tts_model_dir: "D:\\models\\kokoro".to_owned(),
        }
    }

    #[test]
    fn save_then_load_roundtrips_and_writes_readable_toml() {
        let dir = TempDir::new("settings-roundtrip");
        let path = dir.path().join("nested").join(CONFIG_FILE_NAME);
        save(&path, &sample()).expect("save");
        assert_eq!(load(&path).expect("load"), sample());
        let text = fs::read_to_string(&path).expect("read back");
        assert!(text.contains("model_file = "), "{text}");
        assert!(text.contains("model_config_dir = "), "{text}");
        assert!(text.contains("translate_shortcut = "), "{text}");
        assert!(text.contains("model_runtime = \"cpu\""), "{text}");
        assert!(text.contains("auto_start = true"), "{text}");
        assert!(text.contains("tts_engine = \"model\""), "{text}");
        assert!(text.contains("tts_model_dir = "), "{text}");
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = TempDir::new("settings-missing");
        let settings = load(&dir.path().join("absent.toml")).expect("missing is not an error");
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn default_config_file_sits_next_to_the_exe() {
        let exe = std::env::current_exe().expect("current exe");
        let expected = exe.parent().expect("exe dir").join(CONFIG_FILE_NAME);
        assert_eq!(default_config_path().expect("default config"), expected);
        assert_eq!(CONFIG_FILE_NAME, "glossaConfig.toml");
    }

    #[test]
    fn default_paths_use_the_classified_directories() {
        let exe = std::env::current_exe().expect("current exe");
        let root = exe.parent().expect("exe dir");
        assert_eq!(
            default_model_file(),
            root.join("models").display().to_string()
        );
        assert_eq!(
            default_model_config_dir(),
            root.join("models")
                .join("modelConfig")
                .display()
                .to_string()
        );
        assert_eq!(
            default_tts_model_dir(),
            root.join("tts").display().to_string()
        );
    }

    #[test]
    fn broken_toml_and_wrong_field_types_are_reported() {
        let dir = TempDir::new("settings-broken");
        let broken = dir.path().join("broken.toml");
        fs::write(&broken, "model_file = [").expect("write");
        assert!(matches!(load(&broken), Err(SettingsError::Invalid { .. })));

        let wrong_type = dir.path().join("wrong.toml");
        fs::write(&wrong_type, "model_file = 42").expect("write");
        assert!(matches!(
            load(&wrong_type),
            Err(SettingsError::Invalid { .. })
        ));

        let not_table = dir.path().join("not-table.toml");
        fs::write(&not_table, "this is not toml").expect("write");
        assert!(matches!(
            load(&not_table),
            Err(SettingsError::Invalid { .. })
        ));

        let bad_runtime = dir.path().join("bad-runtime.toml");
        fs::write(&bad_runtime, "model_runtime = \"tpu\"").expect("write");
        assert!(matches!(
            load(&bad_runtime),
            Err(SettingsError::Invalid { .. })
        ));

        let bad_auto_start = dir.path().join("bad-auto-start.toml");
        fs::write(&bad_auto_start, "auto_start = \"yes\"").expect("write");
        assert!(matches!(
            load(&bad_auto_start),
            Err(SettingsError::Invalid { .. })
        ));

        let bad_tts_engine = dir.path().join("bad-tts-engine.toml");
        fs::write(&bad_tts_engine, "tts_engine = \"cloud\"").expect("write");
        assert!(matches!(
            load(&bad_tts_engine),
            Err(SettingsError::Invalid { .. })
        ));

        let bad_tts_dir = dir.path().join("bad-tts-dir.toml");
        fs::write(&bad_tts_dir, "tts_model_dir = 42").expect("write");
        assert!(matches!(
            load(&bad_tts_dir),
            Err(SettingsError::Invalid { .. })
        ));
    }

    #[test]
    fn model_runtime_keys_and_labels_roundtrip() {
        for runtime in ModelRuntime::ALL {
            assert_eq!(ModelRuntime::from_key(runtime.key()), Some(runtime));
            assert!(!runtime.label().is_empty());
        }
        assert_eq!(ModelRuntime::default(), ModelRuntime::Auto);
        assert_eq!(ModelRuntime::from_key("tpu"), None);
    }

    #[test]
    fn tts_engine_keys_and_default_model_dir() {
        for engine in TtsEngine::ALL {
            assert_eq!(TtsEngine::from_key(engine.key()), Some(engine));
            assert!(!engine.label().is_empty());
        }
        assert_eq!(TtsEngine::default(), TtsEngine::Windows);
        assert_eq!(TtsEngine::from_key("cloud"), None);
        let exe = std::env::current_exe().expect("current exe");
        let expected = exe
            .parent()
            .expect("exe dir")
            .join("tts")
            .display()
            .to_string();
        assert_eq!(default_tts_model_dir(), expected);
    }

    #[test]
    fn config_location_pointer_roundtrips_and_clears_on_default() {
        let dir = TempDir::new("settings-location");
        let default_config = dir.path().join("default").join(CONFIG_FILE_NAME);
        let custom = dir.path().join("elsewhere").join("mine.toml");

        assert_eq!(load_config_location(&default_config), default_config);

        switch_config_file(&default_config, &custom, &sample()).expect("switch");
        assert_eq!(load_config_location(&default_config), custom);
        assert_eq!(load(&custom).expect("load custom"), sample());

        switch_config_file(&default_config, &default_config, &sample()).expect("switch back");
        assert_eq!(load_config_location(&default_config), default_config);
        assert!(!default_config.with_file_name(LOCATION_FILE_NAME).exists());
    }

    #[test]
    fn relative_pointer_resolves_against_the_default_config_directory() {
        let dir = TempDir::new("settings-relative");
        let default_config = dir.path().join(CONFIG_FILE_NAME);
        fs::write(
            default_config.with_file_name(LOCATION_FILE_NAME),
            "sub\\other.toml",
        )
        .expect("write pointer");
        assert_eq!(
            load_config_location(&default_config),
            dir.path().join("sub\\other.toml")
        );
    }
}
