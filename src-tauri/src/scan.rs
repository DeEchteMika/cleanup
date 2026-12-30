//! Loopt de gekozen plekken langs. Leest alleen en volgt geen links naar andere mappen.

use crate::{
    caches, custom, families,
    facts::{Facts, Ghost, dead_target, shortcut_folders, shortcuts_in},
    judge::{Area, Contents, Folder, Label, Reason, is_edge, judge, judge_temp, keep, reason, secret, stays, sure},
    names::{normal, squash, within},
    remove::shared,
    saves::game_in,
};
use serde::Serialize;
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime},
};
use windows::Win32::System::SystemInformation::GetTickCount64;

#[derive(Clone, Debug, Serialize)]
pub struct Found {
    pub area: Area,
    /// De plek waar hij in staat.
    pub root: PathBuf,
    pub name: String,
    pub path: PathBuf,
    pub label: Label,
    pub reasons: Vec<Reason>,
    /// Alleen gemeten bij resten en twijfel; de rest blijft toch staan.
    pub bytes: Option<u64>,
    pub files: Option<u64>,
    pub age: Option<u64>,
    /// Jij hebt gezegd: altijd houden.
    pub kept: bool,
    /// Zeker genoeg voor de snelle opruiming.
    pub sure: bool,
    /// Wanneer er voor het laatst iets in veranderde.
    #[serde(skip)]
    pub touched: Option<SystemTime>,
    /// Bij welk programma hij hoort, alleen om te groeperen. Zie `families`.
    pub program: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub found: Vec<Found>,
    pub ghosts: Vec<Ghost>,
    pub failed: Vec<String>,
}

pub fn place(area: Area) -> Option<PathBuf> {
    let from = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    match area {
        Area::Roaming => from("APPDATA"),
        Area::Local => from("LOCALAPPDATA"),
        Area::LocalPrograms => Some(from("LOCALAPPDATA")?.join("Programs")),
        Area::LocalLow => Some(from("USERPROFILE")?.join(r"AppData\LocalLow")),
        Area::ProgramData => from("ProgramData"),
        Area::ProgramFiles => from("ProgramFiles"),
        Area::ProgramFilesX86 => from("ProgramFiles(x86)"),
        Area::CommonFiles => from("CommonProgramFiles"),
        // Bewust niet de variabele TEMP: die kan naar elke map wijzen.
        Area::Temp => Some(from("LOCALAPPDATA")?.join("Temp")),
        Area::Home => from("USERPROFILE"),
        Area::Custom | Area::Cache | Area::Shortcut | Area::SharedShortcut => None,
    }
}

const REPARSE: u32 = 0x400;

pub fn is_link(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & REPARSE != 0
}

/// Staat (deels) niet op de laptop zelf maar in de cloud.
fn is_online(meta: &fs::Metadata) -> bool {
    const OFFLINE: u32 = 0x1000 | 0x4_0000 | 0x40_0000;
    meta.file_attributes() & OFFLINE != 0
}

/// Zo opent Windows precies deze naam: ook met een punt of spatie aan het eind, en ook als het pad erg lang is.
pub fn literal(path: &Path) -> PathBuf {
    let text = path.as_os_str().to_string_lossy();
    if text.as_bytes().get(1..3) == Some(b":\\") && path.to_str().is_some() { PathBuf::from(format!(r"\\?\{text}")) } else { path.to_path_buf() }
}

