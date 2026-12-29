//! Weggooien en terugzetten. Dit is de enige plek in de app die iets van zijn plaats haalt.
//!
//! Alles gaat naar de prullenbak met `trash`, dat vanaf versie 5.4.2 alleen `RecycleItem` gebruikt:
//! kan iets niet in de prullenbak, dan blijft het staan in plaats van definitief te verdwijnen.

use crate::{
    custom,
    facts::Facts,
    judge::{Area, Label, Reason, reason},
    names::normal,
    scan::{Found, is_link, look_again, measure, place},
    store::{Entry, State, Store},
};
use serde::Serialize;
use std::{
    fs, io,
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
    matches!(area, Area::Roaming | Area::Local | Area::LocalPrograms | Area::LocalLow | Area::Custom)
}

#[derive(Clone, Debug, Serialize)]
pub struct Outcome {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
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
fn same_place(path: &Path, inside: &str, root: &Path) -> Result<(), Reason> {
    if inside.is_empty() || inside.split('\\').any(|part| part.is_empty() || part == "." || part == "..") || root.join(inside) != path {
        return Err(reason("notAllowed", ""));
    }
    let meta = fs::symlink_metadata(path).map_err(|_| reason("missing", ""))?;
    if !meta.is_dir() || is_link(&meta) {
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
fn free(folder: &Path) -> Result<(), Reason> {
    const IN_USE: [i32; 2] = [32, 33];
    let unknown = || reason("unreadable", "1");
    let mut todo = vec![folder.to_path_buf()];
    while let Some(folder) = todo.pop() {
        for entry in fs::read_dir(&folder).map_err(|_| unknown())? {
            let entry = entry.map_err(|_| unknown())?;
            let kind = entry.file_type().map_err(|_| unknown())?;
            if kind.is_dir() {
                todo.push(entry.path());
            } else if let Err(error) = fs::OpenOptions::new().read(true).share_mode(0).open(entry.path()) {
                let busy = error.raw_os_error().is_some_and(|code| IN_USE.contains(&code));
                return Err(if busy { reason("fileInUse", entry.file_name().to_string_lossy()) } else { unknown() });
            }
        }
    }
    Ok(())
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

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// De plek in de prullenbak van een map die daar net heen is gegaan.
fn in_bin(path: &Path, since: i64) -> Option<String> {
    find_in(&trash::os_limited::list().ok()?, path, since)
}

fn find_in(bin: &[trash::TrashItem], path: &Path, since: i64) -> Option<String> {
    let path = normal(&path.to_string_lossy());
    bin.iter()
        .filter(|item| normal(&item.original_path().to_string_lossy()) == path && item.time_deleted >= since - 2)
        .max_by_key(|item| item.time_deleted)
        .map(|item| item.id.to_string_lossy().into_owned())
}

/// Alle controles, van goedkoop naar duur, en dan pas de prullenbak in.
fn one(found: &Found, root: &Path, confirmed: bool, facts: &Facts, store: &Store) -> Result<(), Reason> {
    may(found, confirmed)?;
    let inside = if !found.name.contains('\\') { found.path.file_name().unwrap_or_default().to_string_lossy().into_owned() } else { found.name.clone() };
    same_place(&found.path, &inside, root)?;
    unchanged(found, &look_again(found, facts))?;
    let bytes = found.bytes.unwrap_or(0);
    if !Bin::of(&found.path)?.fits(bytes) {
        return Err(reason("binFull", ""));
    }
    free(&found.path)?;

    // Eerst opschrijven. Lukt dat niet, dan gebeurt er niets.
    let no_log = |_: io::Error| reason("noLog", "");
    let mut log = store.log().map_err(no_log)?;
    let id = log.iter().map(|e| e.id).max().unwrap_or(0) + 1;
    let at = now();
    log.push(Entry {
        id,
        at,
        path: found.path.clone(),
        name: found.name.clone(),
        area: found.area,
        bytes,
        files: found.files.unwrap_or(0),
        why: found.reasons.iter().map(Into::into).collect(),
        state: State::Started,
        trash: None,
    });
    store.save_log(&log).map_err(no_log)?;

    let result = trash::delete(&found.path);
    let gone = !found.path.exists();
    let entry = log.last_mut().expect("net toegevoegd");
    entry.state = if gone { State::Trashed } else { State::Failed };
    entry.trash = if gone { in_bin(&found.path, at) } else { None };
    // De map is al verplaatst; een fout hier mag dat niet verbergen. In het logboek staat dan nog "begonnen".
    let _ = store.save_log(&log);
    if gone {
        return Ok(());
    }
    if !complete(&found.path, found.files.unwrap_or(0), bytes) {
        return Err(reason("partly", ""));
    }
    Err(reason("failed", result.err().map(|e| e.to_string()).unwrap_or_default()))
}

/// Staat alles er nog, of weer?
fn complete(folder: &Path, files: u64, bytes: u64) -> bool {
    let now = measure(folder);
    now.unreadable == 0 && (now.files, now.bytes) == (files, bytes)
}

pub fn to_bin(chosen: &[(Found, bool)], store: &Store, progress: impl Fn(usize, usize)) -> Vec<Outcome> {
    let facts = Facts::collect();
    let mut out = Vec::new();
    for (done, (found, confirmed)) in chosen.iter().enumerate() {
        progress(done, chosen.len());
        // Een zelf gekozen map moet nog steeds aan alle regels voldoen.
        let root = if found.area == Area::Custom { custom::check(&found.root) } else { place(found.area).ok_or(reason("notAllowed", "")) };
        let result = root.and_then(|root| one(found, &root, *confirmed, &facts, store));
        out.push(Outcome { path: found.path.clone(), name: found.name.clone(), bytes: found.bytes.unwrap_or(0), refused: result.err() });
    }
    out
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
    // Viel de laptop uit tijdens het weggooien, dan staat hier nog "begonnen". De prullenbak weet hoe het afliep.
    let mut repaired = false;
    for entry in log.iter_mut().filter(|e| e.trash.is_none() && matches!(e.state, State::Started | State::Trashed)) {
        if entry.path.exists() {
            continue;
        }
        if let Some(id) = find_in(&bin, &entry.path, entry.at) {
            (entry.state, entry.trash, repaired) = (State::Trashed, Some(id), true);
        }
    }
    if repaired {
        let _ = store.save_log(&log);
    }
    Ok(log
        .into_iter()
        .rev()
        .map(|entry| Logged { can_restore: entry.state == State::Trashed && entry.trash.as_deref().is_some_and(|id| bin.iter().any(|item| item.id == *id)), entry })
        .collect())
}

pub fn restore(store: &Store, id: u64) -> Result<(), Reason> {
    let mut log = store.log().map_err(|_| reason("logUnreadable", ""))?;
    let entry = log.iter_mut().find(|e| e.id == id && e.state == State::Trashed).ok_or(reason("notInBin", ""))?;
    let item = trash::os_limited::list()
        .map_err(|_| reason("binUnknown", ""))?
        .into_iter()
        .find(|item| entry.trash.as_deref().is_some_and(|id| item.id == *id) && normal(&item.original_path().to_string_lossy()) == normal(&entry.path.to_string_lossy()))
        .ok_or(reason("notInBin", ""))?;
    // Nooit over een nieuwe map heen.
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
    let whole = complete(&entry.path, entry.files, entry.bytes);
    entry.state = State::Restored;
    store.save_log(&log).map_err(|_| reason("noLog", ""))?;
    if whole { Ok(()) } else { Err(reason("restoredPartly", "")) }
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
        }
    }

    fn kind(result: Result<(), Reason>) -> &'static str {
        result.map_or_else(|r| r.kind, |_| "ok")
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
            kind(same_place(&real, "Echt", &root)),
            kind(same_place(&link, "Link", &root)),
            // Via een link omhoog
            kind(same_place(&link.join("Diep"), r"Link\Diep", &root)),
            kind(same_place(&root.join("weg"), "weg", &root)),
            kind(same_place(&root.join("bestand"), "bestand", &root)),
            // De hoofdmap zelf, of erbuiten
            kind(same_place(&root, "", &root)),
            kind(same_place(&root.join(".."), "..", &root)),
            kind(same_place(&real, "Anders", &root)),
        ];
        fs::remove_dir(&link).unwrap();
        fs::remove_dir_all(&root).unwrap();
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
        assert_eq!(kind(restore(&store, 1)), "alreadyThere");
        fs::remove_dir(&folder).unwrap();
        assert_eq!(kind(restore(&store, 1)), "ok");
        // Elk bestand moet byte voor byte hetzelfde zijn.
        assert!(contents(&folder) == before);
        assert_eq!(kind(restore(&store, 1)), "notInBin");
        std::process::Command::new("attrib").args(["-R", "-H", "-S"]).arg(folder.join("vast.txt")).output().unwrap();
        fs::remove_dir_all(format!(r"\\?\{}", root.display())).unwrap();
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
