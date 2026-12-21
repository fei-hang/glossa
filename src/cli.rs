//! 命令行模式：直接翻译和修改设置，供 Agent 与脚本调用。

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::autostart;
use crate::model::{self, TranslateJob};
use crate::settings::{self, ModelRuntime, Settings, TtsEngine};
use crate::shortcut;

const EXIT_OK: u8 = 0;
const EXIT_FAILURE: u8 = 1;
const EXIT_USAGE: u8 = 2;

const SETTING_GROUP_GENERAL: &str = "常规";
const SETTING_KEYS: &str = "model_file、model_config_dir、model_runtime、tts_engine、tts_model_dir、translate_shortcut、auto_start、config_file";

const HELP: &str = "\
Glossa 命令行（本地翻译）

用法：
  glossa.exe <文本>                 翻译中文、英文或数字（自动判断方向）
  glossa.exe -- <文本>              翻译以 - 开头或名为 set 的文本
  glossa.exe set list               按设置页分组列出当前设置
  glossa.exe set <键>=<值>          修改一项设置
  glossa.exe --help                 显示本帮助
  glossa.exe                        打开图形界面

设置键：
  model_file           模型 GGUF 文件或目录
  model_config_dir     模型配置文件夹
  model_runtime        运行设备：auto、cpu 或 gpu
  tts_engine           朗读方案：windows 或 model
  tts_model_dir        Kokoro TTS 模型文件夹，默认是 exe 同目录
  translate_shortcut   全局快捷键，例如 ctrl+alt+q
  auto_start           开机自启：true 或 false
  config_file          Glossa 配置文件位置

说明：翻译结果写入 stdout，错误写入 stderr。
";

const SET_USAGE: &str = "\
用法：
  glossa.exe set list
  glossa.exe set <键>=<值>
";

#[derive(Debug)]
enum CliError {
    Usage(String),
    Failure(String),
}

impl CliError {
    fn exit_code(&self) -> u8 {
        match self {
            Self::Usage(_) => EXIT_USAGE,
            Self::Failure(_) => EXIT_FAILURE,
        }
    }

    fn message(&self) -> &str {
        match self {
            Self::Usage(message) | Self::Failure(message) => message,
        }
    }
}

enum SettingChange {
    Settings,
    ConfigFile(PathBuf),
}

/// 带参数启动时是否由 CLI 处理；Rune 自己的调试参数（如 --snap）继续交给 GUI。
pub fn should_handle(args: &[OsString]) -> bool {
    let Some(first) = args.first() else {
        return false;
    };
    let Some(first) = first.to_str() else {
        return true;
    };
    if matches!(first, "-h" | "--help" | "-V" | "--version" | "--" | "set") {
        return true;
    }
    !first.starts_with('-')
}

/// 执行 CLI 并返回进程退出码：0 成功，1 运行失败，2 用法或取值错误。
pub fn run(args: &[OsString]) -> u8 {
    let args = args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    match dispatch(&args) {
        Ok(()) => {
            let _ = std::io::stdout().flush();
            EXIT_OK
        }
        Err(error) => {
            eprintln!("{}", error.message());
            error.exit_code()
        }
    }
}

