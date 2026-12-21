//! 应用状态与事件处理。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rune::{
    AppHandle, FileDialogError, FileDialogOptions, Key, KeyEvent, Shortcut, TextEdit, Tx,
    WindowHandle,
};

use crate::autostart;
use crate::dictionary::{self};
use crate::model::{self, Direction, TranslateJob};
use crate::settings::{self, ModelRuntime, Settings, TtsEngine};
use crate::shortcut::{self, HotkeyState, ShortcutInput};

/// 设置窗口的全部状态；`view` 只读它，副作用都在这里的方法和事件处理函数里。
pub struct State {
    pub settings: Settings,
    /// 当前生效的配置文件路径。
    pub config_file: PathBuf,
    /// 运行中的窗口句柄；无窗口的测试里是 `None`。
    pub app_handle: Option<AppHandle<State>>,
    /// 当前用户的启动文件夹；找不到时为 `None`，测试里可以指向临时目录。
    pub startup_dir: Option<PathBuf>,
    pub shortcut_input: ShortcutInput,
    pub hotkey: HotkeyState,
    pub status: Status,
    /// 翻译窗口顶部输入框的内容。
    pub translate_input: TextEdit,
    /// 翻译窗口顶部方向选择：自动判断，或用户手动指定。
    pub translate_direction: DirectionChoice,
    /// 翻译窗口下方结果区当前显示的状态。
    pub translate_status: TranslateStatus,
    /// 输入框与结果区之间的词典面板状态。
    pub dict_status: DictStatus,
    /// 最近一次语音播放失败的原因；为空表示没有错误。
    pub speech_error: Option<String>,
    /// 每次提交或改动输入都会换一个新代号，用来丢弃过期任务的结果。
    ///
    /// 用随机值而不是递增计数器：计数器涨到 `u64::MAX` 会回绕到 0，一旦旧任务留着
    /// 回绕前的代号，就可能在回绕后恰好与当前代号相同，把过期结果放进来。
    pub translate_generation: u64,
    /// 启动时探测到的运行设备说明；为空表示还在探测。
    pub device_note: String,
    /// 后台模型缓存；加载和推理都在后台线程，界面线程不直接加锁。
    pub model_cache: Arc<Mutex<model::ModelCache>>,
    /// 翻译副窗口的句柄；窗口尚未打开时为 `None`。
    pub translation_window: Option<WindowHandle>,
    /// 翻译副窗口是否已请求打开（防止快捷键重复创建同名窗口）。
    pub translation_open: bool,
}

/// 页面底部最近一次操作的结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    None,
    Info(String),
    Error(String),
}

impl Status {
    pub fn info(text: impl Into<String>) -> Self {
        Self::Info(text.into())
    }

    pub fn error(text: impl Into<String>) -> Self {
        Self::Error(text.into())
    }
}

/// 翻译窗口结果区状态。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TranslateStatus {
    #[default]
    Idle,
    Loading {
        direction: Direction,
    },
    Ready {
        direction: Direction,
        text: String,
        device: String,
    },
    Error {
        direction: Option<Direction>,
        message: String,
    },
}

/// 翻译方向选择：自动按输入判断，或固定某个方向。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DirectionChoice {
    #[default]
    Auto,
    Fixed(Direction),
}

/// 输入框与结果区之间词典面板的状态。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DictStatus {
    /// 没有可查的单词，面板不占位置。
    #[default]
    Hidden,
    /// 正在查词。
    Loading { word: String },
    /// 查到了：一个句子可能有多个单词，按出现顺序排列。
    Found(Box<DictEntries>),
    /// 词库读不出来，附上具体原因。
    Failed { message: String },
}

/// 一个句子拆出的全部单词；查到的词条按原文顺序排列。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DictEntries {
    /// 查到的词条，按在原文里出现的先后排列。
    pub entries: Vec<dictionary::Entry>,
    /// 词库里没有的单词，界面只列出名字，不再逐条说明原因。
    pub missing: Vec<String>,
    /// 词库读不出来时的原因；非空时上面两项都没有意义。
    pub failure: Option<String>,
}

/// 后台任务的结局：要么是模型译文，要么是词典词条。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 模型译文，外加把译文拆词后查到的词条。
    Translation {
        result: Result<model::Translation, model::TranslateFailure>,
        entries: Box<DictEntries>,
    },
    /// 一次查词任务：一个单词查一个词条，一个句子查多个。
    Dictionary(Box<DictEntries>),
}

/// 后台任务写回的一条结局，带上发起时的代号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completed {
    /// 发起任务时的 `translate_generation`；对不上说明输入已经变了，结果要丢弃。
    pub generation: u64,
    pub outcome: Outcome,
}

impl DirectionChoice {
    /// 下拉框里的全部选项，顺序固定。
    pub const ALL: [(DirectionChoice, &'static str); 3] = [
        (DirectionChoice::Auto, "自动"),
        (DirectionChoice::Fixed(Direction::ZhToEn), "中文 → 英文"),
        (DirectionChoice::Fixed(Direction::EnToZh), "英文 → 中文"),
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Fixed(Direction::ZhToEn) => "zh-en",
            Self::Fixed(Direction::EnToZh) => "en-zh",
            // 数字方向只由“自动”识别，下拉框里不单独提供。
            Self::Fixed(Direction::NumberToEn) => "number-en",
        }
    }

    /// 下拉框上显示的文字：自动判断出方向后换成该方向，避免和结果区重复。
    pub fn label_for(self, resolved: Option<Direction>) -> &'static str {
        match self {
            Self::Auto => resolved.map_or("自动", Direction::label),
            Self::Fixed(direction) => direction.label(),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(choice, _)| choice.key() == key)
            .map(|(choice, _)| *choice)
    }

    /// 按选择得到实际方向；自动时看输入内容。
    pub fn resolve(self, source: &str) -> Option<Direction> {
        match self {
            Self::Auto => model::detect_direction(source),
            Self::Fixed(direction) => Some(direction),
        }
    }
}

