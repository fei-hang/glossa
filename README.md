<div align="center">

# Glossa

**离线中英翻译与英文词典，一个 exe 加三个 DLL，拷到哪台 Windows 都能用。**

</div>

Glossa 是一个 Windows 桌面翻译工具：自带本地 GGUF 模型和 8 万余词的离线英文词典，翻译和查词都在本机完成，不联网、不上传文本、不需要注册账号。适合需要在内网、离线环境或隐私敏感场景下快速中英互译的人。

![设置页](docs/images/settings.png)

![输入 serendipity 查词典](docs/images/translate.png)

## 为什么用 Glossa

| 常见做法 | 它的代价 | Glossa 的做法 |
| --- | --- | --- |
| 在线翻译网页 / API | 文本离开本机，离线不可用 | 模型和词典都在本地，断网照常工作 |
| 安装带模型的桌面软件 | 需要安装包、写注册表、依赖 WebView2 | 整个目录可直接拷贝运行，删掉目录即卸载 |
| 用词典软件查词 | 只查词，不翻译整句 | 单个英文单词查离线词典，句子交给本地模型 |
| 自己跑 llama.cpp | 要配环境、编译、管理量化文件 | 只带 `glossa.exe` 和运行库 DLL，整个目录可拷贝 |

## 快速开始

**前置条件**：Windows 10/11 x64；用 GPU 推理需要 NVIDIA 显卡和已安装的驱动（不需要 CUDA Toolkit）。

1. 把发布目录整个拷贝到任意位置（例如 `D:\Tools\Glossa`）。
2. 双击 `glossa.exe` 打开设置页，把 GGUF 模型放进 `models` 目录（或在「模型文件」里选择你的 GGUF 模型）；「模型配置文件夹」默认是 `models\modelConfig`（留空则使用 GGUF 内嵌配置）。
3. 按 `Ctrl + Alt + Q` 打开翻译窗口，输入中文或英文，按 Enter。
4. 想用 Kokoro 模型朗读时，在设置页把「朗读方案」改成「Kokoro 模型」，模型文件默认放在 `tts` 目录，也可以用「TTS 模型位置」指定其它文件夹。

## 用法

### 图形界面

| 操作 | 说明 |
| --- | --- |
| `Ctrl + Alt + Q` | 打开翻译窗口（快捷键可在设置页改） |
| 输入单个英文单词 | 查离线词典：音标、词性、中文释义、词形变化、近反义词 |
| 点击词条右侧的喇叭 | 朗读该单词（美式英语）；默认用 Windows 自带 TTS，也可在设置页切换为 Kokoro 模型 |
| 点击译文右侧的喇叭 | 朗读译文；中文用中文语音，英文用美式英语语音；同样跟随「朗读方案」设置 |
| 输入句子 | 交给本地模型翻译，自动判断中译英或英译中 |
| 关闭主窗口 | 程序留在托盘，从托盘菜单重新打开或退出 |
| 设置页打开「开机自启」 | 登录 Windows 后自动启动 Glossa；启动脚本放在用户启动文件夹，不写注册表 |

### 命令行

带参数启动时不打开窗口，译文写到标准输出，错误写到标准错误。

```powershell
glossa.exe "你好，世界"
```

```text
Hello, world
```

```powershell
glossa.exe "The quick brown fox jumps over the lazy dog."
```

```text
敏捷的棕色狐狸跳过懒狗。
```

以 `-` 开头或正好是 `set` 的文本要加 `--`：

```powershell
glossa.exe -- "set"
```

查看和修改设置：

```powershell
glossa.exe set list
glossa.exe set model_runtime=cpu
glossa.exe set translate_shortcut=ctrl+alt+q
glossa.exe set auto_start=true
glossa.exe set tts_engine=model
glossa.exe set tts_model_dir="D:\Tools\Glossa\tts"
```

退出码：`0` 成功，`1` 运行失败（模型加载、推理、读配置出错），`2` 用法或取值错误。

## 配置

