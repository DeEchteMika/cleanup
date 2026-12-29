//! De app bijwerken vanuit de openbare repo met installers.
//! De updater installeert alleen iets wat met onze eigen sleutel is ondertekend.

use crate::judge::{Reason, reason};
use serde::Serialize;
use std::{sync::Mutex, time::Duration};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

/// De gevonden update, tot je op "Nu bijwerken" klikt.
#[derive(Default)]
pub struct Pending(Mutex<Option<Update>>);

#[derive(Serialize)]
pub struct Newer {
    version: String,
    notes: Option<String>,
}

pub async fn find(app: &AppHandle) -> Result<Option<Newer>, Reason> {
    let failed = |error: tauri_plugin_updater::Error| reason("findUpdate", error.to_string());
    // Zoeken mag niet eindeloos duren; het downloaden zelf wel even.
    let updater = app.updater_builder().timeout(Duration::from_secs(20)).build().map_err(failed)?;
    let mut update = updater.check().await.map_err(failed)?;
    if let Some(update) = &mut update {
        update.timeout = Some(Duration::from_secs(600));
    }
    let newer = update.as_ref().map(|update| Newer { version: update.version.clone(), notes: update.body.clone() });
    *app.state::<Pending>().0.lock().unwrap() = update;
    Ok(newer)
}

/// Haalt de update op en start de installer. Die sluit de app en opent daarna de nieuwe versie.
pub async fn install(app: &AppHandle) -> Result<(), Reason> {
    let update = app.state::<Pending>().0.lock().unwrap().clone();
    let Some(update) = update else { return Ok(()) };
    let mut received = 0;
    let mut shown = 0;
    update
        .download_and_install(
            |chunk, total| {
                received += chunk as u64;
                let percent = total.map_or(0, |total| received * 100 / total.max(1)).min(100);
                if percent != shown {
                    shown = percent;
                    let _ = app.emit("update-progress", percent);
                }
            },
            || {},
        )
        .await
        .map_err(|error| reason("installUpdate", error.to_string()))
}