impl State {
    /// 首帧前读取配置：只读几个很小的文件，不碰模型。
    pub fn load(app_handle: Option<AppHandle<State>>) -> Self {
        let mut status = Status::None;
        let (config_file, mut settings) = match settings::default_config_path() {
            Ok(default_config) => {
                let config_file = settings::load_config_location(&default_config);
                match settings::load(&config_file) {
                    Ok(loaded) => (config_file, loaded),
                    Err(error) => {
                        status = Status::error(format!("{error}，已使用默认设置"));
                        (config_file, Settings::default())
                    }
                }
            }
            Err(error) => {
                status = Status::error(format!("{error}，已使用默认设置"));
                (
                    PathBuf::from(settings::CONFIG_FILE_NAME),
                    Settings::default(),
                )
            }
        };
        let shortcut_valid = shortcut::parse(&settings.translate_shortcut)
            .and_then(|chord| shortcut::validate(&chord));
        if let Err(error) = shortcut_valid {
            status = Status::error(format!(
                "配置文件中的快捷键“{}”不可用（{error}），已改用默认快捷键 {}",
                settings.translate_shortcut,
                shortcut::display(settings::DEFAULT_TRANSLATE_SHORTCUT),
            ));
            settings.translate_shortcut = settings::DEFAULT_TRANSLATE_SHORTCUT.to_owned();
        }
        Self {
            settings,
            config_file,
            app_handle,
            startup_dir: autostart::startup_dir(),
            shortcut_input: ShortcutInput::Idle,
            hotkey: HotkeyState::Inactive,
            status,
            translate_input: TextEdit::new(""),
            translate_direction: DirectionChoice::Auto,
            translate_status: TranslateStatus::Idle,
            dict_status: DictStatus::Hidden,
            speech_error: None,
            translate_generation: 0,
            device_note: String::new(),
            model_cache: Arc::new(Mutex::new(model::ModelCache::default())),
            translation_window: None,
            translation_open: false,
        }
    }

    /// 把当前设置写回配置文件。
    pub fn persist(&self) -> Result<(), String> {
        settings::save(&self.config_file, &self.settings).map_err(|error| error.to_string())
    }

    fn save_with_status(&mut self, success: &str) {
        match self.persist() {
            Ok(()) => self.status = Status::info(success),
            Err(error) => self.status = Status::error(format!("保存配置失败：{error}")),
        }
    }

    /// 选择模型文件或目录后调用。
    pub fn set_model_file(&mut self, path: &Path) {
        let text = path.display().to_string();
        if text == self.settings.model_file {
            return;
        }
        self.settings.model_file = text;
        self.save_with_status("模型文件位置已保存");
    }

    /// 设置页选择模型配置文件夹后调用；下次翻译时按新目录加载模型。
    pub fn set_model_config_dir(&mut self, path: &Path) {
        let text = path.display().to_string();
        if text == self.settings.model_config_dir {
            return;
        }
        self.settings.model_config_dir = text;
        self.save_with_status("模型配置文件夹已保存，下次翻译时生效");
    }

    /// 设置页“运行模型”下拉框选择后调用。
    pub fn set_model_runtime(&mut self, runtime: ModelRuntime) {
        if runtime == self.settings.model_runtime {
            return;
        }
        self.settings.model_runtime = runtime;
        let success = format!("运行模型方式已保存：{}", runtime.label());
        self.save_with_status(&success);
    }

    /// 设置页“朗读方案”选择后调用。
    pub fn set_tts_engine(&mut self, engine: TtsEngine) {
        if engine == self.settings.tts_engine {
            return;
        }
        self.settings.tts_engine = engine;
        let success = format!("朗读方案已保存：{}", engine.label());
        self.save_with_status(&success);
    }

    /// 设置页选择 TTS 模型文件夹后调用；下次朗读时按新目录加载模型。
    pub fn set_tts_model_dir(&mut self, path: &Path) {
        let text = path.display().to_string();
        if text == self.settings.tts_model_dir {
            return;
        }
        self.settings.tts_model_dir = text;
        self.save_with_status("TTS 模型位置已保存，下次朗读时生效");
    }

    /// 设置页“开机自启”开关切换后调用：先写/删启动脚本，再保存配置。
    pub fn set_auto_start(&mut self, enabled: bool) {
        let actual = self
            .startup_dir
            .as_deref()
            .map_or(enabled, autostart::is_enabled_in);
        if enabled == self.settings.auto_start && actual == enabled {
            return;
        }
        if let Err(error) = self.apply_auto_start(enabled) {
            self.status = Status::error(error);
            return;
        }
        let previous = self.settings.auto_start;
        self.settings.auto_start = enabled;
        if let Err(error) = self.persist() {
            self.settings.auto_start = previous;
            let _ = self.apply_auto_start(previous);
            self.status = Status::error(format!("保存配置失败：{error}"));
            return;
        }
        self.status = Status::info(if enabled {
            "已开启开机自启"
        } else {
            "已关闭开机自启"
        });
    }

    fn apply_auto_start(&self, enabled: bool) -> Result<(), String> {
        if enabled {
            let Some(dir) = self.startup_dir.as_deref() else {
                return Err("找不到当前用户的启动文件夹，无法开启开机自启".to_owned());
            };
            let exe = std::env::current_exe()
                .map_err(|error| format!("找不到 glossa.exe 的路径，无法开启开机自启：{error}"))?;
            autostart::enable_in(dir, &exe).map_err(|error| format!("无法开启开机自启：{error}"))
        } else if let Some(dir) = self.startup_dir.as_deref() {
            autostart::disable_in(dir).map_err(|error| format!("无法关闭开机自启：{error}"))
        } else {
            Ok(())
        }
    }

    /// 首帧后在后台预加载模型，让第一次翻译不必再等模型加载。
    pub fn preload_model(&mut self) {
        let model_setting = self.settings.model_file.clone();
        let model_config_dir = self.settings.model_config_dir.clone();
        let runtime = self.settings.model_runtime;
        let cache = self.model_cache.clone();
        let handle = self.app_handle.clone();
        if let Err(error) = rune::task::spawn("glossa model preload", move || {
            let detected = model::preload(&model_setting, &model_config_dir, runtime, &cache);
            let note = match detected {
                Some(backend) => model::device_note(backend, runtime),
                None => "运行设备：未就绪（模型未加载）".to_owned(),
            };
            if let Some(handle) = handle {
                handle.update(move |state, _tx| state.device_note = note);
            }
        }) {
            self.status = Status::error(format!("无法启动模型预加载：{error}"));
        }
    }

