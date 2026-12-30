mod caches;
mod custom;
mod elevate;
mod facts;
mod families;
mod icon;
mod judge;
mod menu;
mod names;
mod remove;
mod saves;
mod scan;
mod store;
mod update;

use judge::{Area, Label, Reason, reason};
use names::normal;
use remove::{Logged, MANY_BYTES, MANY_FOLDERS, Emptied, Outcome, Seen, Waiting};
use scan::{Found, Report};
use std::{path::PathBuf, sync::{Mutex, atomic::{AtomicBool, Ordering}}};
use store::Store;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use windows::{
    Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_SETFOREGROUND, MessageBoxW},
    core::{HSTRING, w},
};

/// De laatste uitslag. Het venster kan alleen iets doen met mappen die hierin staan.
type Last = Mutex<Report>;

/// Eén ding tegelijk: niet scannen terwijl er iets naar de prullenbak gaat.
#[derive(Default)]
struct Busy(tauri::async_runtime::Mutex<()>);

/// Wat het venster laatst van de prullenbak liet zien. Alleen dat mag definitief weg.
#[derive(Default)]
struct Shown(Mutex<Vec<Seen>>);

/// Er wordt nu iets verplaatst. Dan kan het venster niet dicht.
#[derive(Default)]
struct Moving(AtomicBool);

fn busy<E>(_: E) -> Reason {
    reason("busy", "")
}

/// Ons venster, zodat een vraag van Windows ervoor komt te staan.
fn handle(window: &WebviewWindow) -> isize {
    window.hwnd().map_or(0, |h| h.0 as isize)
}

async fn work<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> Result<T, Reason> {
    tauri::async_runtime::spawn_blocking(job).await.map_err(|_| reason("failed", ""))
}

#[tauri::command]
async fn start_scan(app: AppHandle, lock: State<'_, Busy>, areas: Vec<Area>, folders: Vec<PathBuf>) -> Result<Report, Reason> {
    let _busy = lock.0.try_lock().map_err(busy)?;
    let window = app.clone();
    let report = work(move || -> Result<Report, Reason> {
        let kept = window.state::<Store>().kept().map_err(|_| reason("keepUnreadable", window.state::<Store>().place("keep.json")))?;
        // Alleen schijven, en mappen die via "Add folder" in de lijst zijn gekomen.
        let known = window.state::<Store>().folders().map_err(|_| reason("foldersUnreadable", ""))?;
        let folders: Vec<PathBuf> = known.into_iter().chain(custom::drives()).filter(|f| folders.contains(f)).collect();
        Ok(scan::scan(&areas, &folders, &kept, |done, total| {
            let _ = window.emit("progress", (done, total));
        }))
    })
    .await??;
    *app.state::<Last>().lock().unwrap() = report.clone();
    remember(&app);
    Ok(report)
}

/// Bewaart de uitslag voor de volgende keer openen. Lukt dat niet, dan is dat niet erg.
/// Op de achtergrond, want een klik hoort hier niet op te wachten.
fn remember(app: &AppHandle) {
    static WRITING: Mutex<()> = Mutex::new(());
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        // Eén tegelijk, en pas daarna kijken: zo wint altijd de nieuwste stand.
        let _one = WRITING.lock();
        let report = app.state::<Last>().lock().unwrap().clone();
        let _ = app.state::<Store>().save_last(remove::now(), &report);
    });
}

#[tauri::command]
fn last_report(app: AppHandle) -> serde_json::Value {
    app.state::<Store>().last()
}

#[tauri::command]
fn open_folder(app: AppHandle, last: State<Last>, path: PathBuf) -> Result<(), Reason> {
    if !last.lock().unwrap().found.iter().any(|f| f.path == path) {
        return Err(reason("notListed", ""));
    }
    app.opener().reveal_item_in_dir(&path).map_err(|_| reason("missing", ""))
}

#[tauri::command]
async fn set_kept(app: AppHandle, lock: State<'_, Busy>, path: PathBuf, keep: bool) -> Result<(), Reason> {
    let _busy = lock.0.try_lock().map_err(busy)?;
    change_kept(&app, path, keep)?;
    remember(&app);
    Ok(())
}

fn change_kept(app: &AppHandle, path: PathBuf, keep: bool) -> Result<(), Reason> {
    let last = app.state::<Last>();
    let mut last = last.lock().unwrap();
    let found = last.found.iter_mut().find(|f| f.path == path).ok_or(reason("notListed", ""))?;
    let store = app.state::<Store>();
    let mut kept = store.kept().map_err(|_| reason("keepUnreadable", store.place("keep.json")))?;
    let name = normal(&path.to_string_lossy());
    kept.retain(|k| *k != name);
    if keep {
        kept.push(name);
    }
    store.save_kept(&kept).map_err(|_| reason("noSave", ""))?;
    found.kept = keep;
    Ok(())
}

