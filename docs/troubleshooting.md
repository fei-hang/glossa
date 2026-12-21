# 排障

## 双击没反应，或进程一闪就退出

先确认三个 CUDA 运行库、两个 sherpa-onnx 运行库和 `glossa.exe` 在同一目录：

```text
glossa.exe
cublas64_13.dll
cublasLt64_13.dll
curand64_10.dll
sherpa-onnx-c-api.dll
onnxruntime.dll
```

缺其中任意一个，Windows 会在加载阶段直接终止进程，不会弹出任何提示。这五个是全部必需项，`cudart64_13.dll` 不需要，多放也无用。

用命令行验证程序本身是否完好：

```powershell
glossa.exe --version
```

正常输出 `glossa 0.1.0`。

## 提示“翻译失败”

常见原因：

| 提示 | 处理 |
| --- | --- |
| 找不到模型文件 / 目录里没有 GGUF | 默认目录是 exe 同级的 `models`；在设置页重新选 `model_file`，或在 `glossa.exe set model_file=...` 里给出完整路径 |
| 目录里有多个 GGUF 模型文件 | 直接指定具体文件，不要让设置指向目录 |
| 提示词文件 … 缺少占位符 | 检查 `translatePrompt.txt` 是否同时包含 `{target}` 和 `{source}` |

## GPU 没被用上

设置页「运行模型」选的是 `auto` 时，GPU 初始化失败会静默回退 CPU，翻译仍然可用，只是慢。想确认实际设备，看翻译窗口输入框下方的「运行设备」一行。

想强制 GPU 并看到失败原因：

```powershell
glossa.exe set model_runtime=gpu
```

需要 NVIDIA 显卡和已安装的驱动；不需要安装 CUDA Toolkit。

## 词典查不到

词典只对**单个英文单词**生效；句子、数字、中文都会走模型。

缺词库时面板会提示具体路径：

```text
没有找到词典文件 …\dictionary\openDictionary.sqlite；请把 openDictionary.sqlite 放到 glossa.exe 同级的 dictionary 目录
```

词库里没有的单词会自动回退到模型翻译，不需要再按一次 Enter。

## 朗读没有声音或报错

| 提示 | 处理 |
| --- | --- |
| 未找到 en-US / zh-CN 语音 | 当前是 Windows 方案，在 Windows 设置里安装对应语音，或改用 Kokoro 模型方案 |
| 找不到 TTS 模型文件夹 | 在设置页「TTS 模型位置」选择正确目录，或把模型文件放到 exe 同级的 `tts` 目录 |
| TTS 模型文件夹 … 缺少文件 | 补齐 `model.onnx` 或 `model.int8.onnx`、`voices.bin`、`tokens.txt`、`lexicon-us-en.txt`、`lexicon-zh.txt` |
| 无法加载 Kokoro 模型 | 确认 `sherpa-onnx-c-api.dll`、`onnxruntime.dll` 与 `glossa.exe` 同目录，模型文件完整 |
| 无法打开音频输出设备 | 检查 Windows 默认播放设备是否可用，然后重试 |

## 命令行报错

| 退出码 | 含义 | 常见原因 |
| --- | --- | --- |
| `0` | 成功 | — |
| `1` | 运行失败 | 模型加载失败、推理失败、配置读取失败 |
| `2` | 用法或取值错误 | 没有给文本、文本不含中英文、`set` 键名或取值不合法 |

文本以 `-` 开头或正好是 `set` 时，会被当成参数或子命令，需要加 `--`：

```powershell
glossa.exe -- "set"
```

## 快捷键没反应

全局快捷键需要至少一个修饰键（`Ctrl` / `Alt` / `Shift` / `Win`），或使用 `F1`–`F24`。被别的程序占用时不会生效，换一个组合即可：

```powershell
glossa.exe set translate_shortcut=ctrl+alt+q
```

## 程序关不掉

关闭主窗口只是收到托盘，程序仍在后台。右键托盘图标选「退出 Glossa」才会真正结束进程。