    /// 更改配置文件位置：先把当前设置写到新位置，再记住新位置。
    pub fn change_config_file(&mut self, path: PathBuf) {
        if path == self.config_file {
            return;
        }
        if path.is_dir() {
            self.status = Status::error("配置文件不能是目录，请选择一个 TOML 文件");
            return;
        }
        let default_config = match settings::default_config_path() {
            Ok(path) => path,
            Err(error) => {
                self.status = Status::error(error.to_string());
                return;
            }
        };
        if let Err(error) = settings::switch_config_file(&default_config, &path, &self.settings) {
            self.status = Status::error(format!("无法更改配置文件位置：{error}"));
            return;
        }
        self.config_file = path;
        self.status = Status::info("配置文件位置已更新，之后的设置会保存到新位置");
    }

    pub fn start_shortcut_recording(&mut self) {
        self.shortcut_input = ShortcutInput::Recording;
        self.status = Status::info("请按下新的快捷键（Esc 取消）");
    }

    pub fn cancel_shortcut_recording(&mut self) {
        self.shortcut_input = ShortcutInput::Idle;
        self.status = Status::None;
    }

    /// 应用新快捷键：先向系统注册，成功后才保存；失败时恢复原快捷键。
    pub fn apply_shortcut(&mut self, chord: Shortcut) {
        let text = chord.to_string();
        self.shortcut_input = ShortcutInput::Idle;
        if text == self.settings.translate_shortcut
            && !matches!(self.hotkey, HotkeyState::Failed(_))
        {
            self.status = Status::None;
            return;
        }
        let Some(handle) = self.app_handle.clone() else {
            self.settings.translate_shortcut = text;
            self.save_with_status("快捷键已保存（未运行窗口，未注册全局快捷键）");
            return;
        };
        if let HotkeyState::Registered { id, .. } = &self.hotkey {
            let id = *id;
            if let Err(error) = handle.unregister_shortcut(id) {
                self.status = Status::error(format!("无法注销原全局快捷键：{error}"));
                return;
            }
        }
        match handle.register_shortcut(chord.clone(), open_translation_window) {
            Ok(id) => {
                self.hotkey = HotkeyState::Registered {
                    id,
                    chord: text.clone(),
                };
                self.settings.translate_shortcut = text;
                self.save_with_status("快捷键已更新并保存");
            }
            Err(error) => {
                let message = shortcut::describe_registration_error(Some(&handle), &chord, &error);
                let previous_text = self.settings.translate_shortcut.clone();
                let restored = if previous_text == text {
                    HotkeyState::Failed(message.clone())
                } else {
                    match shortcut::parse(&previous_text) {
                        Ok(previous) => {
                            match handle.register_shortcut(previous, open_translation_window) {
                                Ok(id) => HotkeyState::Registered {
                                    id,
                                    chord: previous_text,
                                },
                                Err(restore_error) => HotkeyState::Failed(format!(
                                    "{message}；原快捷键恢复失败：{restore_error}"
                                )),
                            }
                        }
                        Err(_) => HotkeyState::Failed(message.clone()),
                    }
                };
                self.hotkey = restored;
                self.status = Status::error(format!("{message}，快捷键未更改"));
            }
        }
    }

    /// 启动完成后向系统注册配置里的全局快捷键。
    pub fn register_hotkey(&mut self) {
        let Some(handle) = self.app_handle.clone() else {
            return;
        };
        if matches!(self.hotkey, HotkeyState::Registered { .. }) {
            return;
        }
        let chord = match shortcut::parse(&self.settings.translate_shortcut) {
            Ok(chord) => chord,
            Err(error) => {
                self.hotkey = HotkeyState::Failed(format!("快捷键无效：{error}"));
                return;
            }
        };
        match handle.register_shortcut(chord.clone(), open_translation_window) {
            Ok(id) => {
                self.hotkey = HotkeyState::Registered {
                    id,
                    chord: chord.to_string(),
                }
            }
            Err(error) => {
                let message = shortcut::describe_registration_error(Some(&handle), &chord, &error);
                self.hotkey = HotkeyState::Failed(message.clone());
                self.status = Status::error(format!("全局快捷键注册失败：{message}"));
            }
        }
    }
}

/// 测试用：不读配置文件的空状态。
#[cfg(test)]
pub fn state_for_test(config_file: PathBuf) -> State {
    State {
        settings: Settings::default(),
        config_file,
        app_handle: None,
        startup_dir: None,
        shortcut_input: ShortcutInput::Idle,
        hotkey: HotkeyState::Inactive,
        status: Status::None,
        translate_input: TextEdit::new(""),
        translate_direction: DirectionChoice::Auto,
        translate_status: TranslateStatus::Idle,
        dict_status: DictStatus::Hidden,
        speech_error: None,
        translate_generation: 0,
        device_note: String::new(),
        model_cache: Arc::new(Mutex::new(model::ModelCache::default())),
        translation_window: None,
        translation_open: false,
    }
}

/// 全局快捷键触发：打开翻译窗口；已经打开时只把它切到前台。
pub fn open_translation_window(state: &mut State, tx: &mut Tx) {
    if state.translation_open {
        tx.focus_window(crate::ui::translate_window::WINDOW_KEY);
    } else {
        let handle = tx.open_shared_window(crate::ui::translate_window::spec());
        state.translation_window = Some(handle);
        state.translation_open = true;
    }
    state.status = Status::info("翻译窗口已打开；输入中文或英文，按 Enter 翻译");
    tx.instant();
}

/// 设置页“开机自启”开关：切换后写回状态并刷新界面。
pub fn toggle_auto_start(state: &mut State, tx: &mut Tx) {
    let next = !state.settings.auto_start;
    state.set_auto_start(next);
    tx.instant();
}

