---
name: glossa
description: Use when translating Chinese or English with the local Glossa CLI (glossa.exe), or when reading or changing Glossa settings such as the model path, model config folder, runtime device, global shortcut, startup at login, or config file location. 使用本地 Glossa 命令行翻译中英文，或用 glossa.exe set 读取/修改 Glossa 设置时使用。
---

# Glossa CLI

Glossa 是自带本地翻译模型、离线词典和 CUDA 运行库的便携 Windows 程序；发布目录包含 `glossa.exe`、5 个必需的运行库 DLL、`models\`（GGUF 模型和 `modelConfig\`）、`dictionary\openDictionary.sqlite` 和 `tts\`（Kokoro 模型）。带参数的调用不打开窗口，运行时不联网；不带参数才打开图形界面。

## 找到程序

优先使用 PATH 里的 `glossa.exe`；否则使用项目中的 `dist\glossa.exe` 或向用户确认路径。不要自行下载模型。同目录的 `cublas64_13.dll`、`cublasLt64_13.dll`、`curand64_10.dll`、`sherpa-onnx-c-api.dll`、`onnxruntime.dll` 五个运行库必须保留，缺任一程序都无法启动。

## 翻译

```powershell
glossa.exe "你好"
glossa.exe "Hello, how are you?"
glossa.exe -- "--leading text"
```

- 标准输出只包含译文，错误写到标准错误；退出码 0 成功。
- 自动判断方向：含中文译为英文，含拉丁字母译为中文，只有数字和标点时也译为英文（数字写成英文读法）；都不含则退出码 2。
- 提示词模板在 `glossa.exe` 同级的 `translatePrompt.txt`，必须包含 `{target}` 和 `{source}`；文件缺失时用内置模板，内容不合法时报错。
- `set` 是保留子命令，翻译裸词 `set` 或以 `-` 开头的文本时必须加 `--`。
- 每次调用都会在进程内加载模型，首次可能需要数秒。
- Rune 的 GUI 调试参数（如 `--snap`）仍交给图形界面，不会被当作翻译文本。
- CLI 只输出模型译文；离线词典只在图形界面的查词面板里生效。

## 图形界面查词

打开翻译窗口（默认 `Ctrl+Alt+Q`）后输入**单个英文单词**，按 Enter 直接查离线词典，面板显示词性、中文释义、词形变化、近反义词和 US/UK 音标；输入句子才走模型。词库没有的单词会自动回退到模型翻译，不需要再点一次。

词典文件是同级的 `dictionary\openDictionary.sqlite`（Open Dictionary v2.0，84212 词条，数据 CC BY-SA 4.0）。缺文件时面板提示具体路径，不会静默回退。

## 设置

```powershell
glossa.exe set list
glossa.exe set model_runtime=cpu
glossa.exe set translate_shortcut=ctrl+alt+q
glossa.exe set auto_start=true
glossa.exe set tts_engine=model
glossa.exe set tts_model_dir="D:\Tools\Glossa\tts"
glossa.exe set model_file="D:\Tools\Glossa\models\model.gguf"
glossa.exe set model_config_dir="D:\Tools\Glossa\models\modelConfig"
glossa.exe set config_file="D:\cfg\glossaConfig.toml"
```

`set list` 按设置分组输出（当前为 `常规`），每行是 `键 = 值  # 中文标签`；解析时以第一个 ` = ` 分隔，去掉 `  # ` 及其后的注释。示例：

```text
常规
  model_file = D:\Tools\Glossa\models\model.gguf  # 模型文件
  model_config_dir = D:\Tools\Glossa\models\modelConfig  # 模型配置文件夹
  model_runtime = cpu  # 运行模型
  tts_engine = model  # 朗读方案
  tts_model_dir = D:\Tools\Glossa\tts  # TTS 模型位置
  translate_shortcut = ctrl+f  # 打开翻译窗口快捷键
  auto_start = false  # 开机自启
  config_file = D:\cfg\glossaConfig.toml  # 配置文件位置
```

| 键 | 取值 |
|---|---|
| `model_file` | GGUF 文件或只含一个 GGUF 的目录；必须存在；默认是 exe 同级的 `models` |
| `model_config_dir` | 模型配置文件夹；不存在会创建，为空时使用 GGUF 内嵌配置；默认是 `models\modelConfig` |
| `model_runtime` | `auto`、`cpu` 或 `gpu`；`auto` 优先 GPU 并在失败时回退 CPU，`cpu` 强制 CPU，`gpu` 强制 GPU |
| `tts_engine` | `windows` 或 `model`；默认 `windows` 用系统 SAPI，`model` 用 sherpa-onnx 加载 Kokoro-82M |
| `tts_model_dir` | Kokoro 模型文件夹，默认是 exe 同级的 `tts`；必须已存在，并含 `model.onnx`（或 `model.int8.onnx`）、`voices.bin`、`tokens.txt`、`lexicon-us-en.txt`、`lexicon-zh.txt` |
| `translate_shortcut` | 全局快捷键，例如 `ctrl+alt+q`；需要修饰键或为 F1–F24 |
| `auto_start` | `true` 或 `false`；开启后在当前用户启动文件夹放置 `Glossa.cmd`，登录 Windows 后自动启动 Glossa，不写注册表 |
| `config_file` | 切换当前 `glossaConfig.toml` 的位置，并把当前设置保存到新位置 |

- 只在用户明确要求时修改设置；`set list` 是只读的。
- 成功时退出码 0，并在标准输出打印最终的 `键 = 值`；设置无效或用法错误退出码 2 且不保存；读配置或模型失败退出码 1。
- 路径会转成绝对路径；含空格的路径需要加引号。
- 如果图形界面正打开并持有设置，修改前先请用户关闭它，避免界面保存旧设置时覆盖 CLI 的修改。
- `glossa.exe --help` 查看命令帮助；`glossa.exe` 不带参数打开图形界面。
