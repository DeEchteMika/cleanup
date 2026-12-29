//! Weggooien en terugzetten. Dit is de enige plek in de app die iets van zijn plaats haalt.
//!
//! Alles gaat naar de prullenbak met `trash`, dat vanaf versie 5.4.2 alleen `RecycleItem` gebruikt:
//! kan iets niet in de prullenbak, dan blijft het staan in plaats van definitief te verdwijnen.

use crate::{
    caches::{self, Kind},
    custom,
    facts::Facts,
    judge::{Area, Label, Reason, reason},
    names::normal,
    scan::{Found, is_link, look_again, measure, place},
    store::{Entry, State, Store},
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    Win32::{
        Storage::FileSystem::GetVolumeNameForVolumeMountPointW,
        UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW},
    },
    core::HSTRING,
};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

/// Boven deze grens vraagt het venster een extra bevestiging.
pub const MANY_FOLDERS: usize = 20;
pub const MANY_BYTES: u64 = 5_000_000_000;

/// Program Files en ProgramData zijn van alle gebruikers en vragen beheerdersrechten. Die blijven staan.
pub fn allowed(area: Area) -> bool {
    matches!(area, Area::Roaming | Area::Local | Area::LocalPrograms | Area::LocalLow | Area::Custom | Area::Temp | Area::Cache)
}

#[derive(Clone, Debug, Serialize)]
pub struct Outcome {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
    /// Zoveel onderdelen van een cache bleven staan, meestal omdat ze in gebruik zijn.
    pub left: usize,
    /// Er bleef iets staan omdat de prullenbak vol is.
    pub full: bool,
    /// None als het gelukt is.
    pub refused: Option<Reason>,
}

/// Wat we zonder de map te openen al kunnen weigeren.
fn may(found: &Found, confirmed: bool) -> Result<(), Reason> {
    if found.kept {
        return Err(reason("kept", ""));
    }
    if !allowed(found.area) {
        return Err(reason("needsAdmin", ""));
    }
    match found.label {
        Label::Leftover => Ok(()),
        Label::Doubt if confirmed => Ok(()),
        Label::Doubt => Err(reason("notConfirmed", "")),
        Label::InUse | Label::Protected => Err(reason("notAllowed", "")),
    }
}

/// Is het pad nog precies de map die we denken: een gewone map, direct onder `root`, zonder omweg via een link?
/// Met `files` mag het ook een los bestand zijn; dat is alleen zo in Temp.
fn same_place(path: &Path, inside: &str, root: &Path, files: bool) -> Result<(), Reason> {
    if inside.is_empty() || inside.split('\\').any(|part| part.is_empty() || part == "." || part == "..") || root.join(inside) != path {
        return Err(reason("notAllowed", ""));
    }
    let meta = fs::symlink_metadata(path).map_err(|_| reason("missing", ""))?;
    if is_link(&meta) || !(meta.is_dir() || files) {
        return Err(reason("moved", ""));
    }
    let real = |p: &Path| fs::canonicalize(p).map(|p| normal(&p.to_string_lossy()));
    match (real(path), real(root)) {
        (Ok(path), Ok(root)) if path == format!(r"{root}\{}", inside.to_lowercase()) => Ok(()),
        _ => Err(reason("moved", "")),
    }
}

/// Alles opnieuw: hoort de map nergens bij, en is hij sinds de scan niet veranderd?
fn unchanged(before: &Found, now: &Found) -> Result<(), Reason> {
    if now.label != before.label {
        return Err(now.reasons.first().cloned().unwrap_or(reason("changed", "")));
    }
    if let Some(problem) = now.reasons.iter().find(|r| ["unreadable", "links", "sourceFailed"].contains(&r.kind)) {
        return Err(problem.clone());
    }
    if (now.files, now.bytes) != (before.files, before.bytes) {
        return Err(reason("changed", ""));
    }
    Ok(())
}

