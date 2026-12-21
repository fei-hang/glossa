//! 本地模型封装：只通过 mistral.rs 加载和运行 GGUF 模型。
//!
//! 启用 mistral.rs 的 CUDA feature：GPU 后端使用第一块 NVIDIA GPU，CPU 后端使用纯 Rust
//! CPU 推理。模型配置文件夹为空时，配置、tokenizer 和聊天模板来自 GGUF 内嵌数据；目录里
//! 有外部资产时由 mistral.rs 选用，运行时不访问网络。

use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use mistralrs::{Device, GgufModelBuilder, RequestBuilder, TextMessageRole};

use crate::settings::ModelRuntime;

/// 单次翻译最多生成的 token 数，避免异常输出无限增长。
const MAX_TRANSLATION_TOKENS: usize = 1024;
/// 提示词文件缺失时使用的内置模板；与随包发布的 `translatePrompt.txt` 保持一致。
///
/// 模板只描述“翻译成什么语言”，不放任何额外指令：早期模板里的
/// `Write numbers out in words` 会让模型把“转换”这类词当成指令，输出 1..10 的编号列表。
/// 纯数字的英文读法改由 `NUMBER_HINT` 只在数字方向单独追加。
const DEFAULT_PROMPT: &str = "Translate into {target}. No explanation.\n\n{source}";
/// 仅数字方向追加的一句指令，插在原文之前；放在原文之后会被模型当成待译内容。
const NUMBER_HINT: &str = "Write this number out in English words.";
/// 拆词提示词：要求模型把英文句子还原成独立单词，一行一个，便于按行解析。
///
/// 规则拆分遇到连写、特殊标点、所有格缩写时会切错（例如 `well-known`、`don't`、
/// `U.S.A.`），改让模型按语义还原，再用离线词典逐个查。
const SPLIT_PROMPT: &str = "List every English word in the text below separately, one per line. \
Keep each word in its original form and drop punctuation. Output only the words, no numbering, \
no explanation.\n\n{source}";
/// 拆词最多生成的 token 数；句子再长也不该超过这个量级。
const MAX_SPLIT_TOKENS: usize = 512;
/// 模板里必须出现的两个占位符：目标语言和待翻译文本。
const TARGET_PLACEHOLDER: &str = "{target}";
const SOURCE_PLACEHOLDER: &str = "{source}";
/// 根据输入自动判断的翻译方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    ZhToEn,
    EnToZh,
    /// 纯数字输入：数字在英文里读法特殊，统一译为英文。
    NumberToEn,
}

impl Direction {
    pub fn label(self) -> &'static str {
        match self {
            Self::ZhToEn => "中文 → 英文",
            Self::EnToZh => "英文 → 中文",
            Self::NumberToEn => "数字 → 英文",
        }
    }

    fn target_language(self) -> &'static str {
        match self {
            Self::ZhToEn | Self::NumberToEn => "English",
            Self::EnToZh => "Chinese",
        }
    }
}

/// 一次翻译请求；在后台线程执行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslateJob {
    pub source: String,
    pub direction: Direction,
    pub model_setting: String,
    pub model_config_dir: String,
    pub runtime: ModelRuntime,
    /// 提示词模板文件；读不到时用内置模板。
    pub prompt_file: String,
}

/// 成功的译文与实际使用的运行设备。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Translation {
    pub direction: Direction,
    pub text: String,
    pub device_note: String,
}

/// 翻译失败：按实际尝试的后端顺序列出原因。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslateFailure {
    pub direction: Direction,
    pub attempts: Vec<String>,
}

impl TranslateFailure {
    pub fn message(&self) -> String {
        self.attempts.join("\n")
    }
}

/// 尝试使用的推理后端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Gpu,
    Cpu,
}