/// Mapnamen en bestanden die op iets persoonlijks wijzen.
fn personal(name: &str, folder: bool) -> bool {
    if folder {
        // "Saved Games", "SAVEDGAMES" en "save_games" zijn hetzelfde.
        // "User Data" is het profiel van een browser; alleen "userdata" is van Steam.
        if name.eq_ignore_ascii_case("userdata") || secret(name) {
            return true;
        }
        let name = squash(name);
        // 7656… is het nummer van een Steam-account: daar staan saves in.
        let steam = name.len() == 17 && name.starts_with("7656") && name.bytes().all(|b| b.is_ascii_digit());
        return steam
            || name.contains("savegame")
            || name.contains("savedgame")
            || ["save", "saves", "saved", "savedata", "worlds", "screenshots", "documents", "backups", "projects", "recordings", "scenes", "git", "ssh", "wallets"]
                .contains(&name.as_str());
    }
    let name = name.to_lowercase();
    let ends = [
        ".sav", ".save", ".sl2", ".kdbx", ".pem", ".key", ".ppk", ".pfx", ".p12", ".ovpn", ".doc", ".docx", ".xls", ".xlsx", ".ppt", ".pptx", ".odt", ".pdf",
        ".psd", ".pst", ".ost", ".sln", ".blend", ".mp4", ".mkv",
    ];
    ends.iter().any(|e| name.ends_with(e))
        || ["bookmarks", "login data", "logins.json", "key4.db", "places.sqlite", "wallet.dat", "id_rsa", "id_ed25519", "sitemanager.xml", "credentials", "credentials.json", ".credentials.json", ".git-credentials", "auth.json", ".env", ".netrc", ".npmrc", ".pypirc"].contains(&name.as_str())
}

/// Ruimer dan `personal`: hier kunnen foto's, gesprekken, wallets of eigen werk in zitten.
/// Geldt niet voor Temp en caches, want daar staan zulke bestanden altijd.
fn maybe_yours(name: &str, folder: bool) -> bool {
    if folder {
        let name = squash(name);
        return ["wallet", "backup", "keystore", "vault"].iter().any(|word| name.contains(word))
            || ["tdata", "leveldb", "indexeddb", "localstorage", "pictures", "photos", "music", "videos", "notes", "mail", "messages"].contains(&name.as_str());
    }
    let name = name.to_lowercase();
    if ["readme", "license", "licence", "changelog", "notice"].iter().any(|word| name.contains(word)) {
        return false;
    }
    let ends = [
        ".avi", ".mov", ".jpg", ".jpeg", ".heic", ".raw", ".cr2", ".nef", ".mp3", ".m4a", ".flac", ".wav", ".md", ".rtf", ".csv", ".eml", ".vcf", ".zip", ".7z",
        ".rar", ".bak", ".db", ".sqlite", ".sqlite3", ".ldb", ".seco", ".wallet", ".keystore", ".jks", ".ai", ".indd", ".xcf", ".kra", ".dwg", ".als", ".flp",
        ".prproj", ".aep", ".vmdk", ".vdi", ".vhdx",
    ];
    ends.iter().any(|e| name.ends_with(e))
}

fn days_ago(time: SystemTime) -> u64 {
    SystemTime::now().duration_since(time).map_or(0, |d| d.as_secs() / 86_400)
}

/// Tijdelijke bestanden van voor dit moment zijn oud: van voor de laatste keer opstarten, en minstens een dag oud.
/// Die dag is voor installaties die na het opstarten nog verder gaan.
fn old_before() -> SystemTime {
    let day = Duration::from_secs(86_400);
    SystemTime::now() - Duration::from_millis(unsafe { GetTickCount64() }).max(day)
}

