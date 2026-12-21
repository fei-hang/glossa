//! 开机自启：在用户启动文件夹放置一个 `Glossa.cmd` 启动脚本。
//!
//! 不写注册表，也不写系统目录；脚本只负责启动当前 `glossa.exe`，关闭自启时删除。

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const LAUNCHER_FILE_NAME: &str = "Glossa.cmd";

/// 开机自启失败的原因。
#[derive(Debug)]
pub enum AutostartError {
    /// 找不到当前用户的启动文件夹。
    MissingStartupDir,
    /// 找不到当前 exe 的路径。
    Exe { source: io::Error },
    /// 读写启动脚本失败。
    Io { path: PathBuf, source: io::Error },
}

impl fmt::Display for AutostartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingStartupDir => f.write_str("找不到当前用户的启动文件夹（APPDATA 未设置）"),
            Self::Exe { source } => write!(f, "找不到 glossa.exe 的路径：{source}"),
            Self::Io { path, source } => write!(f, "无法读写 {}：{source}", path.display()),
        }
    }
}

impl std::error::Error for AutostartError {}

/// 当前用户的启动文件夹：`%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup`。
pub fn startup_dir() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    if appdata.is_empty() {
        return None;
    }
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup"),
    )
}

/// 启动文件夹里的脚本路径。
pub(crate) fn launcher_path(startup_dir: &Path) -> PathBuf {
    startup_dir.join(LAUNCHER_FILE_NAME)
}

/// 启动文件夹里是否已经有 Glossa 的启动脚本。
pub fn is_enabled_in(startup_dir: &Path) -> bool {
    launcher_path(startup_dir).exists()
}

/// 在指定启动文件夹里写入启动脚本，指向 `exe`。
pub fn enable_in(startup_dir: &Path, exe: &Path) -> Result<(), AutostartError> {
    fs::create_dir_all(startup_dir).map_err(|source| AutostartError::Io {
        path: startup_dir.to_path_buf(),
        source,
    })?;
    let path = launcher_path(startup_dir);
    write_atomic(&path, launcher_script(exe).as_bytes())
}

/// 删除指定启动文件夹里的启动脚本；脚本不存在也算成功。
pub fn disable_in(startup_dir: &Path) -> Result<(), AutostartError> {
    let path = launcher_path(startup_dir);
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(AutostartError::Io { path, source }),
    }
}

/// 按开关状态写入或删除当前 exe 的启动脚本。
pub fn set_enabled(enabled: bool) -> Result<(), AutostartError> {
    if enabled {
        let dir = startup_dir().ok_or(AutostartError::MissingStartupDir)?;
        let exe = std::env::current_exe().map_err(|source| AutostartError::Exe { source })?;
        enable_in(&dir, &exe)
    } else {
        match startup_dir() {
            Some(dir) => disable_in(&dir),
            None => Ok(()),
        }
    }
}

/// 生成启动脚本：切到 UTF-8 代码页以支持中文路径，再用 `start` 启动 exe。
fn launcher_script(exe: &Path) -> String {
    let exe = escape_batch(&exe.display().to_string());
    let dir = exe.rsplit_once('\\').map_or("", |(dir, _)| dir);
    format!("@echo off\r\nchcp 65001 >nul\r\nstart \"\" /D \"{dir}\" \"{exe}\"\r\n")
}

/// 批处理里 `%` 会展开环境变量，路径中的 `%` 要写成 `%%`。
fn escape_batch(path: &str) -> String {
    path.replace('%', "%%")
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), AutostartError> {
    let tmp = path.with_extension("cmd.tmp");
    fs::write(&tmp, bytes).map_err(|source| AutostartError::Io {
        path: tmp.clone(),
        source,
    })?;
    fs::rename(&tmp, path).map_err(|source| {
        let _ = fs::remove_file(&tmp);
        AutostartError::Io {
            path: path.to_path_buf(),
            source,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn launcher_quotes_paths_and_escapes_percent() {
        let script = launcher_script(Path::new(r"C:\Program Files\Glossa\glossa.exe"));
        assert!(script.contains("@echo off\r\n"), "{script}");
        assert!(script.contains("chcp 65001 >nul\r\n"), "{script}");
        assert!(
            script.contains(
                r#"start "" /D "C:\Program Files\Glossa" "C:\Program Files\Glossa\glossa.exe""#
            ),
            "{script}"
        );
        let escaped = launcher_script(Path::new(r"C:\100%\Glossa\glossa.exe"));
        assert!(
            escaped.contains(r#""C:\100%%\Glossa\glossa.exe""#),
            "{escaped}"
        );
    }

    #[test]
    fn enable_writes_the_launcher_and_disable_removes_it() {
        let dir = TempDir::new("autostart");
        let startup = dir.path().join("Startup");
        let exe = dir.path().join("Glossa").join("glossa.exe");

        assert!(!is_enabled_in(&startup));
        enable_in(&startup, &exe).expect("enable");
        assert!(is_enabled_in(&startup));
        let script = fs::read_to_string(launcher_path(&startup)).expect("read launcher");
        assert!(script.contains(&exe.display().to_string()), "{script}");

        disable_in(&startup).expect("disable");
        assert!(!is_enabled_in(&startup));
        disable_in(&startup).expect("disable is idempotent");
    }
}