设置保存在 `glossa.exe` 同级的 `glossaConfig.toml`，图形界面和命令行共用同一份文件。

| 键 | 取值 | 默认 | 说明 |
| --- | --- | --- | --- |
| `model_file` | 路径 | exe 同级 `models` | GGUF 文件，或只含一个 GGUF 的目录 |
| `model_config_dir` | 路径 | `models\modelConfig` | 外部配置目录；为空时用 GGUF 内嵌的配置、tokenizer 和聊天模板 |
| `model_runtime` | `auto` / `cpu` / `gpu` | `auto` | `auto` 先试 GPU，失败回退 CPU |
| `tts_engine` | `windows` / `model` | `windows` | 朗读方案：Windows 自带 TTS，或 sherpa-onnx 加载 Kokoro-82M |
| `tts_model_dir` | 路径 | exe 同级 `tts` | Kokoro 模型文件所在文件夹；需含 `model.onnx`（或 `model.int8.onnx`）、`voices.bin`、`tokens.txt`、`lexicon-us-en.txt`、`lexicon-zh.txt` |
| `translate_shortcut` | 快捷键 | `ctrl+alt+q` | 打开翻译窗口的全局快捷键 |
| `auto_start` | `true` / `false` | `false` | 开机自启；登录 Windows 后自动启动 Glossa（用户启动文件夹里的 `Glossa.cmd`） |
| `config_file` | 路径 | 同级 `glossaConfig.toml` | 切换配置文件位置，当前设置会一起写过去 |

同级的 `translatePrompt.txt` 是提示词模板，必须同时包含 `{target}` 和 `{source}`；文件缺失时用内置模板，内容不合法时报错。

## 发布目录里都有什么

| 文件 | 作用 |
| --- | --- |
| `glossa.exe` | 主程序，图形界面和命令行都在里面 |
| `cublas64_13.dll`、`cublasLt64_13.dll`、`curand64_10.dll` | CUDA 运行库；三个缺一不可，缺任意一个程序直接起不来 |
| `sherpa-onnx-c-api.dll`、`onnxruntime.dll` | sherpa-onnx 运行库；主程序链接了它们，缺任一程序无法启动 |
| `tts\` | Kokoro-82M 模型文件：`model.onnx` / `model.int8.onnx`、`voices.bin`、`tokens.txt`、`lexicon-us-en.txt`、`lexicon-zh.txt`、`dict/`、`*.fst`；也可用 `tts_model_dir` 指定其它目录 |
| `dictionary\` | 离线词典 `openDictionary.sqlite`（Open Dictionary v2.0，数据 CC BY-SA 4.0） |
| `models\` | 本地 GGUF 模型（需自备）和 `modelConfig\` 模型配置文件夹 |
| `glossaConfig.toml`、`translatePrompt.txt` | 设置与提示词模板 |
| `CUDA-LICENSE.txt` | CUDA 运行库的许可证 |
| `SHERPA-ONNX-LICENSE.txt`、`ONNXRUNTIME-LICENSE.txt`、`KOKORO-LICENSE.txt` | TTS 运行库和模型的许可证 |

## 文档

- [配置说明](docs/configuration.md)：每一项设置的细节、配置文件位置切换、提示词模板写法
- [排障](docs/troubleshooting.md)：程序起不来、GPU 回退、词典查不到、命令行报错
- [架构与开发](docs/development.md)：目录结构、数据流、构建与测试、代码约定
- [Agent 集成](skills/glossa/SKILL.md)：给 AI Agent 用的命令行说明

## 贡献

```powershell
cargo fmt --package glossa
cargo clippy --all-targets -- -D warnings
cargo test
```

提 PR 前这三条要全绿。构建细节见[架构与开发](docs/development.md)。

## 许可证

This project is licensed under the MIT License — see the [LICENSE](LICENSE) file for details.

离线词典数据来自 [Open Dictionary](https://github.com/ahpxex/open-dictionary)，按 CC BY-SA 4.0 分发；CUDA 运行库版权归 NVIDIA，见 `CUDA-LICENSE.txt`。