/// Heeft een programma nog een bestand open? We vragen elk bestand even voor onszelf; dat lukt dan niet.
fn free(path: &Path) -> Result<(), Reason> {
    let unknown = || reason("unreadable", "1");
    if !fs::symlink_metadata(path).map_err(|_| unknown())?.is_dir() {
        return closed(path);
    }
    let mut todo = vec![path.to_path_buf()];
    while let Some(folder) = todo.pop() {
        for entry in fs::read_dir(&folder).map_err(|_| unknown())? {
            let entry = entry.map_err(|_| unknown())?;
            let kind = entry.file_type().map_err(|_| unknown())?;
            if kind.is_dir() {
                todo.push(entry.path());
            } else {
                closed(&entry.path())?;
            }
        }
    }
    Ok(())
}

fn closed(file: &Path) -> Result<(), Reason> {
    const IN_USE: [i32; 2] = [32, 33];
    let Err(error) = fs::OpenOptions::new().read(true).share_mode(0).open(file) else { return Ok(()) };
    let busy = error.raw_os_error().is_some_and(|code| IN_USE.contains(&code));
    Err(if busy { reason("fileInUse", file.file_name().unwrap_or_default().to_string_lossy()) } else { reason("unreadable", "1") })
}

struct Bin {
    room: u64,
    used: u64,
}

impl Bin {
    /// Hoeveel er in de prullenbak van deze schijf past. Weten we het niet zeker, dan gooien we niets weg.
    fn of(path: &Path) -> Result<Bin, Reason> {
        let unknown = || reason("binUnknown", "");
        let drive: PathBuf = path.components().take(2).collect();
        let drive = HSTRING::from(drive.as_path());
        let mut volume = [0u16; 64];
        let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        unsafe {
            GetVolumeNameForVolumeMountPointW(&drive, &mut volume).map_err(|_| unknown())?;
            SHQueryRecycleBinW(&drive, &mut info).map_err(|_| unknown())?;
        }
        let volume = String::from_utf16_lossy(&volume);
        // \\?\Volume{...}\
        let id = volume.find('{').zip(volume.find('}')).map(|(a, b)| &volume[a..=b]).ok_or_else(unknown)?;
        let settings = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{id}"))
            .map_err(|_| unknown())?;
        if settings.get_value::<u32, _>("NukeOnDelete").unwrap_or(0) != 0 {
            return Err(reason("binOff", ""));
        }
        let megabytes: u32 = settings.get_value("MaxCapacity").map_err(|_| unknown())?;
        Ok(Bin { room: u64::from(megabytes) << 20, used: info.i64Size.max(0) as u64 })
    }

    /// Een volle prullenbak kan oudere inhoud kwijtraken. Daarom moet het er echt bij passen.
    fn fits(&self, bytes: u64) -> bool {
        self.used.checked_add(bytes).is_some_and(|total| total <= self.room)
    }
}