impl Backend {
    fn label(self) -> &'static str {
        match self {
            Self::Gpu => "GPU",
            Self::Cpu => "CPU",
        }
    }

    fn attempt(
        self,
        path: &Path,
        job: &TranslateJob,
        cache: &Arc<Mutex<ModelCache>>,
    ) -> Result<String, String> {
        translate_on(path, job, cache, self)
    }

    fn device_note(self, requested: ModelRuntime) -> String {
        match (self, requested) {
            (Self::Gpu, ModelRuntime::Auto) => "运行设备：GPU（自动）".to_owned(),
            (Self::Gpu, _) => "运行设备：GPU".to_owned(),
            (Self::Cpu, ModelRuntime::Auto) => {
                "运行设备：CPU（自动：GPU 不可用，已回退 CPU）".to_owned()
            }
            (Self::Cpu, _) => "运行设备：CPU".to_owned(),
        }
    }
}

/// 后台任务共享的已加载模型；加载和推理都在后台线程，界面线程不碰锁。
#[derive(Default)]
pub struct ModelCache {
    loaded: Option<LoadedModel>,
}

struct LoadedModel {
    // 先声明模型再声明 runtime，替换缓存时先卸载模型、再关闭运行时。
    model: mistralrs::Model,
    runtime: tokio::runtime::Runtime,
    path: PathBuf,
    model_config_dir: PathBuf,
    backend: Backend,
}

/// 根据输入自动判断翻译方向：含汉字译为英文，含拉丁字母译为中文，
/// 只有数字和标点时也译为英文（数字的英文读法本身就是要的结果）。
pub fn detect_direction(text: &str) -> Option<Direction> {
    let mut has_han = false;
    let mut has_latin = false;
    let mut has_digit = false;
    for ch in text.chars() {
        if is_han(ch) {
            has_han = true;
        } else if ch.is_ascii_alphabetic() {
            has_latin = true;
        } else if ch.is_ascii_digit() {
            has_digit = true;
        }
    }
    if has_han {
        Some(Direction::ZhToEn)
    } else if has_latin {
        Some(Direction::EnToZh)
    } else if has_digit {
        Some(Direction::NumberToEn)
    } else {
        None
    }
}

fn is_han(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2A6DF
    )
}

/// “自动”先尝试 GPU，失败后再尝试 CPU；固定选项只尝试对应后端。
fn backend_order(runtime: ModelRuntime) -> &'static [Backend] {
    match runtime {
        ModelRuntime::Auto => &[Backend::Gpu, Backend::Cpu],
        ModelRuntime::Cpu => &[Backend::Cpu],
        ModelRuntime::Gpu => &[Backend::Gpu],
    }
}

/// 设置里的模型位置可以是 GGUF 文件或存放单个 GGUF 的目录。
pub fn resolve_model_path(setting: &str) -> Result<PathBuf, String> {
    let trimmed = setting.trim();
    if trimmed.is_empty() {
        return Err("还没有设置模型文件；请在设置页选择模型文件或目录".to_owned());
    }
    let path = Path::new(trimmed);
    if !path.exists() {
        return Err(format!("模型路径不存在：{}", path.display()));
    }
    if path.is_file() {
        if is_gguf(path) {
            return Ok(path.to_path_buf());
        }
        return Err(format!("模型文件必须是 .gguf 文件：{}", path.display()));
    }
    if !path.is_dir() {
        return Err(format!("模型路径既不是文件也不是目录：{}", path.display()));
    }
    let entries = fs::read_dir(path)
        .map_err(|error| format!("读取模型目录 {} 失败：{error}", path.display()))?;
    let mut models = Vec::new();
    for entry in entries.flatten() {
        let file_path = entry.path();
        if !file_path.is_file() || !is_gguf(&file_path) {
            continue;
        }
        let skip = file_path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("mmproj") || name.starts_with("._"));
        if !skip {
            models.push(file_path);
        }
    }
    models.sort();
    match models.as_slice() {
        [model] => Ok(model.clone()),
        [] => Err(format!("目录里没有 GGUF 模型文件：{}", path.display())),
        _ => Err(format!(
            "目录里有多个 GGUF 模型文件（{} 个），请在设置里直接选择要使用的文件",
            models.len()
        )),
    }
}

fn is_gguf(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("gguf"))
}