/// Meet een map, of een los bestand.
pub fn measure(path: &Path) -> Contents {
    let mut contents = Contents::default();
    let mut newest: Option<SystemTime> = None;
    let mut todo = Vec::new();
    let mut count = |contents: &mut Contents, name: &str, meta: &fs::Metadata| {
        if contents.personal.is_none() && personal(name, meta.is_dir()) {
            contents.personal = Some(name.into());
        }
        if contents.yours.is_none() && maybe_yours(name, meta.is_dir()) {
            contents.yours = Some(name.into());
        }
        contents.touched = contents.touched.max(meta.modified().ok()).max(meta.created().ok());
        contents.online += u64::from(is_online(meta));
        if !meta.is_dir() {
            contents.files += 1;
            contents.bytes += meta.len();
            contents.programs += u64::from(name.to_lowercase().ends_with(".exe"));
            newest = newest.max(meta.modified().ok());
        }
    };
    let path = &literal(path);
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => {
            contents.touched = meta.modified().ok().max(meta.created().ok());
            todo.push(path.to_path_buf());
        }
        Ok(meta) => count(&mut contents, &path.file_name().unwrap_or_default().to_string_lossy(), &meta),
        Err(_) => contents.unreadable = 1,
    }
    while let Some(folder) = todo.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            contents.unreadable += 1;
            continue;
        };
        for entry in entries {
            let Ok((entry, meta)) = entry.and_then(|e| e.metadata().map(|m| (e, m))) else {
                contents.unreadable += 1;
                continue;
            };
            if is_link(&meta) {
                contents.links += 1;
                continue;
            }
            count(&mut contents, &entry.file_name().to_string_lossy(), &meta);
            if meta.is_dir() {
                todo.push(entry.path());
            }
        }
    }
    // Een datum in de toekomst telt als vandaag.
    contents.age = newest.map(days_ago);
    contents
}

struct Candidate {
    area: Area,
    root: PathBuf,
    label: String,
    path: PathBuf,
}

fn candidates(areas: &[Area], folders: &[PathBuf], failed: &mut Vec<String>) -> Vec<Candidate> {
    let mut out = Vec::new();
    let mut roots: Vec<(Area, PathBuf)> = areas.iter().filter_map(|&area| Some((area, place(area)?))).collect();
    for folder in folders {
        match custom::check(folder) {
            Ok(root) => {
                roots.extend(custom::inside(&root).into_iter().map(|p| (Area::Custom, p)));
                roots.push((Area::Custom, root));
            }
            Err(_) => failed.push(folder.display().to_string()),
        }
    }
    // Een map die er twee keer in zit, bijvoorbeeld los toegevoegd en als deel van een schijf.
    let mut seen = std::collections::HashSet::new();
    roots.retain(|(_, root)| seen.insert(normal(&root.to_string_lossy())));
    if areas.contains(&Area::Shortcut) {
        for (area, root) in shortcut_folders() {
            for path in shortcuts_in(&root) {
                let Some(inside) = path.strip_prefix(&root).ok().and_then(Path::to_str) else { continue };
                // Openen zou hem uit de cloud ophalen.
                if fs::symlink_metadata(&path).is_ok_and(|meta| is_online(&meta)) {
                    continue;
                }
                out.push(Candidate { area, label: inside.into(), root: root.clone(), path });
            }
        }
    }
    if areas.contains(&Area::Cache) {
        out.extend(caches::all().into_iter().map(|c| Candidate { area: Area::Cache, path: c.path(), root: c.base, label: c.name }));
    }
    for (area, root) in roots {
        let entries = match fs::read_dir(&root) {
            Ok(entries) => entries,
            Err(error) => {
                if error.kind() != std::io::ErrorKind::NotFound {
                    failed.push(root.display().to_string());
                }
                continue;
            }
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if is_link(&meta) || !(meta.is_dir() || area == Area::Temp) {
                continue;
            }
            // Een naam met kapotte tekens kunnen we niet laten zien, dus ook niet aanraken.
            let Ok(label) = entry.file_name().into_string() else { continue };
            if area == Area::Home && !label.starts_with('.') {
                continue;
            }
            let path = entry.path();
            // Binnen Microsoft beoordelen we alleen Edge; de rest is van Windows.
            let edge = path.join("Edge");
            if !matches!(area, Area::Custom | Area::Temp) && label.eq_ignore_ascii_case("Microsoft") && is_edge(&edge.to_string_lossy()) && edge.is_dir() {
                out.push(Candidate { area, root: root.clone(), label: r"Microsoft\Edge".into(), path: edge });
            }
            out.push(Candidate { area, root: root.clone(), label, path });
        }
    }
    out
}

