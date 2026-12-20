//! Tray icon.
//!
//! With no taskbar button and no title bar, the tray is the only way to quit, so it is
//! not optional furniture.

use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub struct Tray {
    _icon: TrayIcon,
    pin_id: tray_icon::menu::MenuId,
    settings_id: tray_icon::menu::MenuId,
    quit_id: tray_icon::menu::MenuId,
}

/// What the user picked, if anything, since the last poll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    TogglePin,
    OpenSettings,
    Quit,
}

/// A plain generated icon. Shipping a .ico would mean carrying a binary asset for
/// sixteen pixels of rounded rectangle; drawing it is smaller and has no build step.
fn icon() -> Option<Icon> {
    const S: u32 = 32;
    let mut rgba = vec![0u8; (S * S * 4) as usize];
    for y in 0..S {
        for x in 0..S {
            // A notch shape: a wide bar across the top third with rounded lower corners.
            let in_bar = (8..=20).contains(&y) && (3..=28).contains(&x);
            let corner_cut = (y > 17 && !(6..=25).contains(&x))
                && ((x as i32 - 6).pow(2) + (y as i32 - 17).pow(2) > 16)
                && ((x as i32 - 25).pow(2) + (y as i32 - 17).pow(2) > 16);
            let on = in_bar && !corner_cut;
            let i = ((y * S + x) * 4) as usize;
            if on {
                rgba[i] = 0xF2;
                rgba[i + 1] = 0xF2;
                rgba[i + 2] = 0xF5;
                rgba[i + 3] = 0xFF;
            }
        }
    }
    Icon::from_rgba(rgba, S, S).ok()
}

impl Tray {
    pub fn new() -> Option<Self> {
        let menu = Menu::new();
        let pin = MenuItem::new("Keep open", true, None);
        let settings = MenuItem::new("Settings…", true, None);
        let quit = MenuItem::new("Quit Notchify", true, None);
        menu.append(&pin).ok()?;
        menu.append(&settings).ok()?;
        menu.append(&tray_icon::menu::PredefinedMenuItem::separator()).ok()?;
        menu.append(&quit).ok()?;

        let pin_id = pin.id().clone();
        let settings_id = settings.id().clone();
        let quit_id = quit.id().clone();

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Notchify")
            .with_icon(icon()?)
            .build()
            .ok()?;

        Some(Self { _icon: tray, pin_id, settings_id, quit_id })
    }

    /// Non-blocking: returns whatever menu event is waiting, if any.
    pub fn poll(&self) -> Option<TrayAction> {
        let event = MenuEvent::receiver().try_recv().ok()?;
        if event.id == self.quit_id {
            Some(TrayAction::Quit)
        } else if event.id == self.pin_id {
            Some(TrayAction::TogglePin)
        } else if event.id == self.settings_id {
            Some(TrayAction::OpenSettings)
        } else {
            None
        }
    }
}
