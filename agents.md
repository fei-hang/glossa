# Glossa — 项目约定

## 0. 一句话

Windows 桌面程序：用**本地模型**做翻译和词典查询。Rust 编写，界面用本地 Rune 框架；交付物是 `glossa.exe` 加一组运行库 DLL（可选 Kokoro 朗读模型），整个目录可单独拷贝运行，断网可用。

## 1. 硬约束（不可协商）

1. **纯 Rust**，主 crate 顶部 `#![forbid(unsafe_code)]`。不写 C/C++，不绑定 llama.cpp 等其它大模型推理库。第三方原生构建只有 mistral.rs 的 `cuda` feature；不启用 `cudnn`、`flash-attn`、`nccl`、`cutile`、`mkl`。**朗读例外**：模型方案使用 sherpa-onnx 的预编译共享库（Rust 接口 `sherpa-onnx`），不把 C/C++ 源码引入本仓库。
2. **大模型推理只用 mistral.rs**，指向本机 `../mistral.rs/mistralrs`（crates.io 0.8.1 不支持 hunyuan-dense，用 master 源码）；禁止其它大模型推理引擎和手写加载器，加载与推理只在模型封装模块调用。朗读模型使用 sherpa-onnx + Kokoro-82M，只用于语音合成。
3. **UI 只用 Rune**，指向本机 Rune 源码。
4. **便携目录，不是单 exe**。发布目录含 `glossa.exe` 和 5 个必需的运行库 DLL（`cublas64_13.dll`、`cublasLt64_13.dll`、`curand64_10.dll`、`sherpa-onnx-c-api.dll`、`onnxruntime.dll`），缺任一即无法启动；Kokoro 模型文件只在选择模型朗读时需要。不附带 CUDA Toolkit，不依赖 WebView2 / Python / Node。`auto` 在 GPU 初始化失败时回退 CPU。
5. **无需额外安装**：运行 GPU 只需 NVIDIA 驱动。不写注册表、不写系统目录；用户数据只写用户目录或 exe 同目录。
6. **代码为人而写**：结构直白、命名清晰、文件短小。
7. **必须提供 CLI 和对应 Agent skill**：`glossa.exe <文本>` 只把译文写到 stdout，`set list` 分组列出设置，`set <键>=<值>` 改一项；与 GUI 共用 `glossaConfig.toml`，退出码 0 成功 / 1 运行失败 / 2 用法错误。键名以 `--help` 和 `set list` 为准；skill 在 `skills/glossa/SKILL.md`，与 CLI 同步维护。
8. **禁止**：不用 winit / egui / Tauri / Electron；不把 Rune 改成 git 依赖，不引入 `[patch.crates-io]`。

## 2. 依赖

`rune`（`../rune/crates/rune`）、`mistralrs`（`../mistral.rs/mistralrs`，feature `cuda`）、`sherpa-onnx`（2.0.4，`shared` feature，朗读模型）、`rodio`（`playback` feature，播放合成音频）、`tokio`（`rt-multi-thread`）、`toml`、`turso`（纯 Rust SQLite，`default-features = false`，用于离线词典）。`hf-hub` 指向本机 `../hf-hub`；本地 mistral.rs 打开 `tokenizers` 的 `fancy-regex`，`toktrie_hf_tokenizers`/`toktrie` 固定 1.4.0。别的依赖先不加。

本地 mistral.rs 有三处补丁，升级前逐条确认上游已修复再移除：`mistralrs-quant` 的 Windows rotary CUDA 内核按 `i64` 传参（issue #2575 / PR #2583）；`mistralrs-core` 的 `nvidia-smi` 调用经 `hidden_command` 加 `CREATE_NO_WINDOW`；`mistralrs-core/build.rs` 的 `set_git_revision()` 仅在 `.git/HEAD` 存在时输出 `rerun-if-changed`。

## 3. 目录与代码设计哲学

不预先规定模块名和目录层级，按下面几条自然生长：

- **小文件、单一职责**：一个文件只做一件事；非测试代码超 800 行就拆，1500 行是硬上限。
- **按能力组织**：同一能力放一起，变复杂才升为目录；出现两个以上 `x_*.rs` 就收进 `x/` 目录；`mod` 与 `pub use` 一行一个、按字母排序。
- **单向依赖**：界面不碰模型内部，模型不认识界面；共享类型放中立处。
- **测试就近**：单元测试放同级 `tests.rs` 或 `*_tests.rs`，单文件不超 1000 行；跨模块流程放 `tests/`。
- **命名说话**：类型 `PascalCase`，函数/变量 `snake_case`；UI key 带模块前缀如 `dict/query`；禁止 `data2`、`tmp`、`x`。
- **view 是纯函数**：只描述界面，不做 I/O、不推理、不改状态；副作用只在事件 handler、后台回调、`service`。
- **显式状态机**：阶段行为用 `enum + step`，不用一堆 `bool` / `Option`。
- **错误要具体**：`Result<T, E>` + 本模块 `Error` enum；生产代码不用 `unwrap` / `expect`（测试除外）；给用户看的错误用中文说明原因和下一步。
- **最小公开面**：默认私有，确实被别的模块用到才 `pub`。
- **不做隐藏魔法**：颜色、间距、字号进 `ui/theme.rs`；常量命名说明用途，不散落裸数字。
- **临时产物随手清**：实验脚本、截图、日志不留项目根目录。