/// 翻译副窗口关闭（也包括首次创建失败后）时清理状态。
pub fn translation_window_closed(state: &mut State, _tx: &mut Tx) {
    state.translation_window = None;
    state.translation_open = false;
}

/// 翻译副窗口创建失败时提示具体原因。
pub fn translation_window_open_failed(state: &mut State, reason: &str, _tx: &mut Tx) {
    state.translation_window = None;
    state.translation_open = false;
    state.status = Status::error(format!("无法打开翻译窗口：{reason}"));
}

/// 翻译窗口右上角关闭按钮。
pub fn close_translation_window(_state: &mut State, tx: &mut Tx) {
    tx.close_window();
}

/// 用 Esc 关闭翻译窗口：连同上次的输入、方向和译文一起清空。
pub fn dismiss_translation_window(state: &mut State, tx: &mut Tx) {
    clear_translation(state);
    tx.close_window();
}

/// 清空翻译窗口里的输入框、方向选择和结果区。
fn clear_translation(state: &mut State) {
    state.translate_input.clear();
    state.translate_input.focused = false;
    state.translate_direction = DirectionChoice::Auto;
    // 同时换新代号，丢弃还在路上的旧任务结果。
    state.invalidate_results();
}

/// 取一个新代号：只要求与上一个不同，不要求递增，因此不存在涨到上限后回绕的问题。
fn next_generation(previous: u64) -> u64 {
    loop {
        let candidate = random_nonce();
        if candidate != previous {
            return candidate;
        }
    }
}

/// 随机代号：`RandomState` 的键取自系统随机源，每次新建都不同，再混入当前时间。
fn random_nonce() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos()),
    );
    hasher.finish()
}

impl State {
    /// 开始一次新的请求：换一个新代号，旧任务的结果从此作废。
    fn begin_generation(&mut self) -> u64 {
        self.translate_generation = next_generation(self.translate_generation);
        self.translate_generation
    }

    /// 输入变了：作废进行中和已完成的请求，并把结果区清回初始提示。
    fn invalidate_results(&mut self) {
        self.translate_generation = next_generation(self.translate_generation);
        self.translate_status = TranslateStatus::Idle;
        self.dict_status = DictStatus::Hidden;
        self.speech_error = None;
    }

    /// 自动模式下已经识别出的方向；没有识别结果时为 `None`，下拉框显示“自动”。
    pub fn translate_direction_hint(&self) -> Option<Direction> {
        if self.translate_direction != DirectionChoice::Auto {
            return None;
        }
        match &self.translate_status {
            TranslateStatus::Loading { direction } | TranslateStatus::Ready { direction, .. } => {
                Some(*direction)
            }
            TranslateStatus::Error {
                direction: Some(direction),
                ..
            } => Some(*direction),
            TranslateStatus::Idle
            | TranslateStatus::Error {
                direction: None, ..
            } => None,
        }
    }
}

/// 设置页“运行模型”选择框：用系统原生弹出菜单显示自动 / CPU / GPU。
pub fn open_direction_menu(state: &mut State, tx: &mut Tx) {
    let menu = rune::PopupMenu::picker(
        DirectionChoice::ALL.map(|(choice, label)| (choice.key(), label)),
        state.translate_direction.key(),
    );
    tx.popup_menu(menu, "translate-direction-select", direction_picked);
}

fn direction_picked(state: &mut State, picked: Option<&str>, tx: &mut Tx) {
    if let Some(choice) = picked.and_then(DirectionChoice::from_key) {
        state.translate_direction = choice;
        tx.instant();
    }
}

/// 设置页“运行模型”选择框：用系统原生弹出菜单显示自动 / CPU / GPU。
pub fn open_runtime_menu(state: &mut State, tx: &mut Tx) {
    let menu = rune::PopupMenu::picker(
        ModelRuntime::ALL.map(|runtime| (runtime.key(), runtime.label())),
        state.settings.model_runtime.key(),
    );
    tx.popup_menu(menu, "runtime-select", runtime_picked);
}

fn runtime_picked(state: &mut State, picked: Option<&str>, tx: &mut Tx) {
    if let Some(runtime) = picked.and_then(ModelRuntime::from_key) {
        state.set_model_runtime(runtime);
        tx.instant();
    }
}

/// 设置页“朗读方案”选择框：用系统原生弹出菜单显示 Windows 语音 / Kokoro 模型。
pub fn open_tts_engine_menu(state: &mut State, tx: &mut Tx) {
    let menu = rune::PopupMenu::picker(
        TtsEngine::ALL.map(|engine| (engine.key(), engine.label())),
        state.settings.tts_engine.key(),
    );
    tx.popup_menu(menu, "tts-engine-select", tts_engine_picked);
}

fn tts_engine_picked(state: &mut State, picked: Option<&str>, tx: &mut Tx) {
    if let Some(engine) = picked.and_then(TtsEngine::from_key) {
        state.set_tts_engine(engine);
        tx.instant();
    }
}

/// 翻译窗口输入框回车触发；界面不再有“翻译”按钮。
pub fn start_translate(state: &mut State, _tx: &mut Tx) {
    begin_translate(state);
}

/// 朗读按钮：用设置中选择的方案读一段文本，语言由调用方指定。
pub fn speak_text(state: &mut State, text: &str, language: &str, tx: &mut Tx) {
    state.speech_error = None;
    crate::speech::speak(
        text.to_owned(),
        language.to_owned(),
        state.settings.tts_engine,
        state.settings.tts_model_dir_path(),
        state.app_handle.clone(),
    );
    tx.instant();
}

/// 输入框内容变化：旧译文和旧词条立刻作废，等下一次回车再查。
pub fn on_input_changed(state: &mut State, tx: &mut Tx) {
    state.invalidate_results();
    tx.instant();
}

/// 纯规则拆词：去掉标点、转小写、去重并保持出现顺序。
///
/// 只保留纯字母（允许连字符和撇号），数字和符号直接跳过。模型拆词不可用时用它兜底。
pub fn split_words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for raw in text.split_whitespace() {
        let cleaned: String = raw
            .chars()
            .filter(|ch| ch.is_ascii_alphabetic() || *ch == '-' || *ch == '\'')
            .collect();
        let word = cleaned.trim_matches(['-', '\'']).to_lowercase();
        if word.is_empty() || !dictionary::is_single_word(&word) {
            continue;
        }
        if !words.contains(&word) {
            words.push(word);
        }
    }
    words
}

