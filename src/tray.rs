use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use eframe::egui;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const MENU_SETTINGS: &str = "keypet.settings";
const MENU_MODE: &str = "keypet.mode";
const MENU_PASSTHROUGH: &str = "keypet.passthrough";
const MENU_VISIBILITY: &str = "keypet.visibility";
const MENU_QUIT: &str = "keypet.quit";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    OpenSettings,
    ToggleSettings,
    ToggleMode,
    ToggleClickThrough,
    ToggleVisibility,
    Quit,
}

pub struct SystemTray {
    _icon: TrayIcon,
    actions: Receiver<TrayAction>,
}

impl SystemTray {
    pub fn new(ctx: &egui::Context) -> Result<Self, String> {
        let menu = Menu::new();
        menu.append_items(&[
            &MenuItem::with_id(MENU_SETTINGS, "打开设置", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(MENU_MODE, "切换透明键盘 / 桌面弹幕", true, None),
            &MenuItem::with_id(MENU_PASSTHROUGH, "切换鼠标穿透（关闭后可拖动）", true, None),
            &MenuItem::with_id(MENU_VISIBILITY, "隐藏 / 显示悬浮层", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(MENU_QUIT, "退出 KeyPet", true, None),
        ])
        .map_err(|error| error.to_string())?;

        let (sender, actions) = mpsc::channel();
        let sender = Arc::new(Mutex::new(sender));

        let icon_sender = Arc::clone(&sender);
        let icon_ctx = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                send_action(&icon_sender, TrayAction::ToggleSettings);
                icon_ctx.request_repaint();
            }
        }));

        let menu_sender = sender;
        let menu_ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let Some(action) = menu_action(event.id.0.as_str()) else {
                return;
            };
            send_action(&menu_sender, action);
            menu_ctx.request_repaint();
        })));

        let icon = Icon::from_rgba(
            crate::icon::rgba_icon(),
            crate::icon::SIZE,
            crate::icon::SIZE,
        )
        .map_err(|error| error.to_string())?;
        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon(icon)
            .with_guid(0x4b45_5950_4554_3236_0000_0000_0000_0001)
            .with_tooltip("KeyPet 透明键盘 | 左键设置，右键菜单")
            .with_menu_on_left_click(false)
            .build()
            .map_err(|error| error.to_string())?;

        Ok(Self {
            _icon: tray_icon,
            actions,
        })
    }

    pub fn drain_actions(&self) -> Vec<TrayAction> {
        self.actions.try_iter().collect()
    }
}

fn send_action(sender: &Mutex<Sender<TrayAction>>, action: TrayAction) {
    if let Ok(sender) = sender.lock() {
        let _ = sender.send(action);
    }
}

fn menu_action(id: &str) -> Option<TrayAction> {
    match id {
        MENU_SETTINGS => Some(TrayAction::OpenSettings),
        MENU_MODE => Some(TrayAction::ToggleMode),
        MENU_PASSTHROUGH => Some(TrayAction::ToggleClickThrough),
        MENU_VISIBILITY => Some(TrayAction::ToggleVisibility),
        MENU_QUIT => Some(TrayAction::Quit),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_menu_ids_map_to_actions() {
        assert_eq!(menu_action(MENU_SETTINGS), Some(TrayAction::OpenSettings));
        assert_eq!(menu_action(MENU_MODE), Some(TrayAction::ToggleMode));
        assert_eq!(
            menu_action(MENU_PASSTHROUGH),
            Some(TrayAction::ToggleClickThrough)
        );
        assert_eq!(
            menu_action(MENU_VISIBILITY),
            Some(TrayAction::ToggleVisibility)
        );
        assert_eq!(menu_action(MENU_QUIT), Some(TrayAction::Quit));
        assert_eq!(menu_action("keypet.unknown"), None);
    }
}