/// 执行一次翻译。失败时返回每个已尝试后端的原因，由界面如实展示。
pub fn translate(
    job: TranslateJob,
    cache: &Arc<Mutex<ModelCache>>,
) -> Result<Translation, TranslateFailure> {
    let path = match resolve_model_path(&job.model_setting) {
        Ok(path) => path,
        Err(message) => {
            return Err(TranslateFailure {
                direction: job.direction,
                attempts: vec![message],
            });
        }
    };
    let mut attempts = Vec::new();
    for &backend in backend_order(job.runtime) {
        // 推理库内部 panic 时转成一条失败原因，继续尝试下一个后端，而不是让整个任务消失。
        let outcome = catch_unwind(AssertUnwindSafe(|| backend.attempt(&path, &job, cache)))
            .unwrap_or_else(|_| Err(format!("{} 推理时发生异常", backend.label())));
        match outcome {
            Ok(text) => {
                return Ok(Translation {
                    direction: job.direction,
                    text,
                    device_note: backend.device_note(job.runtime),
                });
            }
            Err(message) => attempts.push(format!("{}：{message}", backend.label())),
        }
    }
    Err(TranslateFailure {
        direction: job.direction,
        attempts,
    })
}

fn translate_on(
    path: &Path,
    job: &TranslateJob,
    cache: &Arc<Mutex<ModelCache>>,
    backend: Backend,
) -> Result<String, String> {
    // 上一次推理若 panic 会把锁标记为中毒；缓存本身仍可用，直接取回继续用。
    let mut guard = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let loaded = ensure_loaded(&mut guard, path, &job.model_config_dir, backend)?;
    generate(loaded, job)
}

/// 首帧后在后台预加载模型；`auto` 先试 GPU，失败后再试 CPU。
pub fn preload(
    model_setting: &str,
    model_config_dir: &str,
    runtime: ModelRuntime,
    cache: &Arc<Mutex<ModelCache>>,
) -> Option<Backend> {
    let Ok(path) = resolve_model_path(model_setting) else {
        return None;
    };
    for &backend in backend_order(runtime) {
        let mut guard = cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if ensure_loaded(&mut guard, &path, model_config_dir, backend).is_ok() {
            return Some(backend);
        }
    }
    None
}

/// 预加载完成后实际使用的后端，用于界面展示“运行设备”。
pub fn device_note(backend: Backend, requested: ModelRuntime) -> String {
    backend.device_note(requested)
}

/// 取缓存里的模型；模型路径、配置文件夹或后端变化时先释放旧模型，再加载新模型。
fn ensure_loaded<'a>(
    guard: &'a mut ModelCache,
    path: &Path,
    model_config_setting: &str,
    backend: Backend,
) -> Result<&'a LoadedModel, String> {
    let model_config_dir = prepare_model_config_dir(model_config_setting)?;
    let needs_load = guard.loaded.as_ref().is_none_or(|loaded| {
        loaded.path != path
            || loaded.model_config_dir != model_config_dir
            || loaded.backend != backend
    });
    if needs_load {
        guard.loaded = None;
        guard.loaded = Some(load_model(path, &model_config_dir, backend)?);
    }
    guard
        .loaded
        .as_ref()
        .ok_or_else(|| "模型尚未加载".to_owned())
}

fn load_model(
    path: &Path,
    model_config_dir: &Path,
    backend: Backend,
) -> Result<LoadedModel, String> {
    let directory = path
        .parent()
        .ok_or_else(|| format!("模型文件没有所在目录：{}", path.display()))?;
    let file = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("模型文件名无效：{}", path.display()))?
        .to_owned();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("glossa-model")
        .build()
        .map_err(|error| format!("无法启动模型运行时：{error}"))?;
    let device = select_device(backend)?;
    let builder = GgufModelBuilder::new(directory.to_string_lossy().into_owned(), vec![file])
        .with_device(device)
        .with_max_num_seqs(1)
        .with_tok_model_id(model_config_dir.to_string_lossy().into_owned());
    let model = runtime
        .block_on(async { builder.build().await })
        .map_err(|error| format!("模型加载失败：{error:#}"))?;
    Ok(LoadedModel {
        model,
        runtime,
        path: path.to_path_buf(),
        model_config_dir: model_config_dir.to_path_buf(),
        backend,
    })
}