fn dispatch(args: &[String]) -> Result<(), CliError> {
    let Some(first) = args.first() else {
        return Err(CliError::Usage("缺少命令行参数".to_owned()));
    };
    match first.as_str() {
        "-h" | "--help" => {
            print!("{HELP}");
            Ok(())
        }
        "-V" | "--version" => {
            println!("glossa {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "--" => translate(&args[1..]),
        "set" => set_command(&args[1..]),
        _ => translate(args),
    }
}

fn translate(args: &[String]) -> Result<(), CliError> {
    let source = args.join(" ");
    let source = source.trim();
    if source.is_empty() {
        return Err(CliError::Usage("请提供要翻译的中文或英文文本".to_owned()));
    }
    let Some(direction) = model::detect_direction(source) else {
        return Err(CliError::Usage(
            "只支持中文、英文和数字，请输入要翻译的单词或句子".to_owned(),
        ));
    };
    let (_, settings) = load_settings()?;
    let job = TranslateJob {
        source: source.to_owned(),
        direction,
        model_setting: settings.model_file,
        model_config_dir: settings.model_config_dir,
        runtime: settings.model_runtime,
        prompt_file: settings::prompt_file_path(),
    };
    let cache = std::sync::Arc::new(std::sync::Mutex::new(model::ModelCache::default()));
    match model::translate(job, &cache) {
        Ok(translation) => {
            println!("{}", translation.text);
            Ok(())
        }
        Err(failure) => Err(CliError::Failure(format!(
            "翻译失败：\n{}",
            failure.message()
        ))),
    }
}

fn set_command(args: &[String]) -> Result<(), CliError> {
    if args.is_empty() {
        return Err(CliError::Usage(SET_USAGE.to_owned()));
    }
    if args[0] == "list" {
        if args.len() != 1 {
            return Err(CliError::Usage("set list 不接受额外参数".to_owned()));
        }
        let (config_file, settings) = load_settings()?;
        print!("{}", render_settings_list(&settings, &config_file));
        return Ok(());
    }
    if args.len() != 1 {
        return Err(CliError::Usage(
            "set 一次只能修改一项设置；请使用 glossa.exe set <键>=<值>".to_owned(),
        ));
    }
    let (key, value) = parse_assignment(&args[0])?;
    let default_config = settings::default_config_path()
        .map_err(|error| CliError::Failure(format!("无法确定配置文件位置：{error}")))?;
    let config_file = settings::load_config_location(&default_config);
    let mut current = settings::load(&config_file)
        .map_err(|error| CliError::Failure(format!("读取配置失败：{error}")))?;
    let previous = current.clone();
    match validate_setting(&mut current, key, value)? {
        SettingChange::Settings => {
            settings::save(&config_file, &current)
                .map_err(|error| CliError::Failure(format!("保存设置失败：{error}")))?;
            if key == "auto_start"
                && let Err(error) = autostart::set_enabled(current.auto_start)
            {
                let _ = settings::save(&config_file, &previous);
                let action = if current.auto_start {
                    "开启"
                } else {
                    "关闭"
                };
                return Err(CliError::Failure(format!("无法{action}开机自启：{error}")));
            }
            println!("已设置 {key} = {}", setting_value(&current, key)?);
        }
        SettingChange::ConfigFile(path) => {
            settings::switch_config_file(&default_config, &path, &current)
                .map_err(|error| CliError::Failure(format!("更改配置文件位置失败：{error}")))?;
            println!("config_file = {}", path.display());
        }
    }
    Ok(())
}

fn load_settings() -> Result<(PathBuf, Settings), CliError> {
    let default_config = settings::default_config_path()
        .map_err(|error| CliError::Failure(format!("无法确定配置文件位置：{error}")))?;
    let config_file = settings::load_config_location(&default_config);
    let settings = settings::load(&config_file)
        .map_err(|error| CliError::Failure(format!("读取配置失败：{error}")))?;
    Ok((config_file, settings))
}

fn parse_assignment(text: &str) -> Result<(&str, &str), CliError> {
    let Some((key, value)) = text.split_once('=') else {
        return Err(CliError::Usage(format!(
            "参数必须写成 键=值：{text}；运行 glossa.exe --help 查看用法"
        )));
    };
    let key = key.trim();
    let value = unquote(value.trim());
    if key.is_empty() {
        return Err(CliError::Usage("设置键不能为空".to_owned()));
    }
    if value.is_empty() {
        return Err(CliError::Usage(format!("设置 {key} 的值不能为空")));
    }
    Ok((key, value))
}

fn unquote(value: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner;
        }
    }
    value
}

fn validate_setting(
    settings: &mut Settings,
    key: &str,
    value: &str,
) -> Result<SettingChange, CliError> {
    match key {
        "model_file" => {
            let path = absolute_path(value)?;
            let setting = path.display().to_string();
            model::resolve_model_path(&setting)
                .map_err(|error| CliError::Usage(format!("无法设置 model_file：{error}")))?;
            settings.model_file = setting;
        }
        "model_config_dir" => {
            let path = absolute_path(value)?;
            let path_text = path.to_string_lossy();
            let dir = model::prepare_model_config_dir(&path_text)
                .map_err(|error| CliError::Usage(format!("无法设置 model_config_dir：{error}")))?;
            settings.model_config_dir = dir.display().to_string();
        }
        "model_runtime" => {
            let runtime = ModelRuntime::from_key(&value.to_ascii_lowercase()).ok_or_else(|| {
                CliError::Usage("字段 model_runtime 必须是 auto、cpu 或 gpu".to_owned())
            })?;
            settings.model_runtime = runtime;
        }
        "tts_engine" => {
            let engine = TtsEngine::from_key(&value.to_ascii_lowercase()).ok_or_else(|| {
                CliError::Usage("字段 tts_engine 必须是 windows 或 model".to_owned())
            })?;
            settings.tts_engine = engine;
        }
        "tts_model_dir" => {
            let path = absolute_path(value)?;
            if !path.is_dir() {
                return Err(CliError::Usage(format!(
                    "TTS 模型文件夹不存在：{}",
                    path.display()
                )));
            }
            settings.tts_model_dir = path.display().to_string();
        }
        "translate_shortcut" => {
            let chord = shortcut::parse(value)
                .map_err(|error| CliError::Usage(format!("快捷键无效：{error}")))?;
            shortcut::validate(&chord)
                .map_err(|error| CliError::Usage(shortcut::describe_invalid(&chord, &error)))?;
            settings.translate_shortcut = chord.to_string();
        }
        "auto_start" => {
            settings.auto_start = match value.to_ascii_lowercase().as_str() {
                "true" => true,
                "false" => false,
                _ => {
                    return Err(CliError::Usage(
                        "字段 auto_start 必须是 true 或 false".to_owned(),
                    ));
                }
            };
        }
        "config_file" => {
            let path = absolute_path(value)?;
            if path.is_dir() {
                return Err(CliError::Usage(format!(
                    "配置文件路径不能是目录：{}",
                    path.display()
                )));
            }
            return Ok(SettingChange::ConfigFile(path));
        }
        _ => {
            return Err(CliError::Usage(format!(
                "未知设置键：{key}\n可用键：{SETTING_KEYS}\n运行 glossa.exe set list 查看当前设置"
            )));
        }
    }
    Ok(SettingChange::Settings)
}

