use anyhow::{Context, Result};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::platform::app_icon::load_rgba;

/// Actions déclenchées depuis l'icône de la zone de notification Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    OpenWindow,
    ShowUpcoming,
    AddEvent,
    ToggleNotifications,
    Quit,
}

/// Gère l'icône System Tray et son menu contextuel.
pub struct SystemTray {
    _tray_icon: TrayIcon,
    open_id: MenuId,
    upcoming_id: MenuId,
    add_event_id: MenuId,
    toggle_notifications_id: MenuId,
    toggle_notifications_item: MenuItem,
    quit_id: MenuId,
}

impl SystemTray {
    /// Crée l'icône dans la zone de notification Windows avec son menu contextuel.
    pub fn new(notifications_enabled: bool) -> Result<Self> {
        let open_item = MenuItem::new("Ouvrir StreamAlert", true, None);
        let upcoming_item = MenuItem::new("Afficher les prochains événements", true, None);
        let add_event_item = MenuItem::new("Ajouter un événement", true, None);
        let toggle_label = toggle_menu_label(notifications_enabled);
        let toggle_notifications_item = MenuItem::new(toggle_label, true, None);
        let quit_item = MenuItem::new("Quitter", true, None);

        let open_id = open_item.id().clone();
        let upcoming_id = upcoming_item.id().clone();
        let add_event_id = add_event_item.id().clone();
        let toggle_notifications_id = toggle_notifications_item.id().clone();
        let quit_id = quit_item.id().clone();

        let menu = Menu::new();
        menu.append(&open_item)?;
        menu.append(&upcoming_item)?;
        menu.append(&add_event_item)?;
        menu.append(&toggle_notifications_item)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&quit_item)?;

        let icon = build_default_icon()?;
        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("StreamAlert")
            .with_icon(icon)
            .build()
            .context("Impossible de créer l'icône System Tray")?;

        Ok(Self {
            _tray_icon: tray_icon,
            open_id,
            upcoming_id,
            add_event_id,
            toggle_notifications_id,
            toggle_notifications_item,
            quit_id,
        })
    }

    /// Met à jour le libellé de l'action de suspension des notifications.
    pub fn set_notifications_enabled(&self, enabled: bool) {
        self.toggle_notifications_item
            .set_text(toggle_menu_label(enabled));
    }

    /// Lit sans bloquer les événements en attente du menu et de l'icône Tray.
    pub fn poll_actions(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();

        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.open_id {
                actions.push(TrayAction::OpenWindow);
            } else if event.id == self.upcoming_id {
                actions.push(TrayAction::ShowUpcoming);
            } else if event.id == self.add_event_id {
                actions.push(TrayAction::AddEvent);
            } else if event.id == self.toggle_notifications_id {
                actions.push(TrayAction::ToggleNotifications);
            } else if event.id == self.quit_id {
                actions.push(TrayAction::Quit);
            }
        }

        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = event
            {
                actions.push(TrayAction::OpenWindow);
            }
        }

        actions
    }
}

fn toggle_menu_label(notifications_enabled: bool) -> &'static str {
    if notifications_enabled {
        "Suspendre les notifications"
    } else {
        "Reprendre les notifications"
    }
}

/// Construit l'icône 32x32 de la zone de notification à partir de l'image fournie.
fn build_default_icon() -> Result<Icon> {
    const SIZE: u32 = 32;
    let rgba = load_rgba(SIZE)?;
    Icon::from_rgba(rgba, SIZE, SIZE).context("Impossible de construire l'icône RGBA du tray")
}