#[tauri::command]
fn get_folders(app: AppHandle) -> Result<Vec<PathBuf>, Reason> {
    app.state::<Store>().folders().map_err(|_| reason("foldersUnreadable", ""))
}

/// Alle vaste schijven, om aan te vinken.
#[tauri::command]
async fn get_drives() -> Result<Vec<custom::Drive>, Reason> {
    work(custom::all_drives).await
}

/// Windows vraagt om een map. Het venster kan zelf geen pad opgeven.
#[tauri::command]
async fn add_folder(app: AppHandle, window: WebviewWindow) -> Result<Option<PathBuf>, Reason> {
    let picked = work(move || window.dialog().file().set_parent(&window).set_title("Add a folder to the scan").blocking_pick_folder()).await?;
    let Some(picked) = picked else { return Ok(None) };
    let folder = custom::check(&picked.into_path().map_err(|_| reason("missing", ""))?)?;
    let store = app.state::<Store>();
    let mut folders = store.folders().map_err(|_| reason("foldersUnreadable", ""))?;
    let same = |f: &PathBuf| normal(&f.to_string_lossy()) == normal(&folder.to_string_lossy());
    if folders.iter().any(same) {
        return Err(reason("alreadyListed", ""));
    }
    folders.push(folder.clone());
    store.save_folders(&folders).map_err(|_| reason("noSave", ""))?;
    Ok(Some(folder))
}

/// Haalt de map alleen uit de lijst. Op de schijf gebeurt niets.
#[tauri::command]
fn forget_folder(app: AppHandle, path: PathBuf) -> Result<(), Reason> {
    let store = app.state::<Store>();
    let mut folders = store.folders().map_err(|_| reason("foldersUnreadable", ""))?;
    folders.retain(|f| *f != path);
    store.save_folders(&folders).map_err(|_| reason("noSave", ""))
}

/// `quick`: de snelle opruiming. Dan mag alleen mee wat Rust zelf zeker genoeg vindt, en hoef je niet elke map te bekijken.
/// `reviewed`: je hebt bevestigd dat je de lijst bekeken hebt. Verplicht bij twijfel en bij een grote opruiming.
#[tauri::command]
async fn trash_folders(app: AppHandle, view: WebviewWindow, lock: State<'_, Busy>, paths: Vec<PathBuf>, reviewed: bool, quick: bool) -> Result<Vec<Outcome>, Reason> {
    let _busy = lock.0.try_lock().map_err(busy)?;
    let mut chosen: Vec<(Found, bool)> = Vec::new();
    {
        let last = app.state::<Last>();
        let last = last.lock().unwrap();
        for path in paths {
            let found = last.found.iter().find(|f| f.path == path).ok_or(reason("notListed", ""))?;
            if !chosen.iter().any(|(f, _)| f.path == path) {
                chosen.push((found.clone(), reviewed));
            }
        }
    }
    let bytes: u64 = chosen.iter().filter_map(|(f, _)| f.bytes).sum();
    let doubt = chosen.iter().any(|(f, _)| f.label == Label::Doubt);
    if quick && chosen.iter().any(|(f, _)| !f.sure || f.kept) {
        return Err(reason("notAllowed", ""));
    }
    if !reviewed && !quick && (doubt || chosen.len() > MANY_FOLDERS || bytes > MANY_BYTES) {
        return Err(reason("notReviewed", ""));
    }
    let window = app.clone();
    let owner = handle(&view);
    let moving = &app.state::<Moving>().0;
    moving.store(true, Ordering::SeqCst);
    let outcomes = work(move || {
        remove::to_bin(&chosen, quick, owner, &window.state::<Store>(), |done, total| {
            let _ = window.emit("trashing", (done, total));
        })
    })
    .await;
    moving.store(false, Ordering::SeqCst);
    let outcomes = outcomes?;
    let last = app.state::<Last>();
    last.lock().unwrap().found.retain(|f| !outcomes.iter().any(|o| o.refused.is_none() && f.path.starts_with(&o.path)));
    remember(&app);
    Ok(outcomes)
}

#[tauri::command]
async fn bin_room() -> Result<u64, Reason> {
    work(remove::room).await?
}

#[tauri::command]
async fn bin_fill() -> Result<(u64, u64), Reason> {
    work(remove::fill).await?
}

#[tauri::command]
async fn bin_icons() -> Result<Option<[icon::Picture; 2]>, Reason> {
    work(icon::recycle_bin).await
}