/// Hoeveel er nog bij past in de prullenbak van de schijf waar AppData op staat.
pub fn room() -> Result<u64, Reason> {
    let bin = Bin::of(&place(Area::Local).ok_or(reason("binUnknown", ""))?)?;
    Ok(bin.room.saturating_sub(bin.used))
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Alle controles, van goedkoop naar duur.
fn check(found: &Found, root: &Path, confirmed: bool, facts: &Facts) -> Result<(), Reason> {
    may(found, confirmed)?;
    let inside = if !found.name.contains('\\') { found.path.file_name().unwrap_or_default().to_string_lossy().into_owned() } else { found.name.clone() };
    same_place(&found.path, &inside, root, found.area == Area::Temp)?;
    unchanged(found, &look_again(found, facts))?;
    free(&found.path)
}

/// Schrijft op wat er gaat gebeuren, en doet het dan pas. Lukt het opschrijven niet, dan gebeurt er niets.
/// Waar het in de prullenbak terechtkomt, zoekt `log` later op.
fn move_all(chosen: &[&Found], store: &Store, batch: Option<i64>) -> Result<Vec<Result<(), Reason>>, Reason> {
    let no_log = |_| reason("noLog", "");
    let mut log = store.log().map_err(no_log)?;
    let first = log.len();
    let next = log.iter().map(|e| e.id).max().unwrap_or(0) + 1;
    log.extend(chosen.iter().zip(next..).map(|(found, id)| Entry {
        id,
        at: now(),
        path: found.path.clone(),
        name: found.name.clone(),
        area: found.area,
        bytes: found.bytes.unwrap_or(0),
        files: found.files.unwrap_or(0),
        why: found.reasons.iter().map(Into::into).collect(),
        state: State::Started,
        trash: None,
        batch,
    }));
    store.save_log(&log).map_err(no_log)?;

    // Een groepje gaat in één opdracht; dat scheelt veel tijd. Wat dan nog staat, proberen we hieronder apart.
    if chosen.len() > 1 {
        let _ = trash::delete_all(chosen.iter().map(|f| &f.path));
    }
    let mut results = Vec::new();
    for entry in &mut log[first..] {
        let result = if fs::symlink_metadata(&entry.path).is_ok() { trash::delete(&entry.path) } else { Ok(()) };
        let gone = fs::symlink_metadata(&entry.path).is_err();
        entry.state = if gone { State::Trashed } else { State::Failed };
        results.push(if gone {
            Ok(())
        } else if !complete(&entry.path, entry.files, entry.bytes) {
            Err(reason("partly", ""))
        } else {
            Err(reason("failed", result.err().map(|e| e.to_string()).unwrap_or_default()))
        });
    }
    // Alles is al verplaatst; een fout hier mag dat niet verbergen. In het logboek staat dan nog "begonnen".
    let _ = store.save_log(&log);
    Ok(results)
}

/// Staat alles er nog, of weer?
fn complete(folder: &Path, files: u64, bytes: u64) -> bool {
    let now = measure(folder);
    now.unreadable == 0 && (now.files, now.bytes) == (files, bytes)
}

/// Van tijdelijke bestanden zijn er vaak honderden. Die gaan per groepje, zodat het logboek niet voor elk bestand
/// opnieuw geschreven wordt. Zo klein dat er tussen controleren en weggooien weinig tijd zit.
const GROUP: usize = 20;

pub fn to_bin(chosen: &[(Found, bool)], quick: bool, store: &Store, progress: impl Fn(usize, usize)) -> Vec<Outcome> {
    let facts = Facts::collect();
    let start = now();
    // Bij de snelle opruiming hoort alles bij elkaar; anders alleen tijdelijke bestanden en caches.
    let loose = |found: &Found| matches!(found.area, Area::Temp | Area::Cache);
    let mut out: Vec<Outcome> = Vec::new();
    for same in chosen.chunk_by(|a, b| a.0.area == b.0.area) {
        let batch = (quick || loose(&same[0].0)).then_some(start);
        for group in same.chunks(if same[0].0.area == Area::Temp { GROUP } else { 1 }) {
            progress(out.len(), chosen.len());
            if let [(found, confirmed)] = group
                && found.area == Area::Cache
            {
                out.push(cache_to_bin(found, *confirmed, store, batch));
                continue;
            }
            // Een zelf gekozen map moet nog steeds aan alle regels voldoen.
            let root = |found: &Found| if found.area == Area::Custom { custom::check(&found.root) } else { place(found.area).ok_or(reason("notAllowed", "")) };
            out.extend(group_to_bin(group, |found, confirmed| check(found, &root(found)?, confirmed, &facts), store, batch));
        }
    }
    out
}

/// Een cache verandert steeds, dus daar vergelijken we niet met de scan. Wel moet hij nog in de vaste lijst staan.
/// De map zelf blijft; alleen de inhoud gaat weg.
fn cache_to_bin(found: &Found, confirmed: bool, store: &Store, batch: Option<i64>) -> Outcome {
    let outcome = |bytes, left, full, refused| Outcome { path: found.path.clone(), name: found.name.clone(), bytes, left, full, refused };
    let ready = || -> Result<Vec<(Found, bool)>, Reason> {
        may(found, confirmed)?;
        let cache = caches::find(&found.path).ok_or(reason("missing", ""))?;
        if cache.kind != Kind::Graphics {
            free(&found.path)?;
        }
        if cache.kind == Kind::Packages && measure(&found.path).touched.is_some_and(|t| t.elapsed().map_or(true, |d| d.as_secs() < 600)) {
            return Err(reason("cacheBusy", ""));
        }
        let unknown = |_| reason("unreadable", "1");
        let mut parts = Vec::new();
        for entry in fs::read_dir(&found.path).map_err(unknown)? {
            let entry = entry.map_err(unknown)?;
            let contents = measure(&entry.path());
            let name = entry.file_name().to_string_lossy().into_owned();
            let part = Found { root: found.path.clone(), name, path: entry.path(), bytes: Some(contents.bytes), files: Some(contents.files), ..found.clone() };
            parts.push((part, confirmed));
        }
        Ok(parts)
    };
    let parts = match ready() {
        Ok(parts) => parts,
        Err(problem) => return outcome(found.bytes.unwrap_or(0), 0, false, Some(problem)),
    };
    let safe = |part: &Found, _| {
        same_place(&part.path, &part.name, &found.path, true)?;
        if measure(&part.path).links > 0 {
            return Err(reason("links", "1"));
        }
        free(&part.path)
    };
    let results: Vec<Outcome> = parts.chunks(GROUP).flat_map(|group| group_to_bin(group, safe, store, batch)).collect();
    let bytes = results.iter().filter(|o| o.refused.is_none()).map(|o| o.bytes).sum();
    let left = results.iter().filter(|o| o.refused.is_some()).count();
    let full = results.iter().any(|o| o.refused.as_ref().is_some_and(|r| r.kind == "binFull"));
    // Niets weg: dan is de eerste reden de uitleg.
    let refused = if left == results.len() { results.into_iter().find_map(|o| o.refused) } else { None };
    outcome(if refused.is_some() { found.bytes.unwrap_or(0) } else { bytes }, left, full, refused)
}

fn group_to_bin(group: &[(Found, bool)], check: impl Fn(&Found, bool) -> Result<(), Reason>, store: &Store, batch: Option<i64>) -> Vec<Outcome> {
    let checked: Vec<Result<(), Reason>> = group.iter().map(|(found, confirmed)| check(found, *confirmed)).collect();
    let fine: Vec<&Found> = group.iter().zip(&checked).filter(|(_, c)| c.is_ok()).map(|((found, _), _)| found).collect();
    // Samen moeten ze in de prullenbak passen. Eén keer vragen per groepje, want Windows doet daar lang over.
    let bytes = fine.iter().filter_map(|f| f.bytes).sum();
    let room = |found: &&Found| if Bin::of(&found.path)?.fits(bytes) { Ok(()) } else { Err(reason("binFull", "")) };
    let moved = fine.first().map_or(Ok(()), room).and_then(|()| if fine.is_empty() { Ok(vec![]) } else { move_all(&fine, store, batch) });
    let mut moved = match moved {
        Ok(results) => results,
        Err(problem) => vec![Err(problem); fine.len()],
    }
    .into_iter();
    group
        .iter()
        .zip(checked)
        .map(|((found, _), check)| {
            let refused = check.and_then(|()| moved.next().unwrap_or(Err(reason("failed", "")))).err();
            Outcome { path: found.path.clone(), name: found.name.clone(), bytes: found.bytes.unwrap_or(0), left: 0, full: false, refused }
        })
        .collect()
}

#[derive(Serialize)]
pub struct Logged {
    #[serde(flatten)]
    entry: Entry,
    /// Staat hij nog in de prullenbak?
    can_restore: bool,
}

pub fn log(store: &Store) -> Result<Vec<Logged>, Reason> {
    let mut log = store.log().map_err(|_| reason("logUnreadable", ""))?;
    let bin = if log.is_empty() { Vec::new() } else { trash::os_limited::list().map_err(|_| reason("binUnknown", ""))? };
    let ids: HashSet<String> = bin.iter().map(|item| item.id.to_string_lossy().into_owned()).collect();
    // Net weggegooid, of de laptop viel daarbij uit: de prullenbak weet hoe het afliep.
    let new = |e: &Entry| e.trash.is_none() && matches!(e.state, State::Started | State::Trashed);
    if log.iter().any(new) {
        let mut places: HashMap<String, Vec<&trash::TrashItem>> = HashMap::new();
        for item in &bin {
            places.entry(normal(&item.original_path().to_string_lossy())).or_default().push(item);
        }
        let mut repaired = false;
        for entry in log.iter_mut().filter(|e| new(e)) {
            let Some(items) = places.get(&normal(&entry.path.to_string_lossy())) else { continue };
            let item = items.iter().filter(|item| item.time_deleted >= entry.at - 2).max_by_key(|item| item.time_deleted);
            if let Some(item) = item
                && fs::symlink_metadata(&entry.path).is_err()
            {
                (entry.state, entry.trash, repaired) = (State::Trashed, Some(item.id.to_string_lossy().into_owned()), true);
            }
        }
        if repaired {
            let _ = store.save_log(&log);
        }
    }
    Ok(log
        .into_iter()
        .rev()
        .map(|entry| Logged { can_restore: entry.state == State::Trashed && entry.trash.as_deref().is_some_and(|id| ids.contains(id)), entry })
        .collect())
}

/// Zet terug wat bij deze nummers in het logboek hoort.
pub fn restore(store: &Store, ids: &[u64], progress: impl Fn(usize, usize)) -> Result<Vec<Outcome>, Reason> {
    let mut log = store.log().map_err(|_| reason("logUnreadable", ""))?;
    let bin = trash::os_limited::list().map_err(|_| reason("binUnknown", ""))?;
    let mut bin: HashMap<String, trash::TrashItem> = bin.into_iter().map(|item| (item.id.to_string_lossy().into_owned(), item)).collect();
    let mut out = Vec::new();
    for entry in log.iter_mut().filter(|e| ids.contains(&e.id)) {
        progress(out.len(), ids.len());
        let item = entry.trash.as_ref().and_then(|id| bin.remove(id));
        let refused = put_back(entry, item).err();
        out.push(Outcome { path: entry.path.clone(), name: entry.name.clone(), bytes: entry.bytes, left: 0, full: false, refused });
    }
    store.save_log(&log).map_err(|_| reason("noLog", ""))?;
    Ok(out)
}

fn put_back(entry: &mut Entry, item: Option<trash::TrashItem>) -> Result<(), Reason> {
    let item = item
        .filter(|item| entry.state == State::Trashed && normal(&item.original_path().to_string_lossy()) == normal(&entry.path.to_string_lossy()))
        .ok_or(reason("notInBin", ""))?;
    // Nooit over iets nieuws heen.
    if fs::symlink_metadata(&entry.path).is_ok() {
        return Err(reason("alreadyThere", ""));
    }
    if !entry.path.parent().is_some_and(Path::is_dir) {
        return Err(reason("parentGone", ""));
    }
    let result = trash::os_limited::restore_all([item]);
    if !entry.path.exists() {
        return Err(reason("failed", result.err().map(|e| e.to_string()).unwrap_or_default()));
    }
    entry.state = State::Restored;
    if complete(&entry.path, entry.files, entry.bytes) { Ok(()) } else { Err(reason("restoredPartly", "")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(area: Area, path: &Path, label: Label) -> Found {
        Found {
            area,
            root: path.parent().unwrap().into(),
            name: path.file_name().unwrap().to_string_lossy().into_owned(),
            path: path.into(),
            label,
            reasons: vec![],
            bytes: Some(3),
            files: Some(1),
            age: Some(100),
            kept: false,
            can_trash: true,
            sure: false,
        }
    }

    fn kind(result: Result<(), Reason>) -> &'static str {
        result.map_or_else(|r| r.kind, |_| "ok")
    }

    fn one(found: &Found, root: &Path, confirmed: bool, facts: &Facts, store: &Store) -> Result<(), Reason> {
        let out = group_to_bin(&[(found.clone(), confirmed)], |f, c| check(f, root, c, facts), store, None);
        out[0].refused.clone().map_or(Ok(()), Err)
    }

    fn back(store: &Store, id: u64) -> Result<(), Reason> {
        restore(store, &[id], |_, _| {})?.remove(0).refused.map_or(Ok(()), Err)
    }

    fn sandbox(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("cleanup-{name}-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn only_leftovers_and_confirmed_doubts() {
        let path = Path::new(r"C:\x\y");
        assert_eq!(kind(may(&found(Area::Local, path, Label::Leftover), false)), "ok");
        assert_eq!(kind(may(&found(Area::Local, path, Label::Doubt), false)), "notConfirmed");
        assert_eq!(kind(may(&found(Area::Local, path, Label::Doubt), true)), "ok");
        for label in [Label::InUse, Label::Protected] {
            assert_eq!(kind(may(&found(Area::Local, path, label), true)), "notAllowed");
        }
        for area in [Area::ProgramData, Area::ProgramFiles, Area::ProgramFilesX86, Area::CommonFiles] {
            assert_eq!(kind(may(&found(area, path, Label::Leftover), true)), "needsAdmin");
        }
        assert_eq!(kind(may(&Found { kept: true, ..found(Area::Local, path, Label::Leftover) }, true)), "kept");
    }

    #[test]
    fn a_folder_must_still_be_the_same_folder() {
        let root = sandbox("plek");
        let (real, link) = (root.join("Echt"), root.join("Link"));
        fs::create_dir_all(real.join("Diep")).unwrap();
        fs::write(root.join("bestand"), "x").unwrap();
        std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&real).output().unwrap();
        let results = [
            kind(same_place(&real, "Echt", &root, false)),
            kind(same_place(&link, "Link", &root, false)),
            // Via een link omhoog
            kind(same_place(&link.join("Diep"), r"Link\Diep", &root, false)),
            kind(same_place(&root.join("weg"), "weg", &root, false)),
            kind(same_place(&root.join("bestand"), "bestand", &root, false)),
            // De hoofdmap zelf, of erbuiten
            kind(same_place(&root, "", &root, false)),
            kind(same_place(&root.join(".."), "..", &root, false)),
            kind(same_place(&real, "Anders", &root, false)),
        ];
        // In Temp mag een los bestand wel, een link nog steeds niet.
        let temp = [kind(same_place(&root.join("bestand"), "bestand", &root, true)), kind(same_place(&link, "Link", &root, true))];
        fs::remove_dir(&link).unwrap();
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(temp, ["ok", "moved"]);
        assert_eq!(results, ["ok", "moved", "moved", "missing", "moved", "notAllowed", "notAllowed", "notAllowed"]);
    }

    #[test]
    fn a_changed_folder_stays() {
        let before = found(Area::Local, Path::new(r"C:\x\y"), Label::Leftover);
        assert_eq!(kind(unchanged(&before, &before)), "ok");
        assert_eq!(kind(unchanged(&before, &Found { files: Some(2), ..before.clone() })), "changed");
        assert_eq!(kind(unchanged(&before, &Found { bytes: Some(4), ..before.clone() })), "changed");
        let used = Found { label: Label::InUse, reasons: vec![reason("running", "x")], ..before.clone() };
        assert_eq!(kind(unchanged(&before, &used)), "running");
        let doubt = Found { label: Label::Doubt, reasons: vec![reason("personal", "x"), reason("links", "1")], ..before };
        assert_eq!(kind(unchanged(&doubt, &doubt)), "links");
    }

    #[test]
    fn an_open_file_blocks() {
        let root = sandbox("open");
        let file = root.join("sub").join("log.txt");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "x").unwrap();
        let closed = kind(free(&root));
        let handle = fs::File::open(&file).unwrap();
        let open = kind(free(&root));
        drop(handle);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!((closed, open), ("ok", "fileInUse"));
    }

    #[test]
    fn a_full_bin_blocks() {
        let bin = Bin { room: 100, used: 60 };
        assert!(bin.fits(40));
        assert!(!bin.fits(41));
        assert!(!bin.fits(u64::MAX));
    }

    /// Gebruikt de echte prullenbak met een nepmap, en zet die terug:
    /// cargo test round_trip -- --ignored
    #[test]
    #[ignore]
    fn round_trip() {
        let root = sandbox("heen-en-terug");
        let folder = root.join("CleanUp nepmap");
        fs::create_dir_all(folder.join("sub")).unwrap();
        fs::write(folder.join("sub/a.txt"), "abc").unwrap();
        // Alles waar Windows moeilijk over kan doen: groot, leeg, alleen-lezen, verborgen, vreemde namen en lange paden.
        let big: Vec<u8> = (0..5_000_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
        fs::write(folder.join("groot.bin"), &big).unwrap();
        fs::write(folder.join("leeg.txt"), "").unwrap();
        fs::create_dir(folder.join("lege map")).unwrap();
        fs::write(folder.join("ünïcode 日本 🎮.txt"), "x").unwrap();
        fs::write(folder.join("vast.txt"), "alleen lezen").unwrap();
        std::process::Command::new("attrib").args(["+R", "+H", "+S"]).arg(folder.join("vast.txt")).output().unwrap();
        let deep = (0..12).fold(PathBuf::from(format!(r"\\?\{}", folder.display())), |p, i| p.join(format!("een lange mapnaam nummer {i}")));
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("diep.txt"), "diep").unwrap();
        assert!(deep.as_os_str().len() > 300);
        let before = contents(&folder);
        assert!(before.len() > 18);
        let store = Store { folder: root.join("data") };
        let bin = Bin::of(&folder).unwrap();
        assert!(bin.room > 0);

        let start = Found { ..found(Area::Local, &folder, Label::Doubt) };
        let start = look_again(&start, &Facts::default());
        assert_eq!(kind(one(&start, &root, false, &Facts::default(), &store)), "notConfirmed");
        assert!(folder.exists());
        assert_eq!(kind(one(&start, &root, true, &Facts::default(), &store)), "ok");
        assert!(!folder.exists());

        let logged = log(&store).unwrap();
        assert!(logged[0].can_restore, "{:?}", logged[0].entry);
        // Alsof de stroom uitviel vlak na het verplaatsen: het logboek herstelt zich.
        let mut broken = store.log().unwrap();
        (broken[0].state, broken[0].trash) = (State::Started, None);
        store.save_log(&broken).unwrap();
        assert!(log(&store).unwrap()[0].can_restore);
        assert_eq!(store.log().unwrap()[0].state, State::Trashed);
        // Er staat intussen een nieuwe map: niet overschrijven.
        fs::create_dir(&folder).unwrap();
        assert_eq!(kind(back(&store, 1)), "alreadyThere");
        fs::remove_dir(&folder).unwrap();
        assert_eq!(kind(back(&store, 1)), "ok");
        // Elk bestand moet byte voor byte hetzelfde zijn.
        assert!(contents(&folder) == before);
        assert_eq!(kind(back(&store, 1)), "notInBin");
        std::process::Command::new("attrib").args(["-R", "-H", "-S"]).arg(folder.join("vast.txt")).output().unwrap();
        fs::remove_dir_all(format!(r"\\?\{}", root.display())).unwrap();
    }

    /// Losse bestanden samen heen en terug, met één ertussen die in gebruik is.
    #[test]
    #[ignore]
    fn round_trip_group() {
        let root = sandbox("groep");
        let store = Store { folder: root.join("data") };
        let paths: Vec<PathBuf> = (0..5).map(|i| root.join(format!("nep{i}.tmp"))).collect();
        let group: Vec<(Found, bool)> = paths
            .iter()
            .map(|path| {
                fs::write(path, "abc").unwrap();
                (look_again(&found(Area::Temp, path, Label::Doubt), &Facts::default()), true)
            })
            .collect();
        // Net gemaakt, dus nog in gebruik: niets gaat weg.
        let refused = |out: &[Outcome]| out.iter().map(|o| o.refused.as_ref().map_or("ok", |r| r.kind)).collect::<Vec<_>>();
        assert_eq!(refused(&group_to_bin(&group, |f, c| check(f, &root, c, &Facts::default()), &store, Some(1))), ["notAllowed"; 5]);
        let group: Vec<(Found, bool)> = group.into_iter().map(|(f, c)| (Found { area: Area::Local, ..f }, c)).collect();
        // Buiten Temp kan een los bestand nooit weg.
        let group: Vec<_> = group.into_iter().map(|(f, c)| (Found { label: Label::Doubt, ..f }, c)).collect();
        assert_eq!(refused(&group_to_bin(&group, |f, c| check(f, &root, c, &Facts::default()), &store, Some(1))), ["moved"; 5]);
        age(&paths);
        let group: Vec<_> = paths.iter().map(|p| (look_again(&found(Area::Temp, p, Label::Doubt), &Facts::default()), false)).collect();
        assert!(group.iter().all(|(f, _)| f.label == Label::Leftover));
        let open = fs::File::open(&paths[2]).unwrap();
        let out = group_to_bin(&group, |f, c| check(f, &root, c, &Facts::default()), &store, Some(1));
        drop(open);
        assert_eq!(refused(&out), ["ok", "ok", "fileInUse", "ok", "ok"]);
        assert_eq!(paths.iter().map(|p| p.exists()).collect::<Vec<_>>(), [false, false, true, false, false]);
        let logged = log(&store).unwrap();
        assert!(logged.len() == 4 && logged.iter().all(|l| l.can_restore && l.entry.batch == Some(1)));
        let out = restore(&store, &[1, 2, 3, 4], |_, _| {}).unwrap();
        assert_eq!(refused(&out), ["ok"; 4]);
        assert!(paths.iter().all(|p| fs::read(p).unwrap() == b"abc"));
        fs::remove_dir_all(&root).unwrap();
    }

    fn age(paths: &[PathBuf]) {
        use std::os::windows::fs::FileTimesExt;
        let old = SystemTime::now() - std::time::Duration::from_secs(900 * 86_400);
        for path in paths {
            fs::File::options().write(true).open(path).unwrap().set_times(fs::FileTimes::new().set_modified(old).set_created(old)).unwrap();
        }
    }

    /// Elk pad met zijn inhoud en eigenschappen.
    fn contents(folder: &Path) -> std::collections::BTreeMap<PathBuf, (u32, Option<SystemTime>, Vec<u8>)> {
        use std::os::windows::fs::MetadataExt;
        let root = PathBuf::from(format!(r"\\?\{}", folder.display()));
        let (mut out, mut todo) = (std::collections::BTreeMap::new(), vec![root.clone()]);
        while let Some(folder) = todo.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let (path, meta) = entry.map(|e| (e.path(), e.metadata().unwrap())).unwrap();
                let value = if meta.is_dir() {
                    todo.push(path.clone());
                    (meta.file_attributes(), None, vec![])
                } else {
                    (meta.file_attributes(), meta.modified().ok(), fs::read(&path).unwrap())
                };
                out.insert(path.strip_prefix(&root).unwrap().into(), value);
            }
        }
        out
    }
}
