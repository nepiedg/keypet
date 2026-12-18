#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod icon;
mod input;
mod keys;
mod overlay;
mod settings;
mod tray;

use std::sync::Arc;

use app::{AppConfig, KeyPetApp, WINDOW_TITLE};
use settings::{DisplayMode, Settings};

fn main() -> eframe::Result<()> {
    let (settings, demo, open_settings) = match parse_args() {
        Ok(value) => value,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };

    let initial_size = if open_settings {
        Settings::settings_window_size()
    } else {
        settings.window_size()
    };
    let passthrough = !open_settings && settings.click_through;
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_title(WINDOW_TITLE)
        .with_inner_size(initial_size)
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_icon(Arc::new(icon::egui_icon()))
        .with_mouse_passthrough(passthrough);

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    let config = AppConfig {
        settings,
        demo,
        open_settings,
    };
    eframe::run_native(
        WINDOW_TITLE,
        options,
        Box::new(move |cc| Ok(Box::new(KeyPetApp::new(cc, config)))),
    )
}

fn parse_args() -> Result<(Settings, bool, bool), String> {
    let mut settings = Settings::load();
    let mut demo = false;
    let mut open_settings = false;

    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--demo" => demo = true,
            "--settings" => open_settings = true,
            "--unlocked" => settings.click_through = false,
            "--keyboard" | "--pet" => settings.mode = DisplayMode::Keyboard,
            "--bar" => settings.mode = DisplayMode::Bar,
            "-h" | "--help" => {
                return Err("KeyPet - 透明悬浮键盘 / 桌面弹幕\n\n\
                     用法: keypet [--keyboard|--bar] [--demo] [--settings] [--unlocked]\n\n\
                     选项:\n\
                       --keyboard   透明键盘模式（默认，仅显示 60% 小键盘）\n\
                       --bar        桌面弹幕模式（一行显示最近按键，自动隐藏）\n\
                       --settings   启动后直接打开设置\n\
                       --demo       循环演示打字动画（不读取真实键盘）\n\
                       --unlocked   启动时允许鼠标操作（可拖动/点击）\n\
                       -h, --help   显示帮助\n\n\
                     全局快捷键（鼠标穿透时也可用）:\n\
                       Ctrl+Alt+S   打开/关闭设置\n\
                       Ctrl+Alt+B   切换 透明键盘 / 桌面弹幕\n\
                       Ctrl+Alt+L   切换 鼠标穿透 / 可拖动\n\
                       Ctrl+Alt+H   隐藏 / 显示悬浮层\n\
                       Ctrl+Alt+方向键  微调位置\n\
                       Ctrl+Alt+Q   退出\n\n\
                     当前版本面向 Windows 10/11。"
                    .to_owned());
            }
            other => return Err(format!("Unknown argument: {other}\nUse --help for usage.")),
        }
    }

    settings = settings.sanitized();
    Ok((settings, demo, open_settings))
}