#[tauri::command]
async fn bin_contents(app: AppHandle, lock: State<'_, Busy>) -> Result<Vec<Waiting>, Reason> {
    let _busy = lock.0.try_lock().map_err(busy)?;
    let window = app.clone();
    let seen = work(move || remove::look_in_bin(&window.state::<Store>())).await??;
    let waiting = seen.iter().map(Into::into).collect();
    *app.state::<Shown>().0.lock().unwrap() = seen;
    Ok(waiting)
}

/// `others`: ook wat niet door CleanUp is weggegooid. De vraag vooraf laat dat apart zien.
#[tauri::command]
async fn empty_bin(app: AppHandle, view: WebviewWindow, lock: State<'_, Busy>, others: bool) -> Result<Emptied, Reason> {
    let _busy = lock.0.try_lock().map_err(busy)?;
    // Eén keer te gebruiken: daarna moet je opnieuw kijken.
    let seen = std::mem::take(&mut *app.state::<Shown>().0.lock().unwrap());
    let owner = handle(&view);
    let moving = &app.state::<Moving>().0;
    moving.store(true, Ordering::SeqCst);
    let window = app.clone();
    let result = work(move || {
        remove::empty_bin(&seen, others, owner, |done, total| {
            let _ = window.emit("restoring", (done, total));
        })
    })
    .await;
    moving.store(false, Ordering::SeqCst);
    result?
}

#[tauri::command]
fn open_bin() -> Result<(), Reason> {
    std::process::Command::new("explorer.exe").arg("shell:RecycleBinFolder").spawn().map(drop).map_err(|e| reason("failed", e.to_string()))
}

#[tauri::command]
async fn get_log(app: AppHandle) -> Result<Vec<Logged>, Reason> {
    work(move || remove::log(&app.state::<Store>())).await?
}

#[tauri::command]
async fn restore(app: AppHandle, view: WebviewWindow, lock: State<'_, Busy>, ids: Vec<u64>) -> Result<Vec<Outcome>, Reason> {
    let _busy = lock.0.try_lock().map_err(busy)?;
    let owner = handle(&view);
    let moving = &app.state::<Moving>().0;
    moving.store(true, Ordering::SeqCst);
    let window = app.clone();
    let result = work(move || {
        remove::restore(&window.state::<Store>(), &ids, owner, |done, total| {
            let _ = window.emit("restoring", (done, total));
        })
    })
    .await;
    moving.store(false, Ordering::SeqCst);
    result?
}

#[tauri::command]
async fn find_update(app: AppHandle) -> Result<Option<update::Newer>, Reason> {
    update::find(&app).await
}

/// Houdt het slot vast: de installer sluit de app, en dat mag niet tijdens het weggooien.
/// Bij het openen loopt er meteen een scan; daar wachten we even op.
#[tauri::command]
async fn install_update(app: AppHandle, lock: State<'_, Busy>) -> Result<(), Reason> {
    let _busy = lock.0.lock().await;
    update::install(&app).await
}

/// Gaat er iets zo mis dat de app moet stoppen, dan zeggen we waarom. Anders verdwijnt hij zonder uitleg.
fn explain_crashes() {
    std::panic::set_hook(Box::new(|info| {
        let payload = info.payload();
        let cause = payload.downcast_ref::<String>().map(String::as_str).or(payload.downcast_ref::<&str>().copied()).unwrap_or("unknown");
        let text = HSTRING::from(format!("CleanUp has to close because of an error:\n\n{cause}\n\nWhat you removed is in the Recycle Bin, unless you emptied it."));
        unsafe { MessageBoxW(None, &text, w!("CleanUp"), MB_ICONERROR | MB_SETFOREGROUND) };
    }));
}

pub fn run() {
    explain_crashes();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::Pending::default())
        .setup(|app| {
            // Met CLEANUP_DATA kun je testen zonder je eigen logboek te raken.
            let folder = std::env::var_os("CLEANUP_DATA").map(PathBuf::from).map_or_else(|| app.path().app_data_dir(), Ok)?;
            let store = Store { folder };
            store.repair_folders();
            app.manage(store);
            menu::add(app.handle())?;
            Ok(())
        })
        .manage(Last::default())
        .manage(Busy::default())
        .manage(Shown::default())
        .manage(Moving::default())
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.state::<Moving>().0.load(Ordering::SeqCst)
            {
                api.prevent_close();
                let _ = window.emit("wait", ());
            }
        })
        .invoke_handler(tauri::generate_handler![start_scan, last_report, open_folder, get_folders, get_drives, add_folder, forget_folder, set_kept, trash_folders, bin_room, bin_fill, bin_icons, bin_contents, empty_bin, open_bin, get_log, restore, find_update, install_update])
        .run(tauri::generate_context!())
        .expect("CleanUp could not start");
}