/// 转换后端为 mistral.rs 设备；显式 GPU 失败时返回原因，由调用方决定是否回退。
fn select_device(backend: Backend) -> Result<Device, String> {
    match backend {
        Backend::Cpu => Ok(Device::Cpu),
        Backend::Gpu => {
            Device::new_cuda(0).map_err(|error| format!("无法初始化 CUDA 设备：{error:#}"))
        }
    }
}

/// 准备 mistral.rs 的模型配置文件夹；不存在时创建。目录为空时 mistral.rs 会使用
/// GGUF 内嵌的配置、tokenizer 和聊天模板；目录里有外部资产时优先使用这些资产。
pub(crate) fn prepare_model_config_dir(setting: &str) -> Result<PathBuf, String> {
    let trimmed = setting.trim();
    if trimmed.is_empty() {
        return Err("还没有设置模型配置文件夹；请在设置页选择文件夹".to_owned());
    }
    let dir = PathBuf::from(trimmed);
    if dir.exists() && !dir.is_dir() {
        return Err(format!("模型配置文件夹路径不是目录：{}", dir.display()));
    }
    fs::create_dir_all(&dir)
        .map_err(|error| format!("无法创建模型配置文件夹 {}：{error}", dir.display()))?;
    Ok(dir)
}

fn generate(loaded: &LoadedModel, job: &TranslateJob) -> Result<String, String> {
    let prompt = translate_prompt(&job.prompt_file, job.direction, &job.source)?;
    let request = RequestBuilder::new()
        .add_message(TextMessageRole::User, prompt)
        .set_deterministic_sampler()
        .set_sampler_max_len(MAX_TRANSLATION_TOKENS);
    let response = loaded
        .runtime
        .block_on(loaded.model.send_chat_request(request))
        .map_err(|error| format!("推理失败：{error:#}"))?;
    let text = response
        .choices
        .into_iter()
        .next()
        .and_then(|choice| choice.message.content)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default();
    if text.is_empty() {
        return Err("模型没有返回译文".to_owned());
    }
    Ok(text)
}

/// 用模型把一段英文拆成独立单词；失败时返回原因，由调用方回退到规则拆分。
///
/// 拆词和翻译共用同一个已加载模型：只有模型已经就绪时才会真正调用，
/// 因此这里不会为了拆词额外触发一次模型加载。
pub fn split_words(
    model_setting: &str,
    model_config_dir: &str,
    runtime: ModelRuntime,
    text: &str,
    cache: &Arc<Mutex<ModelCache>>,
) -> Result<Vec<String>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let path = resolve_model_path(model_setting)?;
    let mut last_error = String::from("模型尚未加载");
    for &backend in backend_order(runtime) {
        // 只在已经加载好的后端上拆词，避免为拆词额外加载一次模型。
        let already_ready = {
            let guard = cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard
                .loaded
                .as_ref()
                .is_some_and(|loaded| loaded.backend == backend && loaded.path == path)
        };
        if !already_ready {
            continue;
        }
        let prompt = SPLIT_PROMPT.replace(SOURCE_PLACEHOLDER, trimmed);
        let attempt = catch_unwind(AssertUnwindSafe(|| {
            split_on(&path, model_config_dir, backend, &prompt, cache)
        }));
        match attempt {
            Ok(Ok(words)) => return Ok(words),
            Ok(Err(message)) => last_error = message,
            Err(_) => last_error = format!("{} 拆词时发生异常", backend.label()),
        }
    }
    Err(last_error)
}

fn split_on(
    path: &Path,
    model_config_dir: &str,
    backend: Backend,
    prompt: &str,
    cache: &Arc<Mutex<ModelCache>>,
) -> Result<Vec<String>, String> {
    let mut guard = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let loaded = ensure_loaded(&mut guard, path, model_config_dir, backend)?;
    let request = RequestBuilder::new()
        .add_message(TextMessageRole::User, prompt)
        .set_deterministic_sampler()
        .set_sampler_max_len(MAX_SPLIT_TOKENS);
    let response = loaded
        .runtime
        .block_on(loaded.model.send_chat_request(request))
        .map_err(|error| format!("拆词推理失败：{error:#}"))?;
    let text = response
        .choices
        .into_iter()
        .next()
        .and_then(|choice| choice.message.content)
        .unwrap_or_default();
    Ok(clean_split_output(&text))
}

