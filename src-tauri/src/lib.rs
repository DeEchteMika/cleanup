mod facts;
mod judge;
mod names;
mod remove;
mod saves;
mod scan;
mod store;
mod update;

use judge::{Area, Reason, reason};
use names::normal;
use remove::{Logged, MANY_BYTES, MANY_FOLDERS, Outcome};
use scan::{Found, Report};
use std::{collections::HashSet, path::PathBuf, sync::{Mutex, atomic::{AtomicBool, Ordering}}};
use store::Store;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_opener::OpenerExt;

/// De laatste uitslag. Het venster kan alleen iets doen met mappen die hierin staan.
#[derive(Default)]
struct Last {
    report: Report,
    /// Mappen die je bekeken hebt. Bij twijfel is dat verplicht voor je iets kunt weggooien.
    opened: HashSet<PathBuf>,
}

type Shared<'a> = State<'a, Mutex<Last>>;

/// Eén ding tegelijk: niet scannen terwijl er iets naar de prullenbak gaat.
#[derive(Default)]
struct Busy(tauri::async_runtime::Mutex<()>);

/// Er wordt nu iets verplaatst. Dan kan het venster niet dicht.
#[derive(Default)]
struct Moving(AtomicBool);

fn busy<E>(_: E) -> Reason {
    reason("busy", "")
}

async fn work<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> Result<T, Reason> {
    tauri::async_runtime::spawn_blocking(job).await.map_err(|_| reason("failed", ""))
}

#[tauri::command]
async fn start_scan(app: AppHandle, lock: State<'_, Busy>, areas: Vec<Area>) -> Result<Report, Reason> {
    let _busy = lock.0.try_lock().map_err(busy)?;
    let window = app.clone();
    let report = work(move || -> Result<Report, Reason> {
        let kept = window.state::<Store>().kept().map_err(|_| reason("keepUnreadable", ""))?;
        Ok(scan::scan(&areas, &kept, |done, total| {
            let _ = window.emit("progress", (done, total));
        }))
    })
    .await??;
    *app.state::<Mutex<Last>>().lock().unwrap() = Last { report: report.clone(), opened: HashSet::new() };
    Ok(report)
}

#[tauri::command]
fn open_folder(app: AppHandle, last: Shared, path: PathBuf) -> Result<(), Reason> {
    let mut last = last.lock().unwrap();
    if !last.report.found.iter().any(|f| f.path == path) {
        return Err(reason("notListed", ""));
    }
    app.opener().reveal_item_in_dir(&path).map_err(|_| reason("missing", ""))?;
    last.opened.insert(path);
    Ok(())
}

#[tauri::command]
async fn set_kept(app: AppHandle, lock: State<'_, Busy>, path: PathBuf, keep: bool) -> Result<(), Reason> {
    let _busy = lock.0.try_lock().map_err(busy)?;
    let last = app.state::<Mutex<Last>>();
    let mut last = last.lock().unwrap();
    let found = last.report.found.iter_mut().find(|f| f.path == path).ok_or(reason("notListed", ""))?;
    let store = app.state::<Store>();
    let mut kept = store.kept().map_err(|_| reason("keepUnreadable", ""))?;
    let name = normal(&path.to_string_lossy());
    kept.retain(|k| *k != name);
    if keep {
        kept.push(name);
    }
    store.save_kept(&kept).map_err(|_| reason("noSave", ""))?;
    found.kept = keep;
    Ok(())
}

/// `reviewed`: je hebt bij een grote opruiming aangevinkt dat je de lijst bekeken hebt.
#[tauri::command]
async fn trash_folders(app: AppHandle, lock: State<'_, Busy>, paths: Vec<PathBuf>, reviewed: bool) -> Result<Vec<Outcome>, Reason> {
    let _busy = lock.0.try_lock().map_err(busy)?;
    let mut chosen: Vec<(Found, bool)> = Vec::new();
    {
        let last = app.state::<Mutex<Last>>();
        let last = last.lock().unwrap();
        for path in paths {
            let found = last.report.found.iter().find(|f| f.path == path).ok_or(reason("notListed", ""))?;
            if !chosen.iter().any(|(f, _)| f.path == path) {
                chosen.push((found.clone(), last.opened.contains(&path)));
            }
        }
    }
    let bytes: u64 = chosen.iter().filter_map(|(f, _)| f.bytes).sum();
    if !reviewed && (chosen.len() > MANY_FOLDERS || bytes > MANY_BYTES) {
        return Err(reason("notReviewed", ""));
    }
    let window = app.clone();
    let moving = &app.state::<Moving>().0;
    moving.store(true, Ordering::SeqCst);
    let outcomes = work(move || {
        remove::to_bin(&chosen, &window.state::<Store>(), |done, total| {
            let _ = window.emit("trashing", (done, total));
        })
    })
    .await;
    moving.store(false, Ordering::SeqCst);
    let outcomes = outcomes?;
    let last = app.state::<Mutex<Last>>();
    last.lock().unwrap().report.found.retain(|f| !outcomes.iter().any(|o| o.refused.is_none() && o.path == f.path));
    Ok(outcomes)
}

#[tauri::command]
async fn get_log(app: AppHandle) -> Result<Vec<Logged>, Reason> {
    work(move || remove::log(&app.state::<Store>())).await?
}

#[tauri::command]
async fn restore(app: AppHandle, lock: State<'_, Busy>, id: u64) -> Result<(), Reason> {
    let _busy = lock.0.try_lock().map_err(busy)?;
    let moving = &app.state::<Moving>().0;
    moving.store(true, Ordering::SeqCst);
    let window = app.clone();
    let result = work(move || remove::restore(&window.state::<Store>(), id)).await;
    moving.store(false, Ordering::SeqCst);
    result?
}

#[tauri::command]
async fn find_update(app: AppHandle) -> Result<Option<update::Newer>, Reason> {
    update::find(&app).await
}

/// Houdt het slot vast: de installer sluit de app, en dat mag niet tijdens het weggooien.
#[tauri::command]
async fn install_update(app: AppHandle, lock: State<'_, Busy>) -> Result<(), Reason> {
    let _busy = lock.0.try_lock().map_err(busy)?;
    update::install(&app).await
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::Pending::default())
        .setup(|app| {
            // Met CLEANUP_DATA kun je testen zonder je eigen logboek te raken.
            let folder = std::env::var_os("CLEANUP_DATA").map(PathBuf::from).map_or_else(|| app.path().app_data_dir(), Ok)?;
            app.manage(Store { folder });
            Ok(())
        })
        .manage(Mutex::new(Last::default()))
        .manage(Busy::default())
        .manage(Moving::default())
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.state::<Moving>().0.load(Ordering::SeqCst)
            {
                api.prevent_close();
                let _ = window.emit("wait", ());
            }
        })
        .invoke_handler(tauri::generate_handler![start_scan, open_folder, set_kept, trash_folders, get_log, restore, find_update, install_update])
        .run(tauri::generate_context!())
        .expect("CleanUp kon niet starten");
}
