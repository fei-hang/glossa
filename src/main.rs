//! Glossa：用本地模型做翻译和词典查询的 Windows 桌面程序。

#![forbid(unsafe_code)]
// 发布和调试的 exe 都按 Windows GUI 程序启动，双击时不弹命令行黑窗口；测试仍走控制台。
#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

mod app;
mod autostart;
mod cli;
mod dictionary;
mod icon;
mod model;
mod settings;
mod shortcut;
mod speech;
mod tray;
mod ui;

#[cfg(test)]
mod test_support;

use rune::{App, AppSpec, Titlebar, WindowOptions};

/// 任务栏与窗口切换器里显示的名字。
const WINDOW_TITLE: &str = "Glossa 翻译";
/// Windows 任务栏分组用的 AppUserModelID。
const APP_USER_MODEL_ID: &str = "dev.glossa.glossa";
/// 界面字体：英文用 Segoe UI，中文回退到微软雅黑 UI，最后回退到内置 Inter。
const UI_FAMILIES: (&str, &str) = (
    "\"Segoe UI\", \"Microsoft YaHei UI\", Inter",
    "ui-monospace",
);

fn main() -> std::process::ExitCode {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if cli::should_handle(&args) {
        return std::process::ExitCode::from(cli::run(&args));
    }
    run_gui();
    std::process::ExitCode::SUCCESS
}

fn run_gui() {
    rune::set_app_id(APP_USER_MODEL_ID);
    // 同一用户只保留一个 Glossa 进程；再次启动时由已有实例接管并恢复窗口。
    if !rune::single_instance(APP_USER_MODEL_ID) {
        return;
    }
    // 任务栏、Alt+Tab 和标题栏使用 exe 里嵌入的图标资源。
    rune::set_app_icon_resource(icon::ICON_RESOURCE_ID);
    let spec = AppSpec::<app::State> {
        families: UI_FAMILIES,
        ..AppSpec::new(
            WINDOW_TITLE,
            (760.0, 450.0),
            || app::State::load(None),
            ui::view,
        )
    };
    let app = App::new(spec)
        .titlebar(Titlebar::new(ui::theme::TITLEBAR_HEIGHT))
        .window_options(WindowOptions::default().min_size((680.0, 420.0)))
        .on_key_capture(app::on_key_capture)
        .keep_running();
    let handle = app.handle();
    let _tray = match tray::install(handle.clone()) {
        Ok(tray) => Some(tray),
        Err(error) => {
            eprintln!("Glossa: 托盘图标创建失败：{error}");
            None
        }
    };
    let ready_handle = handle.clone();
    app.init(move || app::State::load(Some(handle.clone())))
        .on_ready(move |_| {
            let handle = ready_handle.clone();
            handle.update(|state, tx| {
                state.register_hotkey();
                state.preload_model();
                tx.instant();
            });
        })
        .run();
}