fn absolute_path(value: &str) -> Result<PathBuf, CliError> {
    let path = Path::new(value);
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }
    std::env::current_dir()
        .map(|dir| dir.join(path))
        .map_err(|error| CliError::Failure(format!("无法确定当前目录：{error}")))
}

fn setting_value(settings: &Settings, key: &str) -> Result<String, CliError> {
    match key {
        "model_file" => Ok(settings.model_file.clone()),
        "model_config_dir" => Ok(settings.model_config_dir.clone()),
        "model_runtime" => Ok(settings.model_runtime.key().to_owned()),
        "tts_engine" => Ok(settings.tts_engine.key().to_owned()),
        "tts_model_dir" => Ok(settings.tts_model_dir.clone()),
        "translate_shortcut" => Ok(settings.translate_shortcut.clone()),
        "auto_start" => Ok(settings.auto_start.to_string()),
        _ => Err(CliError::Failure(format!("内部错误：未知设置键 {key}"))),
    }
}

fn render_settings_list(settings: &Settings, config_file: &Path) -> String {
    let mut text = String::new();
    text.push_str(SETTING_GROUP_GENERAL);
    text.push('\n');
    push_setting(&mut text, "model_file", &settings.model_file, "模型文件");
    push_setting(
        &mut text,
        "model_config_dir",
        &settings.model_config_dir,
        "模型配置文件夹",
    );
    push_setting(
        &mut text,
        "model_runtime",
        settings.model_runtime.key(),
        "运行模型",
    );
    push_setting(
        &mut text,
        "tts_engine",
        settings.tts_engine.key(),
        "朗读方案",
    );
    push_setting(
        &mut text,
        "tts_model_dir",
        &settings.tts_model_dir,
        "TTS 模型位置",
    );
    push_setting(
        &mut text,
        "translate_shortcut",
        &settings.translate_shortcut,
        "打开翻译窗口快捷键",
    );
    push_setting(
        &mut text,
        "auto_start",
        &settings.auto_start.to_string(),
        "开机自启",
    );
    let config_text = config_file.display().to_string();
    push_setting(&mut text, "config_file", &config_text, "配置文件位置");
    text
}