fn look(candidate: &Candidate, facts: &Facts) -> Found {
    let path = candidate.path.to_string_lossy();
    if candidate.area == Area::Temp {
        let contents = measure(&candidate.path);
        let (label, reasons) = judge_temp(&path, facts, &contents, old_before());
        return found(candidate, label, reasons, Some(Contents { age: contents.touched.map(days_ago), ..contents }));
    }
    if matches!(candidate.area, Area::Shortcut | Area::SharedShortcut) {
        let (label, why) = match dead_target(&candidate.path) {
            Some(target) => (Label::Leftover, reason("deadShortcut", target)),
            None => (Label::InUse, reason("shortcutWorks", "")),
        };
        return found(candidate, label, vec![why], Some(measure(&candidate.path)));
    }
    if candidate.area == Area::Cache {
        let contents = measure(&candidate.path);
        let (label, reasons) = match caches::find(&candidate.path) {
            Some(cache) => (Label::Leftover, vec![reason(cache.why(), "")]),
            None => (Label::InUse, vec![reason("missing", "")]),
        };
        return found(candidate, label, reasons, Some(Contents { age: contents.touched.map(days_ago), ..contents }));
    }
    let name = candidate.path.file_name().unwrap_or_default().to_string_lossy();
    let folder = Folder { area: candidate.area, name: &name, path: &path };
    let stays = (!is_edge(&path) && stays(candidate.area, &name)) || !keep(&folder, facts).is_empty();
    let contents = if stays { None } else { Some(Contents { game: game_in(candidate.area, &candidate.path), ..measure(&candidate.path) }) };
    let (label, reasons) = judge(&folder, facts, contents.as_ref().unwrap_or(&Contents::default()));
    found(candidate, label, reasons, contents)
}

fn found(candidate: &Candidate, label: Label, reasons: Vec<Reason>, contents: Option<Contents>) -> Found {
    let (files, age) = (contents.as_ref().map(|c| c.files), contents.as_ref().and_then(|c| c.age));
    Found {
        area: candidate.area,
        sure: !shared(candidate.area) && sure(candidate.area, label, files),
        root: candidate.root.clone(),
        name: candidate.label.clone(),
        path: candidate.path.clone(),
        label,
        reasons,
        bytes: contents.as_ref().map(|c| c.bytes),
        files,
        age,
        kept: false,
        touched: contents.as_ref().and_then(|c| c.touched),
        program: String::new(),
    }
}

/// Dezelfde map nog eens beoordelen, vlak voor het weggooien.
pub fn look_again(found: &Found, facts: &Facts) -> Found {
    look(&Candidate { area: found.area, root: found.root.clone(), label: found.name.clone(), path: found.path.clone() }, facts)
}

/// Wat je altijd wilt houden, mag ook niet mee met de map waar het in zit.
pub fn keep_kept(found: &mut Found, kept: &[String]) {
    let path = normal(&found.path.to_string_lossy());
    found.kept = kept.contains(&path);
    if !found.kept
        && let Some(near) = kept.iter().find(|k| within(k, &path) || within(&path, k))
    {
        (found.label, found.reasons, found.sure) = (Label::InUse, vec![reason("keptInside", near)], false);
    }
}

/// Met eigen mappen kan iets er ook los in staan. Moet dat blijven, dan blijft de map eromheen ook.
fn stay_whole(found: &mut [Found]) {
    let fixed: Vec<String> = found.iter().filter(|f| matches!(f.label, Label::InUse | Label::Protected)).map(|f| normal(&f.path.to_string_lossy())).collect();
    for f in found.iter_mut().filter(|f| matches!(f.label, Label::Leftover | Label::Doubt)) {
        let path = normal(&f.path.to_string_lossy());
        if let Some(inside) = fixed.iter().find(|p| within(p, &path)) {
            (f.label, f.reasons, f.sure) = (Label::InUse, vec![reason("holdsOther", inside)], false);
        }
    }
}