/// 拆词时要用到的模型设置；和翻译任务保持一致，复用同一个已加载模型。
#[derive(Clone, Debug)]
struct SplitConfig {
    model_setting: String,
    model_config_dir: String,
    runtime: ModelRuntime,
}

/// 拆词优先用模型：模型按语义切分，能正确处理连写、缩写和特殊标点。
///
/// 模型未就绪、推理失败或一个词都没拆出来时，退回纯规则拆分，保证查词功能不会因此消失。
fn split_words_for_lookup(
    text: &str,
    config: &SplitConfig,
    cache: &Arc<Mutex<model::ModelCache>>,
) -> Vec<String> {
    match model::split_words(
        &config.model_setting,
        &config.model_config_dir,
        config.runtime,
        text,
        cache,
    ) {
        Ok(words) if !words.is_empty() => words,
        _ => split_words(text),
    }
}

/// 依次查一组单词：查到的按顺序收好，词库没有的记进 `missing`。
fn look_up_words(words: Vec<String>) -> DictEntries {
    let mut entries = DictEntries::default();
    for word in words {
        match dictionary::lookup(&word) {
            Ok(Some(entry)) => entries.entries.push(entry),
            Ok(None) => entries.missing.push(word),
            Err(error) => {
                // 词库读不出来时整组作废，只报一次原因。
                entries.failure = Some(error.message());
                return entries;
            }
        }
    }
    entries
}

fn begin_translate(state: &mut State) {
    let source = state.translate_input.text.trim().to_owned();
    if source.is_empty() {
        state.translate_status = TranslateStatus::Idle;
        state.dict_status = DictStatus::Hidden;
        return;
    }
    // 单个英文单词先查离线词典：词库命中就不必启动模型。
    if dictionary::is_single_word(&source) {
        begin_lookup(state, vec![source], None);
        return;
    }
    let Some(direction) = state.translate_direction.resolve(&source) else {
        state.translate_status = TranslateStatus::Error {
            direction: None,
            message: "只支持中文、英文和数字，请输入要翻译的单词或句子".to_owned(),
        };
        return;
    };
    start_model_translation(state, source, direction);
}

/// 启动后台模型翻译；句子直接走这里，词库没有的单词也回退到这里。
///
/// 句子译完后还要把英文那一侧拆成单词查词典，两件事在同一个后台任务里做完，
/// 这样界面只会收到一次结局，不会出现“先出译文、再刷词条”的闪烁。
fn start_model_translation(state: &mut State, source: String, direction: Direction) {
    // 英文转中文时拆原句（英文），中文转英文时拆译文（英文）：查的永远是英文那一侧。
    let english_source = match direction {
        Direction::EnToZh => Some(source.clone()),
        Direction::ZhToEn | Direction::NumberToEn => None,
    };
    let job = TranslateJob {
        source,
        direction,
        model_setting: state.settings.model_file.clone(),
        model_config_dir: state.settings.model_config_dir.clone(),
        runtime: state.settings.model_runtime,
        prompt_file: settings::prompt_file_path(),
    };
    // 拆词用同一份模型设置，在后台线程里复用刚加载好的模型。
    let model_split = SplitConfig {
        model_setting: job.model_setting.clone(),
        model_config_dir: job.model_config_dir.clone(),
        runtime: job.runtime,
    };
    state.translate_status = TranslateStatus::Loading { direction };
    state.dict_status = DictStatus::Hidden;
    let generation = state.begin_generation();
    let cache = state.model_cache.clone();
    let handle = state.app_handle.clone();
    let spawned = rune::task::spawn("glossa translate", move || {
        // 任务内部兜住 panic：无论发生什么，都写回一条结果并唤醒界面。
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            model::translate(job, &cache)
        }))
        .unwrap_or_else(|_| {
            Err(model::TranslateFailure {
                direction,
                attempts: vec!["翻译任务异常退出，请再按一次回车重试".to_owned()],
            })
        });
        // 译文出来后再拆词查词典：查不到词条不影响译文本身。
        let words = match &outcome {
            // 英文转中文时查原句里的单词；中文转英文时查译文里的单词。
            Ok(translation) => match &english_source {
                Some(text) => split_words_for_lookup(text, &model_split, &cache),
                None => split_words_for_lookup(&translation.text, &model_split, &cache),
            },
            Err(_) => Vec::new(),
        };
        let entries = if words.is_empty() {
            DictEntries::default()
        } else {
            look_up_words(words)
        };
        deliver(
            handle,
            Completed {
                generation,
                outcome: Outcome::Translation {
                    result: outcome,
                    entries: Box::new(entries),
                },
            },
        );
    });
    if let Err(error) = spawned {
        // 连线程都开不出来时立刻报错，界面不会停在“正在翻译”。
        state.translate_status = TranslateStatus::Error {
            direction: Some(direction),
            message: format!("无法启动翻译任务：{error}"),
        };
    }
}

/// 查离线词典：后台线程打开词库，把一组单词一次查完。
fn begin_lookup(state: &mut State, words: Vec<String>, translation: Option<String>) {
    let _ = translation;
    state.dict_status = DictStatus::Loading {
        word: words.join(" "),
    };
    state.translate_status = TranslateStatus::Idle;
    let generation = state.begin_generation();
    let handle = state.app_handle.clone();
    let spawned = rune::task::spawn("glossa dictionary", move || {
        let entries =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| look_up_words(words)))
                .unwrap_or_else(|_| DictEntries {
                    failure: Some("查词任务异常退出，请再试一次".to_owned()),
                    ..DictEntries::default()
                });
        deliver(
            handle,
            Completed {
                generation,
                outcome: Outcome::Dictionary(Box::new(entries)),
            },
        );
    });
    if let Err(error) = spawned {
        state.dict_status = DictStatus::Failed {
            message: format!("无法启动查词任务：{error}"),
        };
    }
}