/// 把模型输出整理成单词列表：一行一个，去掉编号和标点，转小写去重，保持顺序。
pub fn clean_split_output(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for raw in text.lines() {
        // 模型可能给出「1. word」这种带编号的行，先剥掉行首编号。
        let line = raw.trim();
        let without_index = match line.split_once('.') {
            Some((head, rest))
                if !head.is_empty() && head.chars().all(|ch| ch.is_ascii_digit()) =>
            {
                rest
            }
            _ => line,
        };
        for token in without_index.split_whitespace() {
            let cleaned: String = token
                .chars()
                .filter(|ch| ch.is_ascii_alphabetic() || *ch == '-' || *ch == '\'')
                .collect();
            let word = cleaned.trim_matches(['-', '\'']).to_lowercase();
            if word.is_empty() {
                continue;
            }
            if !words.contains(&word) {
                words.push(word);
            }
        }
    }
    words
}

/// 读出提示词模板并填入目标语言与原文。
///
/// 模板文件不存在时退回内置模板；文件存在但内容不合法时报错，避免用户改坏了提示词却
/// 毫无察觉地继续用内置模板。占位符出现几次就替换几次，方便模板里多处引用原文。
fn translate_prompt(
    prompt_file: &str,
    direction: Direction,
    source: &str,
) -> Result<String, String> {
    let template = load_prompt_template(prompt_file)?;
    // 数字方向只在原文之前补一句读法指令；模板本身保持干净，否则模型会把
    // "Write numbers out in words" 当成任务，遇到"转换"这类词就输出 1..10 的列表。
    let source = match direction {
        Direction::NumberToEn => format!("{NUMBER_HINT}\n\n{source}"),
        Direction::ZhToEn | Direction::EnToZh => source.to_owned(),
    };
    // 先换目标语言、再插入原文：原文里若含占位符字样，也不会被二次替换。
    Ok(template
        .replace(TARGET_PLACEHOLDER, direction.target_language())
        .replace(SOURCE_PLACEHOLDER, &source))
}