pub fn scan(areas: &[Area], folders: &[PathBuf], kept: &[String], progress: impl Fn(usize, usize) + Sync) -> Report {
    let facts = Facts::collect();
    let mut failed: Vec<String> = facts.failed.iter().map(|f| f.to_string()).collect();
    let candidates = candidates(areas, folders, &mut failed);
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let found = Mutex::new(Vec::with_capacity(candidates.len()));
    // Niet meer dan vier tegelijk, zodat de laptop bruikbaar blijft.
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get().div_ceil(2)).min(4);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(candidate) = candidates.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut result = look(candidate, &facts);
                    keep_kept(&mut result, kept);
                    found.lock().unwrap().push(result);
                    progress(done.fetch_add(1, Ordering::Relaxed) + 1, candidates.len());
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap();
    stay_whole(&mut found);
    families::sort_out(&mut found);
    // Een lege cache is al schoon.
    found.retain(|f| f.area != Area::Cache || f.files != Some(0));
    // Snelkoppelingen die het doen, hoeven niet in beeld.
    found.retain(|f| !matches!(f.area, Area::Shortcut | Area::SharedShortcut) || f.label != Label::InUse);
    found.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    // De lijst van Windows hoort bij de schijf van Windows.
    let ghosts = if areas.is_empty() { Vec::new() } else { facts.ghosts() };
    Report { found, ghosts, failed }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_things() {
        for name in ["saves", "scenes", "SaveGames", "SAVEDGAMES", "Saved Games", "save_games", "76561190000000000", "Screenshots", ".git", ".aws", ".claude", ".tauri"] {
            assert!(personal(name, true), "{name}");
        }
        for name in ["ER0000.sl2", "Bookmarks", "Login Data", "id_rsa", "cv.docx"] {
            assert!(personal(name, false), "{name}");
        }
        assert!(personal("userdata", true) && !personal("User Data", true));
        assert!(!personal("cache", true));
        assert!(!personal("data_0", false));
    }

    #[test]
    fn measures_without_following_links() {
        let root = std::env::temp_dir().join(format!("cleanup-test-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        fs::create_dir_all(a.join("sub")).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("sub/x.bin"), [0; 100]).unwrap();
        fs::write(b.join("geheim.docx"), [0; 5000]).unwrap();
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(a.join("link")).arg(&b).output().unwrap();
        let contents = measure(&a);
        // Alleen onze eigen testmap: eerst de link zelf weg, dan de rest.
        let _ = fs::remove_dir(a.join("link"));
        fs::remove_dir_all(&root).unwrap();
        assert!(made.status.success());
        assert_eq!((contents.files, contents.bytes, contents.links), (1, 100, 1));
        assert_eq!(contents.personal, None);
        assert_eq!(contents.age, Some(0));
    }

    #[test]
    fn a_single_file_and_its_dates() {
        use std::os::windows::fs::FileTimesExt;
        let file = std::env::temp_dir().join(format!("cleanup-los-{}.docx", std::process::id()));
        fs::write(&file, "abc").unwrap();
        let old = SystemTime::now() - Duration::from_secs(900 * 86_400);
        let set = |times| fs::File::options().write(true).open(&file).unwrap().set_times(times).unwrap();
        // Net uitgepakt: oude wijzigingsdatum, maar pas gemaakt.
        set(fs::FileTimes::new().set_modified(old));
        let unpacked = measure(&file);
        set(fs::FileTimes::new().set_modified(old).set_created(old));
        let really_old = measure(&file);
        fs::remove_file(&file).unwrap();
        assert_eq!((unpacked.files, unpacked.bytes, unpacked.age), (1, 3, Some(900)));
        assert!(unpacked.personal.is_some());
        assert!(unpacked.touched.unwrap() > old_before());
        assert!(really_old.touched.unwrap() < old_before());
        assert_eq!(measure(&file).unreadable, 1);
    }

    /// Kijkt naar deze laptop: cargo test laptop -- --ignored --nocapture
    #[test]
    #[ignore]
    fn laptop() {
        let start = std::time::Instant::now();
        let areas = [Area::Roaming, Area::Local, Area::LocalPrograms, Area::LocalLow, Area::ProgramData, Area::ProgramFiles, Area::ProgramFilesX86, Area::CommonFiles, Area::Temp, Area::Cache, Area::Home, Area::Shortcut];
        let report = scan(&areas, &custom::drives(), &[], |_, _| {});
        for label in [Label::Leftover, Label::Doubt, Label::InUse, Label::Protected] {
            println!("\n== {label:?}");
            for f in report.found.iter().filter(|f| f.label == label) {
                let why: Vec<String> = f.reasons.iter().map(|r| format!("{}:{}", r.kind, r.detail)).collect();
                println!("{:?} {} {} | {} MB | {:?} d | {}", f.area, f.root.display(), f.name, f.bytes.unwrap_or(0) / 1_000_000, f.age, why.join("; "));
            }
        }
        let mut groups: std::collections::BTreeMap<&str, Vec<String>> = Default::default();
        for f in report.found.iter().filter(|f| !f.program.is_empty()) {
            groups.entry(&f.program).or_default().push(format!("{} [{:?}]", f.name, f.label));
        }
        for (name, all) in groups.iter().filter(|(_, all)| all.len() > 1) {
            println!("GROEP {name} | {}", all.join(", "));
        }
        println!("\n== Spook {:#?}\nmislukt {:?}\n{:?}", report.ghosts, report.failed, start.elapsed());
    }
}

#[cfg(test)]
mod hard_cases {
    use super::*;
    use crate::facts::Trace;
    use std::os::windows::fs::FileTimesExt;

    fn sandbox(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("cleanup-attack-{name}-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn old(root: &Path, file: &str) {
        let file = root.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "nep").unwrap();
        let old = SystemTime::now() - Duration::from_secs(400 * 86_400);
        fs::File::options().write(true).open(&file).unwrap().set_times(fs::FileTimes::new().set_modified(old).set_created(old)).unwrap();
    }

    fn dead(path: &str) -> Facts {
        Facts { traces: vec![Trace { name: String::new(), path: normal(path), alive: false }], ..Default::default() }
    }

    fn see(area: Area, root: &Path, name: &str, facts: &Facts) -> Found {
        look(&Candidate { area, root: root.into(), label: name.into(), path: root.join(name) }, facts)
    }

    #[test]
    fn wallets_chats_and_backups_never_go_with_one_click() {
        let root = sandbox("geheim");
        let cases = [
            ("Exodus", r"exodus.wallet\seed.seco"),
            ("Signal", r"sql\db.sqlite"),
            ("Telegram Desktop", r"tdata\key_datas"),
            ("Authy Desktop", r"Local Storage\leveldb\000003.log"),
            ("iMazing", r"Backup\00008030\Manifest.db"),
            ("Obsidian Vault", r"dagboek\2024.md"),
            ("PhotoTool", r"Pictures\vakantie.jpg"),
        ];
        let wrong: Vec<String> = cases
            .iter()
            .filter_map(|(name, file)| {
                old(&root.join(name), file);
                let found = see(Area::Roaming, &root, name, &dead(&format!(r"C:\Program Files\{name}\{name}.exe")));
                (found.label == Label::Leftover).then(|| format!("{name}\\{file}: Leftover, sure={}", found.sure))
            })
            .collect();
        fs::remove_dir_all(&root).unwrap();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn your_own_folder_with_photos_is_not_a_leftover_because_a_tool_in_it_is_gone() {
        let root = sandbox("eigen");
        for i in 0..20 {
            old(&root.join("Familie"), &format!("foto{i}.jpg"));
        }
        old(&root.join("Familie"), "brief.txt");
        let facts = dead(&root.join(r"Familie\hulpje\convert.exe").to_string_lossy());
        let found = see(Area::Custom, &root, "Familie", &facts);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(found.label, Label::Doubt, "{:?}", found.reasons);
    }

    #[test]
    fn an_empty_folder_made_just_now_is_not_sure() {
        let root = sandbox("leeg");
        fs::create_dir_all(root.join(r"Zqxnieuw\Plugins")).unwrap();
        let found = see(Area::Local, &root, "Zqxnieuw", &Facts::default());
        fs::remove_dir_all(&root).unwrap();
        assert!(!found.sure, "{:?} {:?}", found.label, found.reasons);
    }

    /// Een verwijderde installer is geen bewijs, en van een schijf die er niet is weten we niets.
    #[test]
    fn a_deleted_installer_does_not_prove_that_a_portable_program_is_gone() {
        let root = sandbox("installer");
        old(&root.join("Blender"), "startup.dat");
        let found = see(Area::Roaming, &root, "Blender", &dead(r"C:\Users\ik\Downloads\blender-4.0-setup.exe"));
        fs::remove_dir_all(&root).unwrap();
        assert!(!found.sure, "{:?} {:?}", found.label, found.reasons);
    }

    #[test]
    fn a_file_that_is_only_online_gives_doubt() {
        let root = sandbox("online");
        old(&root.join("Zqx"), "a.bin");
        std::process::Command::new("attrib").arg("+O").arg(root.join(r"Zqx\a.bin")).output().unwrap();
        let offline = fs::metadata(root.join(r"Zqx\a.bin")).unwrap().file_attributes() & 0x1000 != 0;
        let found = see(Area::Roaming, &root, "Zqx", &dead(r"C:\Program Files\Zqx\zqx.exe"));
        fs::remove_dir_all(&root).unwrap();
        assert!(offline);
        assert_eq!(found.label, Label::Doubt, "{:?}", found.reasons);
    }

    #[test]
    fn a_folder_with_a_dot_at_the_end_is_really_opened() {
        let root = sandbox("punt-eind");
        old(&root.join("Zqx"), r"sub\a.bin");
        let hidden = PathBuf::from(format!(r"\\?\{}\Zqx\sub.", root.display()));
        fs::create_dir(&hidden).unwrap();
        fs::write(hidden.join("id_rsa"), "nep").unwrap();
        let contents = measure(&root.join("Zqx"));
        fs::remove_dir_all(format!(r"\\?\{}", root.display())).unwrap();
        assert!(contents.personal.is_some() || contents.unreadable > 0, "{contents:?}");
    }

    #[test]
    fn what_you_always_keep_stays_with_its_parent() {
        let make = |path: &str| Found { area: Area::Custom, root: r"C:\x".into(), name: "a".into(), path: path.into(), label: Label::Leftover, reasons: vec![], bytes: None, files: None, age: None, kept: false, sure: true, touched: None, program: String::new() };
        let kept = [r"c:\x\a\b".to_string()];
        let see = |path: &str| {
            let mut found = make(path);
            keep_kept(&mut found, &kept);
            (found.kept, found.label, found.sure)
        };
        assert_eq!(see(r"C:\x\a\B"), (true, Label::Leftover, true));
        assert_eq!(see(r"C:\x\a"), (false, Label::InUse, false));
        assert_eq!(see(r"C:\x\a\b\c"), (false, Label::InUse, false));
        assert_eq!(see(r"C:\x\ab"), (false, Label::Leftover, true));
        // Ook iets beschermds in een map houdt die map tegen.
        let mut all = [make(r"C:\x\a"), Found { label: Label::Protected, ..make(r"C:\x\a\Downloads") }, make(r"C:\x\b")];
        stay_whole(&mut all);
        assert_eq!(all.map(|f| f.label), [Label::InUse, Label::Protected, Label::Leftover]);
    }
}