/// 把后台结局送回界面线程：由事件队列唤醒界面，不再逐帧轮询。
fn deliver(handle: Option<AppHandle<State>>, completed: Completed) {
    // 无窗口的测试里没有句柄，结局直接丢弃；测试直接调用 `apply_completed`。
    let Some(handle) = handle else {
        return;
    };
    handle.update_if(move |state, tx| {
        if !apply_completed(state, completed) {
            return false;
        }
        tx.instant();
        true
    });
}

/// 把一条后台结局写进界面状态；返回可见内容是否真的变了。
pub(crate) fn apply_completed(state: &mut State, completed: Completed) -> bool {
    // 过期任务（输入已改或已重新提交）的结果直接丢弃，不覆盖当前界面。
    if completed.generation != state.translate_generation {
        return false;
    }
    match completed.outcome {
        Outcome::Translation { result, entries } => {
            match result {
                Ok(translation) => {
                    state.translate_status = TranslateStatus::Ready {
                        direction: translation.direction,
                        text: translation.text,
                        device: translation.device_note,
                    };
                    // 译文在上、词条在下：两者在同一个输出区里。
                    state.dict_status = dict_status_from(*entries);
                }
                Err(failure) => {
                    state.translate_status = TranslateStatus::Error {
                        direction: Some(failure.direction),
                        message: failure.message(),
                    };
                }
            }
            true
        }
        Outcome::Dictionary(entries) => {
            let entries = *entries;
            // 单独查一个词而词库没有时，回退到模型翻译，不让用户再按一次回车。
            if entries.entries.is_empty()
                && entries.failure.is_none()
                && let Some(word) = entries.missing.first().cloned()
            {
                let direction = state
                    .translate_direction
                    .resolve(&word)
                    .unwrap_or(Direction::EnToZh);
                start_model_translation(state, word, direction);
                return true;
            }
            state.dict_status = dict_status_from(entries);
            true
        }
    }
}

/// 查词结局转成界面状态：有词条就显示词条，只有失败原因才显示错误。
fn dict_status_from(entries: DictEntries) -> DictStatus {
    match entries.failure {
        Some(message) => DictStatus::Failed { message },
        None if entries.entries.is_empty() => DictStatus::Hidden,
        None => DictStatus::Found(Box::new(entries)),
    }
}

/// 窗口级按键捕获：只在录入快捷键时拦截按键。
pub fn on_key_capture(state: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if state.shortcut_input != ShortcutInput::Recording {
        return false;
    }
    if event.key == Key::Escape && event.mods.is_empty() {
        state.cancel_shortcut_recording();
        return true;
    }
    if tx.key_repeat() {
        return true;
    }
    let Some(chord) = shortcut::from_key_event(tx.physical_key(), event.mods) else {
        state.status = Status::error("不支持把这个按键设为全局快捷键，请换一个键位（Esc 取消）");
        return true;
    };
    if let Err(error) = shortcut::validate(&chord) {
        state.status = Status::error(format!(
            "{}（Esc 取消）",
            shortcut::describe_invalid(&chord, &error)
        ));
        return true;
    }
    state.apply_shortcut(chord);
    true
}

/// “选择文件…”：模型可以是单个 GGUF 文件。
pub fn choose_model_file(state: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "选择模型文件".to_owned(),
        directory: dialog_start_dir(&state.settings.model_file),
        add_to_recent: false,
        ..Default::default()
    };
    tx.open_file(options, |state: &mut State, result, tx| {
        if let Some(path) = dialog_path(result, "模型文件选择", state) {
            state.set_model_file(&path);
        }
        tx.instant();
    });
}

/// “选择目录…”：模型也可以是一个存放 GGUF 的目录。
pub fn choose_model_folder(state: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "选择模型目录".to_owned(),
        directory: dialog_start_dir(&state.settings.model_file),
        add_to_recent: false,
        ..Default::default()
    };
    tx.open_folder(options, |state: &mut State, result, tx| {
        if let Some(path) = dialog_path(result, "模型目录选择", state) {
            state.set_model_file(&path);
        }
        tx.instant();
    });
}

/// “选择目录…”：模型配置文件夹（外部 tokenizer / 配置 / 聊天模板的来源）。
pub fn choose_model_config_folder(state: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "选择模型配置文件夹".to_owned(),
        directory: dialog_start_dir(&state.settings.model_config_dir),
        add_to_recent: false,
        ..Default::default()
    };
    tx.open_folder(options, |state: &mut State, result, tx| {
        if let Some(path) = dialog_path(result, "模型配置文件夹选择", state) {
            state.set_model_config_dir(&path);
        }
        tx.instant();
    });
}

/// “选择目录…”：TTS 模型文件夹，默认是 exe 同目录。
pub fn choose_tts_model_folder(state: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "选择 TTS 模型文件夹".to_owned(),
        directory: dialog_start_dir(&state.settings.tts_model_dir),
        add_to_recent: false,
        ..Default::default()
    };
    tx.open_folder(options, |state: &mut State, result, tx| {
        if let Some(path) = dialog_path(result, "TTS 模型文件夹选择", state) {
            state.set_tts_model_dir(&path);
        }
        tx.instant();
    });
}

/// “更改位置…”：用保存对话框选一个新的配置文件位置。
pub fn choose_config_file(state: &mut State, tx: &mut Tx) {
    let current = state.config_file.clone();
    let options = FileDialogOptions {
        title: "选择配置文件位置".to_owned(),
        directory: current.parent().map(Path::to_path_buf),
        file_name: current
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()),
        add_to_recent: false,
        ..Default::default()
    };
    tx.save_file(options, |state: &mut State, result, tx| {
        if let Some(path) = dialog_path(result, "配置文件保存", state) {
            state.change_config_file(path);
        }
        tx.instant();
    });
}

fn dialog_start_dir(path_text: &str) -> Option<PathBuf> {
    if path_text.trim().is_empty() {
        return None;
    }
    let path = Path::new(path_text);
    if path.is_dir() {
        Some(path.to_path_buf())
    } else {
        path.parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
    }
}