/// 读取提示词模板；文件不存在时用内置模板，存在但缺少占位符时报错。
fn load_prompt_template(prompt_file: &str) -> Result<String, String> {
    let path = Path::new(prompt_file.trim());
    if prompt_file.trim().is_empty() {
        return Ok(DEFAULT_PROMPT.to_owned());
    }
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(DEFAULT_PROMPT.to_owned());
        }
        Err(error) => {
            return Err(format!("无法读取提示词文件 {}：{error}", path.display()));
        }
    };
    let template = text.trim_end().to_owned();
    if template.trim().is_empty() {
        return Err(format!(
            "提示词文件 {} 是空的；请写入含 {TARGET_PLACEHOLDER} 和 {SOURCE_PLACEHOLDER} 的模板",
            path.display()
        ));
    }
    if !template.contains(TARGET_PLACEHOLDER) || !template.contains(SOURCE_PLACEHOLDER) {
        return Err(format!(
            "提示词文件 {} 缺少占位符；模板必须同时包含 {TARGET_PLACEHOLDER} 和 {SOURCE_PLACEHOLDER}",
            path.display()
        ));
    }
    Ok(template)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::test_support::TempDir;

    fn job(model_setting: String, runtime: ModelRuntime) -> TranslateJob {
        TranslateJob {
            source: "free".to_owned(),
            direction: Direction::EnToZh,
            model_setting,
            model_config_dir: crate::settings::default_model_config_dir(),
            runtime,
            prompt_file: crate::settings::prompt_file_path(),
        }
    }

    #[test]
    fn detects_chinese_and_english_words_and_sentences() {
        assert_eq!(detect_direction("free"), Some(Direction::EnToZh));
        assert_eq!(
            detect_direction("Hello, how are you?"),
            Some(Direction::EnToZh)
        );
        assert_eq!(detect_direction("免费"), Some(Direction::ZhToEn));
        assert_eq!(detect_direction("今天天气很好。"), Some(Direction::ZhToEn));
        // 只有数字和标点时也译成英文：数字的英文读法就是要的结果。
        assert_eq!(detect_direction("12345 !!"), Some(Direction::NumberToEn));
        assert_eq!(detect_direction("3.14"), Some(Direction::NumberToEn));
        assert_eq!(detect_direction("!!"), None);
        assert_eq!(Direction::EnToZh.label(), "英文 → 中文");
        assert_eq!(Direction::ZhToEn.label(), "中文 → 英文");
        assert_eq!(Direction::NumberToEn.label(), "数字 → 英文");
    }

    #[test]
    fn split_output_cleans_numbers_punctuation_and_case() {
        // 模型可能带编号、大小写混杂、重复词，甚至夹着标点。
        let words =
            clean_split_output("1. The\n2. weather\n3. is, very nice!\n4. weather\n5. don't");
        assert_eq!(words, vec!["the", "weather", "is", "very", "nice", "don't"]);
    }

    #[test]
    fn split_output_keeps_single_quotes_and_hyphens_inside_words() {
        // 连字符和撇号属于词内字符；首尾的这类符号要去掉。
        assert_eq!(
            clean_split_output("- well-known -\n- mother-in-law's"),
            vec!["well-known", "mother-in-law's"]
        );
    }

    #[test]
    fn split_output_ignores_symbols_and_blank_lines() {
        assert!(clean_split_output("").is_empty());
        assert!(clean_split_output("--\n__\n\n!!!").is_empty());
        // 中文字符不是英文单词，拆词结果里不能出现。
        assert!(clean_split_output("今天天气很好").is_empty());
    }

    #[test]
    fn split_prompt_embeds_the_source_text() {
        let prompt = SPLIT_PROMPT.replace(SOURCE_PLACEHOLDER, "it's well-known");
        assert!(prompt.contains("it's well-known"));
        assert!(!prompt.contains(SOURCE_PLACEHOLDER));
        // 拆词提示词不该混入翻译方向的措辞。
        assert!(!prompt.contains(TARGET_PLACEHOLDER));
    }

    #[test]
    fn prompt_only_names_the_target_language() {
        assert_eq!(
            translate_prompt("", Direction::EnToZh, "free").expect("prompt"),
            "Translate into Chinese. No explanation.\n\nfree"
        );
        assert_eq!(
            translate_prompt("", Direction::ZhToEn, "你好世界").expect("prompt"),
            "Translate into English. No explanation.\n\n你好世界"
        );
    }

    #[test]
    fn number_direction_puts_the_reading_hint_before_the_source() {
        // 数字方向同样译成英文，并在原文之前补一句读法指令。
        assert_eq!(
            translate_prompt("", Direction::NumberToEn, "2024").expect("prompt"),
            "Translate into English. No explanation.\n\nWrite this number out in English words.\n\n2024"
        );
    }

    #[test]
    fn non_number_directions_never_carry_the_reading_hint() {
        // 模板里出现“numbers”这类词会让模型把中文词当成指令，输出 1..10 的编号列表。
        for direction in [Direction::ZhToEn, Direction::EnToZh] {
            let prompt = translate_prompt("", direction, "转换").expect("prompt");
            assert!(!prompt.contains("in English words"), "{prompt}");
        }
    }

    #[test]
    fn prompt_template_is_read_from_the_configured_file() {
        let dir = TempDir::new("prompt-file");
        let path = dir.path().join("translatePrompt.txt");
        fs::write(&path, "<{target}>\n{source}\n").expect("write prompt");
        let prompt = translate_prompt(&path.display().to_string(), Direction::EnToZh, "free")
            .expect("prompt");
        // 文件末尾的换行被去掉，占位符按顺序替换。
        assert_eq!(prompt, "<Chinese>\nfree");
    }

    #[test]
    fn every_placeholder_occurrence_is_replaced() {
        let dir = TempDir::new("prompt-repeat");
        let path = dir.path().join("translatePrompt.txt");
        fs::write(&path, "{target}|{source}|{target}|{source}|{target}").expect("write prompt");
        let prompt = translate_prompt(&path.display().to_string(), Direction::EnToZh, "free")
            .expect("prompt");
        assert_eq!(prompt, "Chinese|free|Chinese|free|Chinese");
    }

    #[test]
    fn source_text_containing_placeholder_names_is_not_replaced_again() {
        let dir = TempDir::new("prompt-echo");
        let path = dir.path().join("translatePrompt.txt");
        fs::write(&path, "{target}\n{source}").expect("write prompt");
        // 原文里出现占位符字样时，只作为普通文本保留。
        let prompt = translate_prompt(&path.display().to_string(), Direction::EnToZh, "{target}")
            .expect("prompt");
        assert_eq!(prompt, "Chinese\n{target}");
    }

    #[test]
    fn missing_prompt_file_falls_back_to_the_builtin_template() {
        let dir = TempDir::new("prompt-missing");
        let path = dir.path().join("nope.txt");
        let prompt = translate_prompt(&path.display().to_string(), Direction::EnToZh, "free")
            .expect("prompt");
        assert_eq!(
            prompt,
            DEFAULT_PROMPT
                .replace("{target}", "Chinese")
                .replace("{source}", "free")
        );
    }

    #[test]
    fn prompt_file_without_placeholders_is_reported() {
        let dir = TempDir::new("prompt-bad");
        let path = dir.path().join("translatePrompt.txt");
        fs::write(&path, "just translate this").expect("write prompt");
        let error = translate_prompt(&path.display().to_string(), Direction::EnToZh, "free")
            .expect_err("missing placeholders");
        assert!(error.contains("{source}"), "{error}");
    }

    #[test]
    fn auto_tries_gpu_before_cpu_and_fixed_modes_try_only_one() {
        assert_eq!(
            backend_order(ModelRuntime::Auto),
            &[Backend::Gpu, Backend::Cpu]
        );
        assert_eq!(backend_order(ModelRuntime::Cpu), &[Backend::Cpu]);
        assert_eq!(backend_order(ModelRuntime::Gpu), &[Backend::Gpu]);
    }

    #[test]
    fn directory_setting_locates_the_only_gguf() {
        let dir = TempDir::new("model-dir");
        let model = dir.path().join("model.gguf");
        fs::write(&model, b"GGUF").expect("write model");
        let setting = dir.path().display().to_string();
        assert_eq!(resolve_model_path(&setting).expect("locate"), model);
    }

    #[test]
    fn directory_with_multiple_gguf_is_an_error() {
        let dir = TempDir::new("two-models");
        fs::write(dir.path().join("a.gguf"), b"GGUF").expect("write a");
        fs::write(dir.path().join("b.gguf"), b"GGUF").expect("write b");
        let setting = dir.path().display().to_string();
        let error = resolve_model_path(&setting).expect_err("two models");
        assert!(error.contains("多个"), "{error}");
    }

    #[test]
    fn non_gguf_file_is_rejected() {
        let dir = TempDir::new("not-gguf");
        let file = dir.path().join("model.bin");
        fs::write(&file, b"GGUF").expect("write model");
        let error = resolve_model_path(&file.display().to_string()).expect_err("not gguf");
        assert!(error.contains(".gguf"), "{error}");
    }

    #[test]
    fn missing_model_path_is_reported_without_panicking() {
        let error = translate(
            job("Z:\\glossa-does-not-exist".to_owned(), ModelRuntime::Auto),
            &Arc::new(Mutex::new(ModelCache::default())),
        )
        .expect_err("missing path");
        assert_eq!(error.direction, Direction::EnToZh);
        assert!(
            error.message().contains("模型路径不存在"),
            "{}",
            error.message()
        );
    }

    #[test]
    fn cpu_backend_selects_the_cpu_device() {
        let device = select_device(Backend::Cpu).expect("cpu device");
        assert!(device.is_cpu());
    }

    #[test]
    fn model_config_dir_is_created_and_usable() {
        let base = TempDir::new("model-config-dir");
        let target = base.path().join("nested").join("modelConfig");
        let dir = prepare_model_config_dir(&target.display().to_string()).expect("config dir");
        assert!(dir.is_dir());
        assert_eq!(dir, target);
    }

    #[test]
    fn empty_model_config_dir_is_reported() {
        let error = prepare_model_config_dir("  ").expect_err("empty config dir");
        assert!(error.contains("模型配置文件夹"), "{error}");
    }
}
