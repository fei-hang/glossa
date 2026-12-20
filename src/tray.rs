//! 托盘图标：主窗口关闭到后台后，从这里重新打开或真正退出。

use rune::{AppHandle, Tray, TrayError, TrayEvent, TrayIcon, TrayItem, TraySpec};

use crate::app::State;
use crate::icon;

const TRAY_ID: &str = "dev.glossa.glossa";

/// 创建托盘图标。主窗口关闭后程序留在后台，靠它恢复或退出。
pub fn install(app: AppHandle<State>) -> Result<Tray, TrayError> {
    let spec = TraySpec::new(
        TRAY_ID,
        "Glossa 翻译",
        TrayIcon::rgba(icon::SIZE, icon::SIZE, icon::rgba(icon::SIZE)),
    )
    .tooltip("Glossa 翻译")
    .menu(vec![
        TrayItem::action("open", "打开主窗口"),
        TrayItem::Separator,
        TrayItem::action("quit", "退出 Glossa"),
    ]);
    Tray::new(spec, move |event| match event {
        TrayEvent::Activate { token } => match token {
            Some(token) => app.activate(token),
            None => app.open(),
        },
        TrayEvent::Menu(id) if id == "open" => app.open(),
        TrayEvent::Menu(id) if id == "quit" => app.quit(),
        _ => {}
    })
}
