//! The tray icon: a left click opens the converter; the menu has the window, the ring on or off, the
//! settings and «Quit». The words follow the interface language ([`relabel`]).

use tauri::{
    AppHandle, Manager, Runtime, Wry,
    image::Image,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
};

use crate::i18n::t;
use crate::settings::Store;

const TRAY_ID: &str = "luxmorph";
const TRAY_PNG: &[u8] = include_bytes!("../icons/tray.png");

/// The menu's items, kept to rename them when the language changes.
pub struct TrayItems {
    items: Vec<(&'static str, MenuItem<Wry>)>,
    ring: CheckMenuItem<Wry>,
}

/// Each item's id and its words.
fn label(id: &str) -> &'static str {
    match id {
        "open" => t("Открыть конвертер", "Open the converter"),
        "ring" => t("Круг у курсора", "Ring at the cursor"),
        "settings" => t("Настройки", "Settings"),
        "quit" => t("Выход", "Quit"),
        _ => "",
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let mut items = Vec::new();
    let mut item = |id: &'static str| -> tauri::Result<MenuItem<Wry>> {
        let it = MenuItem::with_id(app, id, label(id), true, None::<&str>)?;
        items.push((id, it.clone()));
        Ok(it)
    };
    let (open, settings, quit) = (item("open")?, item("settings")?, item("quit")?);
    let on = app.state::<Store>().get().ring;
    let ring = CheckMenuItem::with_id(app, "ring", label("ring"), true, on, None::<&str>)?;
    let line1 = PredefinedMenuItem::separator(app)?;
    let line2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &ring, &line1, &settings, &line2, &quit])?;
    app.manage(TrayItems { items, ring });

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("LuxMorph")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(on_menu_event)
        .on_tray_icon_event(on_tray_icon_event);
    match Image::from_bytes(TRAY_PNG) {
        Ok(icon) => builder = builder.icon(icon),
        Err(err) => {
            log::warn!("tray icon: {err}");
            if let Some(icon) = app.default_window_icon() {
                builder = builder.icon(icon.clone());
            }
        }
    }
    builder.build(app)?;
    Ok(())
}

/// The language changed: new words for every item.
pub fn relabel<R: Runtime>(app: &AppHandle<R>) {
    if let Some(items) = app.try_state::<TrayItems>() {
        for (id, item) in &items.items {
            let _ = item.set_text(label(id));
        }
        let _ = items.ring.set_text(label("ring"));
    }
}

/// The ring was switched elsewhere (the window): the tick follows.
pub fn set_ring<R: Runtime>(app: &AppHandle<R>, on: bool) {
    if let Some(items) = app.try_state::<TrayItems>() {
        let _ = items.ring.set_checked(on);
    }
}

fn on_tray_icon_event(tray: &TrayIcon, event: TrayIconEvent) {
    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
        crate::open_main(tray.app_handle(), Vec::new());
    }
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        "open" => crate::open_main(app, Vec::new()),
        "settings" => crate::open_settings(app),
        "ring" => {
            let on = !app.state::<Store>().get().ring;
            if let Err(err) = crate::change(app, &serde_json::json!({ "ring": on })) {
                log::warn!("cannot switch the ring: {err}");
            }
        }
        "quit" => {
            log::info!("quit from the tray");
            app.exit(0);
        }
        other => log::debug!("unknown tray item {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, set};

    #[test]
    fn every_item_speaks_both_languages() {
        let _turn = crate::testing::serial();
        let ids = ["open", "ring", "settings", "quit"];
        set(Lang::Ru);
        let ru: Vec<&str> = ids.iter().map(|id| label(id)).collect();
        set(Lang::En);
        let en: Vec<&str> = ids.iter().map(|id| label(id)).collect();
        for (i, id) in ids.iter().enumerate() {
            assert!(!ru[i].is_empty() && !en[i].is_empty(), "{id}");
            assert_ne!(ru[i], en[i], "{id}");
        }
        assert_eq!(label("nope"), "");
        assert!(Image::from_bytes(TRAY_PNG).is_ok(), "the tray icon decodes");
    }
}
