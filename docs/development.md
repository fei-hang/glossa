# 架构与开发

## 技术栈

| 层 | 选型 |
| --- | --- |
| 界面 | [Rune](https://github.com/rune-rs/rune)（本地源码 `../rune/crates/rune`） |
| 推理 | [mistral.rs](https://github.com/EricLBuehler/mistral.rs)（本地源码 `../mistral.rs/mistralrs`，启用 `cuda` feature） |
| 朗读 | Windows SAPI 5（Rune `speech`）或 [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) + Kokoro-82M；模型生成的音频用 `rodio` 播放 |
| 词典 | [turso](https://github.com/tursodatabase/turso)（纯 Rust SQLite 实现） |
| 异步 | `tokio`（`rt-multi-thread`） |

主 crate 顶部是 `#![forbid(unsafe_code)]`。第三方原生构建只有 mistral.rs 的 CUDA 内核；Kokoro 朗读使用 sherpa-onnx 的预编译共享库，不在本仓库编译 C/C++。

## 目录

```text
src/
  main.rs            入口：分发 CLI 与 GUI，注册图标资源、单实例、托盘
  cli.rs             命令行：翻译、set list、set <键>=<值>
  app.rs             应用状态与事件处理
  autostart.rs       开机自启：用户启动文件夹里的启动脚本
  icon.rs            应用图标（托盘、任务栏、exe 共用）
  model.rs           模型加载与推理，只通过 mistral.rs
  dictionary.rs      离线词典查询
  settings.rs        配置文件读写
  shortcut.rs        全局快捷键解析与校验
  speech/            朗读：Windows SAPI 与 Kokoro 模型两种后端
  tray.rs            托盘图标与菜单
  ui/                界面：主题、标题栏、设置页、翻译窗口、词典面板
build.rs             把 16–256px 图标写成 Win32 资源嵌进 exe
docs/                文档
skills/glossa/       给 Agent 用的命令行说明
```

## 数据流

```text
ui → service → model / storage
      ↑
      └── 后台任务经 AppHandle::update / update_if 写回状态并重绘
```

- `view` 是纯函数：只描述界面，不做 I/O、不推理、不改状态。
- 副作用只出现在事件 handler、后台回调和 `service`。
- 推理放在 `rune::task::spawn` 的后台任务里，帧循环里不读文件、不写文件、不做推理。
- 后台任务无论成功、失败还是 panic，都必须通过回调写回结果。

## 构建

前置：Windows x64、Rust、MSVC，以及项目内的 `cuda-13.4.3`（含 `nvcc`）。

```powershell
$cuda = (Resolve-Path '.\cuda-13.4.3').Path
$env:CUDA_PATH=$cuda; $env:CUDA_HOME=$cuda; $env:CUDA_ROOT=$cuda; $env:CUDA_TOOLKIT_PATH=$cuda
$env:PATH = "$cuda\bin;$cuda\bin\x64;$env:PATH"
cargo build --release --target x86_64-pc-windows-msvc
```

不要用 CUDA 13.5：`cudarc` 0.19.10 最高支持 13.4。

`sherpa-onnx` 依赖默认会下载对应平台的预编译库；网络不可用时，可设置 `SHERPA_ONNX_LIB_DIR` 指向含 `sherpa-onnx-c-api.lib`、`onnxruntime.lib` 和对应 DLL 的目录。Windows 共享库模式构建后，`sherpa-onnx-c-api.dll` 与 `onnxruntime.dll` 需要和 `glossa.exe` 放在同一目录。

## 测试

```powershell
cargo fmt --package glossa
cargo clippy --all-targets -- -D warnings
cargo test
```

`cargo fmt --all` 会因 `../rune` 缺文件失败，只能按 package 格式化。

使用本地 sherpa-onnx 共享库时，发布目录把 `sherpa-onnx-c-api.dll`、`onnxruntime.dll` 直接放在 `glossa.exe` 旁边。Windows 11 的 `C:\Windows\System32\onnxruntime.dll` 是 1.17，比 sherpa-onnx 2.0.4 需要的 1.28 旧，会报 `The requested API version [28] is not available`；因为系统目录优先于 `PATH`，跑 `--ignored` 的 Kokoro 测试时要把 1.28 的两个 DLL 复制到测试可执行文件所在目录（`cargo test` 输出里 `Running unittests` 的路径）。

## 打包

产物在 `target/x86_64-pc-windows-msvc/release/glossa.exe`。复制到发布目录时一并带上 `cublas64_13.dll`、`cublasLt64_13.dll`、`curand64_10.dll`、`sherpa-onnx-c-api.dll`、`onnxruntime.dll`，并把 CUDA Toolkit 的 `LICENSE` 复制为 `CUDA-LICENSE.txt`；这五个 DLL 缺任一程序都无法启动，且必须留在 exe 同目录。数据文件按用途分目录：GGUF 和 `modelConfig\` 放 `models\`，离线词典放 `dictionary\openDictionary.sqlite`，Kokoro 模型放 `tts\`。

验收：把 exe 和 5 个必需运行库 DLL 放进没有 CUDA Toolkit 的空目录能直接运行，`dumpbin /dependents glossa.exe` 只额外列出 `sherpa-onnx-c-api.dll`（它再依赖 `onnxruntime.dll`）。

## 代码约定

- 小文件、单一职责：非测试代码超过 800 行就拆，1500 行是硬上限。
- 按能力组织目录；`mod` 与 `pub use` 一行一个、按字母排序。
- 单向依赖：界面不碰模型内部，模型不认识界面。
- 命名说话：类型 `PascalCase`，函数与变量 `snake_case`，界面 key 带模块前缀。
- 错误要具体：`Result<T, E>` + 本模块 `Error` enum；生产代码不用 `unwrap` / `expect`。
- 颜色、间距、字号集中在 `ui/theme.rs`，不散落裸数字。
