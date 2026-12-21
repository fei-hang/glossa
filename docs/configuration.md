# 配置说明

Glossa 的全部设置都在 `glossa.exe` 同级的 `glossaConfig.toml` 里，图形界面的设置页和 `glossa.exe set` 命令改的是同一份文件。

## 设置项

| 键 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `model_file` | 字符串 | 同级 `models` | GGUF 模型文件，或只含一个 GGUF 的目录。命令行修改时必须是已存在的 `.gguf`；目录里有多个 GGUF 会报错，要求直接指定文件 |
| `model_config_dir` | 字符串 | 同级 `models\modelConfig` | 传给 mistral.rs 的模型配置目录。目录不存在会创建；为空时用 GGUF 内嵌的配置、tokenizer 和聊天模板；目录里有外部资产时优先用外部资产 |
| `model_runtime` | 字符串 | `auto` | `auto` 先试 GPU，初始化失败回退 CPU；`cpu` 强制 CPU；`gpu` 强制 GPU，失败直接报错 |
| `tts_engine` | 字符串 | `windows` | 朗读方案：`windows` 用 Windows 自带 SAPI 5；`model` 用 sherpa-onnx 加载 Kokoro-82M |
| `tts_model_dir` | 字符串 | 同级 `tts` | Kokoro 模型文件所在文件夹。目录里需有 `model.onnx` 或 `model.int8.onnx`、`voices.bin`、`tokens.txt`、`lexicon-us-en.txt`、`lexicon-zh.txt` |
| `translate_shortcut` | 字符串 | `ctrl+alt+q` | 打开翻译窗口的全局快捷键。需要至少一个修饰键，或为 `F1`–`F24` |
| `auto_start` | 布尔值 | `false` | 开机自启；登录 Windows 后自动启动 Glossa |
| `config_file` | 字符串 | 同级 `glossaConfig.toml` | 切换配置文件位置；切换时当前设置一起写到新位置 |

## 示例

```toml
model_config_dir = 'D:\Tools\Glossa\models\modelConfig'
model_file = 'D:\Tools\Glossa\models\Hy-MT3-1.8B-Q8_0.gguf'
model_runtime = "auto"
tts_engine = "model"
tts_model_dir = 'D:\Tools\Glossa\tts'
translate_shortcut = "ctrl+alt+q"
auto_start = false
```

## 发布目录结构

```text
Glossa\
  glossa.exe
  cublas64_13.dll
  cublasLt64_13.dll
  curand64_10.dll
  sherpa-onnx-c-api.dll
  onnxruntime.dll
  glossaConfig.toml
  translatePrompt.txt
  models\
    *.gguf
    modelConfig\
  dictionary\
    openDictionary.sqlite
  tts\
    model.onnx / model.int8.onnx
    voices.bin
    tokens.txt
    lexicon-us-en.txt
    lexicon-zh.txt
    dict\
    date-zh.fst / phone-zh.fst / number-zh.fst
```

5 个 DLL 必须在 `glossa.exe` 同目录，这是 Windows 加载器的要求，不能移到子目录；其余数据文件按用途放在 `models\`、`dictionary\`、`tts\`。离线词典固定读取 `dictionary\openDictionary.sqlite`。

## 改配置文件位置

`config_file` 不是普通字段：它把设置搬到新路径，并在原目录写一个 `config-location.txt` 指针，之后启动都读指针指向的文件。

```powershell
glossa.exe set config_file="D:\cfg\glossaConfig.toml"
```

改回默认位置：

```powershell
glossa.exe set config_file="D:\Tools\Glossa\glossaConfig.toml"
```

回到默认位置时指针文件会被删除。

## 开机自启

`auto_start = true` 时，Glossa 会在当前用户的启动文件夹放置一个 `Glossa.cmd`，登录 Windows 后由它启动当前目录里的 `glossa.exe`：

`%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\Glossa.cmd`

关闭后删除这个脚本。不写注册表，也不写系统目录。移动 Glossa 目录后重新开关一次即可更新脚本里的路径。

```powershell
glossa.exe set auto_start=true
glossa.exe set auto_start=false
```

## 朗读方案

设置页的「朗读方案」和命令行 `tts_engine` 共用同一项设置：

- `windows`（默认）：用 Windows 自带 SAPI 5 朗读，不额外占用磁盘。
- `model`：用 sherpa-onnx 加载 Kokoro-82M，模型文件默认放在 exe 同级的 `tts` 目录，也可用 `tts_model_dir` 指定其它文件夹；`sherpa-onnx-c-api.dll`、`onnxruntime.dll` 仍放在 exe 同目录。

模型文件夹默认就是 `glossa.exe` 同级的 `tts` 目录。需要包含：

```text
model.onnx（或 model.int8.onnx）
voices.bin
tokens.txt
lexicon-us-en.txt
lexicon-zh.txt
```

可选的 `dict/`、`date-zh.fst`、`phone-zh.fst`、`number-zh.fst` 也会在存在时一并使用。英文用美式英语音色，中文按模型版本自动选择中文音色。模型首次加载后常驻内存，切换模型文件夹后下次朗读时重新加载。

模型文件可取自 [sherpa-onnx 的 tts-models 发布页](https://github.com/k2-fsa/sherpa-onnx/releases/tag/tts-models)（`kokoro-multi-lang-v1_1` 或 `kokoro-int8-multi-lang-v1_1`）；GitHub 下载不可用时可用 [ModelScope 上的 int8 镜像](https://www.modelscope.cn/models/iceCream2025/kokoro-multi-lang)。

```powershell
glossa.exe set tts_engine=model
glossa.exe set tts_model_dir="D:\Tools\Glossa\tts"
glossa.exe set tts_engine=windows
```

## 提示词模板

同级的 `translatePrompt.txt` 决定模型的输入格式，必须同时包含 `{target}` 和 `{source}`，两者可重复出现并全部替换。

```text
Translate into {target}. No explanation.

{source}
```

- 文件不存在：使用内置模板。
- 文件存在但缺少占位符：报错，不会静默回退。

## 配置文件读写出错时

| 提示 | 原因 |
| --- | --- |
| `配置文件 … 格式不正确` | TOML 语法错误，或字段类型不对（例如 `model_file = 42`、`model_runtime = "tpu"`、`auto_start = "yes"`、`tts_engine = "cloud"`） |
| `无法读写 …` | 路径没有权限，或指向了不可写的目录 |
| `找不到 glossa.exe 所在目录` | 无法确定程序位置，通常是从异常路径启动 |

配置文件不存在不算错误，会按默认值启动。