## 4. 数据流与线程

- 单向流动：`ui → service → model/storage`；反向只通过更新 `State` 触发重绘。
- 推理放后台任务（`rune::task::spawn`），结果由后台任务经 `AppHandle::update` / `update_if` 回调写回状态并重绘（不使用 `poll`）；**帧循环里不读文件、不写文件、不做推理**。
- 后台任务任何结局（成功、失败、panic）都必须通过回调写回结果，不能静默丢请求。
- 慢活从 `on_ready` 开始，先出首屏再加载模型；模型未就绪时显示明确状态。
- 后台回调只在可见状态真的变化时才请求重绘（`AppHandle::update_if` 返回 `true`）。

## 5. 数据与模型

- 设置存 `glossa.exe` 同级的 `glossaConfig.toml`。
- 模型是同级 `models` 目录里的 GGUF；`model_config_dir` 默认 `models\modelConfig`，为空时用 GGUF 内嵌的配置、tokenizer 和聊天模板，有外部资产时优先外部资产。
- 提示词模板是同级的 `translatePrompt.txt`，须含 `{target}` 和 `{source}`，可重复出现并全部替换；缺失时用内置模板，不合法时报错。
- 离线词典是同级的 `dictionary\openDictionary.sqlite`（Open Dictionary v2.0，`distribution_sqlite_v1` 打包，数据 CC BY-SA 4.0）；单个英文单词查词库，句子才走模型。词库只读打开，缺文件时明确报错而不是静默回退。
- 朗读方案 `tts_engine` 默认 `windows`（SAPI 5）；`model` 使用 sherpa-onnx + Kokoro-82M。模型文件夹 `tts_model_dir` 默认同级 `tts`，需含 `model.onnx` 或 `model.int8.onnx`、`voices.bin`、`tokens.txt`、`lexicon-us-en.txt`、`lexicon-zh.txt`；`sherpa-onnx-c-api.dll`、`onnxruntime.dll` 必须放 exe 同目录。
- 发布目录分类：5 个运行库 DLL 和 `glossa.exe` 在根目录（Windows 加载器要求，不能放子目录）；GGUF 和 `modelConfig\` 在 `models\`；离线词典在 `dictionary\`；Kokoro 模型在 `tts\`；`glossaConfig.toml` 和 `translatePrompt.txt` 在根目录。

## 6. 构建与打包

```powershell
cargo fmt --package glossa   # fmt --all 会因 ../rune 缺文件失败
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release --target x86_64-pc-windows-msvc
```

前置：Windows x64、Rust、MSVC、项目内 `cuda-13.4.3`（含 `nvcc`）。构建前加载 `vcvars64.bat`，并把 CUDA 环境指向项目内目录：

```powershell
$cuda = (Resolve-Path '.\cuda-13.4.3').Path
$env:CUDA_PATH=$cuda; $env:CUDA_HOME=$cuda; $env:CUDA_ROOT=$cuda; $env:CUDA_TOOLKIT_PATH=$cuda
$env:PATH = "$cuda\bin;$cuda\bin\x64;$env:PATH"
```

不要用 CUDA 13.5（cudarc 0.19.10 最高支持 13.4）。`.cargo/config.toml` 的 `NVCC_PREPEND_FLAGS` 加 `/Zc:preprocessor` 和 `/utf-8`，绕过 MSVC + CUDA 13 构建 MoE 静态库的问题，不要删；`mistralrs-quant` 构建期会克隆固定 commit 的 cutlass，不要改。

产物 `target/x86_64-pc-windows-msvc/release/glossa.exe`，复制到 `dist/` 时带上 CUDA `bin\x64` 下的 `cublas64_13.dll`、`cublasLt64_13.dll`、`curand64_10.dll`，并把 Toolkit 的 `LICENSE` 复制为 `dist/CUDA-LICENSE.txt`；`nvcuda.dll` 不复制。`cudart64_13.dll` 不是必需项：`dumpbin /dependents glossa.exe` 只列出前三个，实测去掉它后 `auto` 和 `gpu` 两种模式都能正常翻译，所以不要再复制它，也不要把它写进依赖清单。还要复制 `sherpa-onnx-c-api.dll`、`onnxruntime.dll`，它们和主程序一起启动，缺任一同样无法启动。数据文件放子目录：`dist/models/`（GGUF 与 `modelConfig/`）、`dist/dictionary/openDictionary.sqlite`、`dist/tts/`（Kokoro 模型）。`sherpa-onnx` 默认会下载预编译库；网络不可用时设置 `SHERPA_ONNX_LIB_DIR` 指向含 `.lib` 和 `.dll` 的目录。验收：把 exe 和 5 个必需 DLL 放进没有 CUDA Toolkit 的空目录，`--version` 与一次真实翻译都能成功；`dumpbin /dependents glossa.exe` 只额外列出 `sherpa-onnx-c-api.dll`（它再依赖 `onnxruntime.dll`）。