fn push_setting(text: &mut String, key: &str, value: &str, label: &str) {
    text.push_str(&format!("  {key} = {value}  # {label}\n"));
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::test_support::TempDir;

    fn os_args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    fn sample() -> Settings {
        Settings {
            model_file: "D:\\models\\qwen.gguf".to_owned(),
            model_config_dir: "D:\\models\\modelConfig".to_owned(),
            translate_shortcut: "ctrl+alt+t".to_owned(),
            model_runtime: ModelRuntime::Cpu,
            auto_start: false,
            tts_engine: TtsEngine::Model,
            tts_model_dir: "D:\\models\\kokoro".to_owned(),
        }
    }

    #[test]
    fn decides_between_cli_and_rune_gui_flags() {
        assert!(!should_handle(&os_args(&[])));
        assert!(!should_handle(&os_args(&["--snap", "out.png"])));
        assert!(!should_handle(&os_args(&["--theme", "light"])));
        assert!(should_handle(&os_args(&["你好"])));
        assert!(should_handle(&os_args(&["set", "list"])));
        assert!(should_handle(&os_args(&["--help"])));
        assert!(should_handle(&os_args(&["--", "-x"])));
    }

    #[test]
    fn parses_assignments_with_spaces_and_quotes() {
        assert_eq!(
            parse_assignment(" model_runtime = cpu ").expect("assignment"),
            ("model_runtime", "cpu")
        );
        assert_eq!(
            parse_assignment("model_config_dir='D:\\models\\my config'").expect("quoted"),
            ("model_config_dir", "D:\\models\\my config")
        );
        assert!(parse_assignment("model_runtime").is_err());
        assert!(parse_assignment("=cpu").is_err());
        assert!(parse_assignment("model_runtime=").is_err());
    }

    #[test]
    fn list_is_grouped_like_the_settings_page() {
        let text = render_settings_list(&sample(), Path::new("D:\\cfg\\glossaConfig.toml"));
        assert!(text.starts_with("常规\n"), "{text}");
        assert!(
            text.contains("  model_file = D:\\models\\qwen.gguf  # 模型文件"),
            "{text}"
        );
        assert!(
            text.contains("  model_config_dir = D:\\models\\modelConfig  # 模型配置文件夹"),
            "{text}"
        );
        assert!(text.contains("  model_runtime = cpu  # 运行模型"), "{text}");
        assert!(text.contains("  tts_engine = model  # 朗读方案"), "{text}");
        assert!(
            text.contains("  tts_model_dir = D:\\models\\kokoro  # TTS 模型位置"),
            "{text}"
        );
        assert!(
            text.contains("  translate_shortcut = ctrl+alt+t  # 打开翻译窗口快捷键"),
            "{text}"
        );
        assert!(text.contains("  auto_start = false  # 开机自启"), "{text}");
        assert!(
            text.contains("  config_file = D:\\cfg\\glossaConfig.toml  # 配置文件位置"),
            "{text}"
        );
    }

    #[test]
    fn validates_and_normalizes_settings() {
        let temp = TempDir::new("cli-settings");
        let model = temp.path().join("model.gguf");
        fs::write(&model, b"GGUF").expect("write model");
        let config_dir = temp.path().join("modelConfig");
        let mut settings = Settings::default();

        validate_setting(&mut settings, "model_file", &model.display().to_string())
            .expect("model file");
        assert_eq!(settings.model_file, model.display().to_string());
        validate_setting(
            &mut settings,
            "model_config_dir",
            &config_dir.display().to_string(),
        )
        .expect("model config dir");
        assert!(config_dir.is_dir());
        assert_eq!(settings.model_config_dir, config_dir.display().to_string());
        validate_setting(&mut settings, "model_runtime", "CPU").expect("runtime");
        assert_eq!(settings.model_runtime, ModelRuntime::Cpu);
        validate_setting(&mut settings, "tts_engine", "MODEL").expect("tts engine");
        assert_eq!(settings.tts_engine, TtsEngine::Model);
        validate_setting(
            &mut settings,
            "tts_model_dir",
            &temp.path().display().to_string(),
        )
        .expect("tts model dir");
        assert_eq!(settings.tts_model_dir, temp.path().display().to_string());
        validate_setting(&mut settings, "translate_shortcut", "Ctrl+F").expect("shortcut");
        assert_eq!(settings.translate_shortcut, "ctrl+f");
        validate_setting(&mut settings, "auto_start", "TRUE").expect("auto start");
        assert!(settings.auto_start);
        validate_setting(&mut settings, "auto_start", "false").expect("auto start off");
        assert!(!settings.auto_start);
    }

    #[test]
    fn rejects_invalid_setting_keys_and_values() {
        let temp = TempDir::new("cli-invalid");
        let mut settings = Settings::default();
        assert!(validate_setting(&mut settings, "unknown", "x").is_err());
        assert!(validate_setting(&mut settings, "model_runtime", "tpu").is_err());
        assert!(validate_setting(&mut settings, "tts_engine", "cloud").is_err());
        assert!(
            validate_setting(
                &mut settings,
                "tts_model_dir",
                &temp.path().join("missing-tts").display().to_string()
            )
            .is_err()
        );
        assert!(validate_setting(&mut settings, "translate_shortcut", "ctrl+alt+q+x").is_err());
        assert!(validate_setting(&mut settings, "auto_start", "maybe").is_err());
        let missing = temp.path().join("missing.gguf");
        assert!(
            validate_setting(&mut settings, "model_file", &missing.display().to_string()).is_err()
        );
    }

    #[test]
    fn config_file_setting_returns_a_switch_request() {
        let temp = TempDir::new("cli-config-file");
        let path = temp.path().join("custom.toml");
        let mut settings = Settings::default();
        let change = validate_setting(&mut settings, "config_file", &path.display().to_string())
            .expect("config file");
        match change {
            SettingChange::ConfigFile(actual) => assert_eq!(actual, path),
            SettingChange::Settings => panic!("expected config file switch"),
        }
    }
}