fn dialog_path(
    result: Result<Option<PathBuf>, FileDialogError>,
    what: &str,
    state: &mut State,
) -> Option<PathBuf> {
    match result {
        Ok(path) => path,
        Err(error) => {
            state.status = Status::error(format!("无法打开{what}窗口：{error}"));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn a_sentence_is_split_into_unique_lowercase_words() {
        // 标点被去掉、大小写统一、重复词只留一次，顺序按出现先后。
        assert_eq!(
            split_words("The weather is very nice today."),
            vec!["the", "weather", "is", "very", "nice", "today"]
        );
        assert_eq!(split_words("Free, free! FREE"), vec!["free"]);
        // 连字符和撇号属于单词内部，保留；首尾的连字符去掉。
        assert_eq!(
            split_words("well-known don't --"),
            vec!["well-known", "don't"]
        );
        // 数字和纯符号不查词典。
        // 数字和纯符号不查词典。
        assert!(split_words("2024 3.14 !!").is_empty());
        assert!(split_words("").is_empty());
        // 中文不该被当成英文单词去查。
        assert!(split_words("今天天气非常好").is_empty());
    }

    /// 一句话译完后，译文在上、词条在下，两者都在同一个输出区里。
    #[test]
    fn a_translation_result_carries_the_word_entries_found_from_its_text() {
        let dir = TempDir::new("translate-entries");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        let generation = state.begin_generation();
        let entries = DictEntries {
            entries: vec![dictionary::Entry {
                headword: "free".to_owned(),
                summary: "免费的".to_owned(),
                pos_groups: Vec::new(),
                pronunciations: Vec::new(),
            }],
            missing: vec!["absent".to_owned()],
            failure: None,
        };
        let completed = Completed {
            generation,
            outcome: Outcome::Translation {
                result: Ok(model::Translation {
                    direction: Direction::EnToZh,
                    text: "免费的".to_owned(),
                    device_note: "运行设备：CPU".to_owned(),
                }),
                entries: Box::new(entries),
            },
        };
        assert!(apply_completed(&mut state, completed));
        let TranslateStatus::Ready { text, .. } = &state.translate_status else {
            panic!("应当显示译文");
        };
        assert_eq!(text, "免费的");
        let DictStatus::Found(found) = &state.dict_status else {
            panic!("应当显示词条");
        };
        assert_eq!(found.entries.len(), 1);
        assert_eq!(found.missing, vec!["absent".to_owned()]);
        // 失败原因优先于词条。
        let failed = dict_status_from(DictEntries {
            failure: Some("词库读不出来".to_owned()),
            ..DictEntries::default()
        });
        assert!(matches!(failed, DictStatus::Failed { .. }));
        // 什么都没查到时保持隐藏，不占位置。
        assert_eq!(dict_status_from(DictEntries::default()), DictStatus::Hidden);
    }

    #[test]
    fn runtime_change_is_saved_and_reloaded() {
        let dir = TempDir::new("runtime-setting");
        let config_file = dir.path().join("glossaConfig.toml");
        let mut state = state_for_test(config_file.clone());
        state.set_model_runtime(ModelRuntime::Cpu);
        assert_eq!(
            state.status,
            Status::Info("运行模型方式已保存：CPU".to_owned())
        );
        let reloaded = settings::load(&config_file).expect("reload settings");
        assert_eq!(reloaded.model_runtime, ModelRuntime::Cpu);
    }

    #[test]
    fn runtime_change_to_same_value_does_not_write() {
        let dir = TempDir::new("runtime-same");
        let config_file = dir.path().join("glossaConfig.toml");
        let mut state = state_for_test(config_file.clone());
        state.set_model_runtime(ModelRuntime::Auto);
        assert_eq!(state.status, Status::None);
        assert!(!config_file.exists());
    }

    #[test]
    fn auto_start_writes_and_removes_the_startup_launcher() {
        let dir = TempDir::new("auto-start");
        let config_file = dir.path().join("glossaConfig.toml");
        let mut state = state_for_test(config_file.clone());
        state.startup_dir = Some(dir.path().join("Startup"));
        let startup_dir = state.startup_dir.clone().expect("startup dir");

        state.set_auto_start(true);
        assert!(state.settings.auto_start);
        assert!(autostart::is_enabled_in(&startup_dir));
        assert_eq!(state.status, Status::Info("已开启开机自启".to_owned()));
        assert!(settings::load(&config_file).expect("reload").auto_start);
        let script =
            std::fs::read_to_string(autostart::launcher_path(&startup_dir)).expect("read launcher");
        assert!(script.contains("glossa"), "{script}");

        state.set_auto_start(false);
        assert!(!state.settings.auto_start);
        assert!(!autostart::is_enabled_in(&startup_dir));
        assert_eq!(state.status, Status::Info("已关闭开机自启".to_owned()));
        assert!(!settings::load(&config_file).expect("reload").auto_start);
    }

    #[test]
    fn auto_start_failure_keeps_the_setting_unchanged() {
        let dir = TempDir::new("auto-start-failure");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.startup_dir = None;

        state.set_auto_start(true);
        assert!(!state.settings.auto_start);
        match &state.status {
            Status::Error(message) => assert!(message.contains("启动文件夹"), "{message}"),
            other => panic!("expected an error, got {other:?}"),
        }
    }

    #[test]
    fn model_config_dir_change_is_saved_and_reloaded() {
        let dir = TempDir::new("model-config-setting");
        let config_file = dir.path().join("glossaConfig.toml");
        let target = dir.path().join("customModelConfig");
        let mut state = state_for_test(config_file.clone());
        state.set_model_config_dir(&target);
        assert_eq!(
            state.status,
            Status::Info("模型配置文件夹已保存，下次翻译时生效".to_owned())
        );
        let reloaded = settings::load(&config_file).expect("reload settings");
        assert_eq!(reloaded.model_config_dir, target.display().to_string());
    }

    #[test]
    fn tts_engine_change_is_saved_and_reloaded() {
        let dir = TempDir::new("tts-engine-setting");
        let config_file = dir.path().join("glossaConfig.toml");
        let mut state = state_for_test(config_file.clone());
        state.set_tts_engine(TtsEngine::Model);
        assert_eq!(
            state.status,
            Status::Info("朗读方案已保存：Kokoro 模型".to_owned())
        );
        let reloaded = settings::load(&config_file).expect("reload settings");
        assert_eq!(reloaded.tts_engine, TtsEngine::Model);
    }

    #[test]
    fn tts_model_dir_change_is_saved_and_reloaded() {
        let dir = TempDir::new("tts-model-dir-setting");
        let config_file = dir.path().join("glossaConfig.toml");
        let target = dir.path().join("kokoro");
        let mut state = state_for_test(config_file.clone());
        state.set_tts_model_dir(&target);
        assert_eq!(
            state.status,
            Status::Info("TTS 模型位置已保存，下次朗读时生效".to_owned())
        );
        let reloaded = settings::load(&config_file).expect("reload settings");
        assert_eq!(reloaded.tts_model_dir, target.display().to_string());
    }

    #[test]
    fn empty_input_returns_to_idle_without_starting_work() {
        let dir = TempDir::new("translate-empty");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_input = TextEdit::new("   ");
        begin_translate(&mut state);
        assert_eq!(state.translate_status, TranslateStatus::Idle);
    }

    #[test]
    fn non_chinese_or_english_input_is_rejected() {
        let dir = TempDir::new("translate-invalid");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_input = TextEdit::new("!! ??");
        begin_translate(&mut state);
        assert_eq!(
            state.translate_status,
            TranslateStatus::Error {
                direction: None,
                message: "只支持中文、英文和数字，请输入要翻译的单词或句子".to_owned(),
            }
        );
    }

    /// 复现用户报告的问题：翻译出结果后把输入删掉重打，旧结果必须立刻消失。
    #[test]
    fn editing_the_input_clears_the_previous_result_immediately() {
        let dir = TempDir::new("translate-edit-clears");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_input = TextEdit::new("knot");
        state.dict_status = DictStatus::Found(Box::new(DictEntries {
            entries: vec![dictionary::Entry {
                headword: "knot".to_owned(),
                summary: "名词：绳结".to_owned(),
                pos_groups: Vec::new(),
                pronunciations: Vec::new(),
            }],
            ..DictEntries::default()
        }));
        state.translate_status = TranslateStatus::Ready {
            direction: Direction::EnToZh,
            text: "结".to_owned(),
            device: "运行设备：CPU".to_owned(),
        };
        let previous_generation = state.translate_generation;
        // 用户删掉原文、改成一串数字。
        state.translate_input = TextEdit::new("1 2 3 4 5 6 7 8 9 10");
        let mut tx = Tx::default();
        on_input_changed(&mut state, &mut tx);
        assert_eq!(state.dict_status, DictStatus::Hidden, "旧词条必须消失");
        assert_eq!(
            state.translate_status,
            TranslateStatus::Idle,
            "旧译文必须消失"
        );
        assert_ne!(
            state.translate_generation, previous_generation,
            "输入变化后代号必须前进，旧任务才会被判为过期"
        );
    }

    /// 输入变了之后，先前任务的结果不能再覆盖界面。
    #[test]
    fn a_stale_task_result_is_discarded_after_the_input_changes() {
        let dir = TempDir::new("translate-stale");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        state.translate_input = TextEdit::new("knot");
        let stale_generation = state.begin_generation();
        state.translate_input = TextEdit::new("1 2 3");
        let mut tx = Tx::default();
        on_input_changed(&mut state, &mut tx);
        assert_ne!(
            stale_generation, state.translate_generation,
            "输入变化后代号必须前进，旧任务才会被判为过期"
        );
        // 过期任务的结果到达时必须被丢弃，不能覆盖当前界面。
        let stale = Completed {
            generation: stale_generation,
            outcome: Outcome::Translation {
                result: Ok(model::Translation {
                    direction: Direction::EnToZh,
                    text: "旧的译文".to_owned(),
                    device_note: "运行设备：CPU".to_owned(),
                }),
                entries: Box::new(DictEntries::default()),
            },
        };
        assert!(!apply_completed(&mut state, stale));
        assert_eq!(state.translate_status, TranslateStatus::Idle);
    }

    /// 代号只要求与上一个不同，不靠递增，因此不存在涨到上限后回绕撞车的问题。
    #[test]
    fn a_new_generation_never_repeats_the_previous_one() {
        // 回绕边界附近也必须换新值：旧实现 `wrapping_add(1)` 在这里会变回 0。
        for previous in [0, 1, u64::MAX - 1, u64::MAX] {
            let next = next_generation(previous);
            assert_ne!(next, previous, "代号必须和上一个不同：{previous}");
        }
    }

    /// 回绕后恰好撞上旧代号时，旧任务会被误判为有效；新实现不能出现这种撞车。
    #[test]
    fn generations_do_not_cycle_back_to_an_earlier_value() {
        let mut seen = std::collections::HashSet::new();
        let mut current = 0;
        for _ in 0..1000 {
            current = next_generation(current);
            assert!(seen.insert(current), "代号重复出现：{current}");
        }
    }

    #[test]
    fn a_panicking_task_still_reports_an_error_instead_of_hanging() {
        let dir = TempDir::new("translate-panic");
        let mut state = state_for_test(dir.path().join("glossaConfig.toml"));
        // 直接模拟后台任务：panic 后仍应把错误写回界面状态。
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || -> Result<model::Translation, model::TranslateFailure> { panic!("boom") },
        ))
        .unwrap_or_else(|_| {
            Err(model::TranslateFailure {
                direction: Direction::EnToZh,
                attempts: vec!["翻译任务异常退出，请再按一次回车重试".to_owned()],
            })
        });
        let completed = Completed {
            generation: state.translate_generation,
            outcome: Outcome::Translation {
                result: outcome,
                entries: Box::new(DictEntries::default()),
            },
        };
        assert!(apply_completed(&mut state, completed));
        match &state.translate_status {
            TranslateStatus::Error { message, .. } => {
                assert!(message.contains("异常退出"), "错误信息要能提示用户重试");
            }
            other => panic!("panic 必须转成错误状态，实际是 {other:?}"),
        }
    }
}
