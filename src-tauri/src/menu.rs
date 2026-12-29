//! De menubalk van Windows zelf. Het thema regelen we hier; de rest gaat als melding naar het venster.

use crate::store::Store;
use tauri::{
    AppHandle, Emitter, Manager, Theme,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
};

const THEMES: [(&str, &str); 3] = [("", "Same as Windows"), ("light", "Light"), ("dark", "Dark")];

pub fn add(app: &AppHandle) -> tauri::Result<()> {
    // Na de tab staat de sneltoets. Het venster vangt die zelf op.
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let line = || PredefinedMenuItem::separator(app);
    let now = app.state::<Store>().theme();
    let themes = THEMES
        .iter()
        .map(|(id, text)| CheckMenuItem::with_id(app, format!("theme-{id}"), text, true, *id == now, None::<&str>))
        .collect::<tauri::Result<Vec<_>>>()?;
    let menu = Menu::with_items(
        app,
        &[
            &Submenu::with_items(app, "&File", true, &[&item("scan", "&Scan\tF5")?, &item("quick", "&Quick clean…")?, &item("add", "&Add folder…")?, &line()?, &item("empty", "&Empty Recycle Bin…")?, &line()?, &item("quit", "E&xit\tAlt+F4")?])?,
            &Submenu::with_items(
                app,
                "F&older",
                true,
                &[
                    &item("open", "&Show folder\tEnter")?,
                    &item("keep", "Always &keep on/off")?,
                    &line()?,
                    &item("clear", "&Clear selection\tEsc")?,
                    &item("trash", "&Remove…\tDel")?,
                ],
            )?,
            &Submenu::with_items(app, "&View", true, &[&themes[0], &themes[1], &themes[2], &line()?, &item("overview", "&Overview")?, &item("log", "Lo&g")?])?,
            &Submenu::with_items(app, "&Help", true, &[&item("update", "Check for &updates")?, &item("about", "&About CleanUp")?])?,
        ],
    )?;
    app.set_menu(menu)?;
    set_theme(app, &now);
    app.on_menu_event(move |app, event| {
        let id = event.id().0.as_str();
        if let Some(theme) = id.strip_prefix("theme-") {
            for item in &themes {
                let _ = item.set_checked(item.id().0 == id);
            }
            set_theme(app, theme);
            let _ = app.state::<Store>().save_theme(theme);
        } else if id == "quit" {
            // Net als het kruisje: tijdens het verplaatsen gaat het venster niet dicht.
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.close();
            }
        } else {
            let _ = app.emit("menu", id);
        }
    });
    Ok(())
}

fn set_theme(app: &AppHandle, theme: &str) {
    app.set_theme(match theme {
        "light" => Some(Theme::Light),
        "dark" => Some(Theme::Dark),
        _ => None,
    });
}
