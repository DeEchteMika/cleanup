//! Verzamelt wat Windows weet over programma's. Alles hier leest alleen.

use crate::{
    judge::Area,
    names::{normal, paths_in, within},
};
use serde::Serialize;
use std::{collections::HashSet, fs, io, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command};
use windows::{
    Win32::{
        Foundation::CloseHandle,
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, STGM_READ},
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
            Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        },
        UI::Shell::{IShellLinkW, SLGP_RAWPATH, SLR_NO_UI, SLR_NOSEARCH, SLR_NOUPDATE, ShellLink},
    },
    core::{HSTRING, Interface, PWSTR},
};
use winreg::{
    HKEY, RegKey,
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
};

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub name: String,
    pub publisher: String,
    /// Bekende paden buiten Windows zelf.
    pub paths: Vec<String>,
    /// Staat in de lijst van Windows, maar het programma is er niet meer.
    pub ghost: bool,
}

/// Iets in Windows dat naar een bestand wijst: een dienst, snelkoppeling, taak...
#[derive(Clone, Debug)]
pub struct Reference {
    pub kind: &'static str,
    pub name: String,
    pub target: String,
    pub alive: bool,
}

/// Een programma dat ooit gestart is.
#[derive(Clone, Debug)]
pub struct Trace {
    pub name: String,
    pub path: String,
    pub alive: bool,
}

#[derive(Default, Debug)]
pub struct Facts {
    pub programs: Vec<Program>,
    pub packages: Vec<String>,
    pub references: Vec<Reference>,
    pub traces: Vec<Trace>,
    pub running: Vec<String>,
    /// Bronnen die niet gelezen konden worden. Dan is niets meer "waarschijnlijk een rest".
    pub failed: Vec<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Ghost {
    pub name: String,
    pub publisher: String,
    pub missing: Option<String>,
}

const UNINSTALL: &str = r"Microsoft\Windows\CurrentVersion\Uninstall";

fn variable(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

fn expand(text: &str) -> String {
    let parts: Vec<&str> = text.split('%').collect();
    let mut out = String::from(parts[0]);
    let mut i = 1;
    while i < parts.len() {
        match (i + 1 < parts.len()).then(|| std::env::var(parts[i]).ok()).flatten() {
            Some(value) => {
                out.push_str(&value);
                out.push_str(parts[i + 1]);
                i += 2;
            }
            None => {
                out.push('%');
                out.push_str(parts[i]);
                i += 1;
            }
        }
    }
    out
}

fn in_windows(path: &str) -> bool {
    within(path, &normal(&variable("SystemRoot")))
}

/// Alleen op de schijf van Windows bewijst een ontbrekend bestand iets. Bij andere schijven kan er
/// niets, of juist een andere schijf, onder dezelfde letter hangen: dan is het None.
fn alive(path: &str) -> Option<bool> {
    match Path::new(path).try_exists() {
        Ok(true) => Some(true),
        Ok(false) => path.starts_with(&variable("SystemDrive").to_lowercase()).then_some(false),
        // Geen toegang betekent dat er waarschijnlijk iets staat.
        Err(_) => Some(true),
    }
}

/// Korte namen zoals PROGRA~1 voluit schrijven.
fn full(path: String) -> String {
    if !path.contains('~') {
        return path;
    }
    fs::canonicalize(&path).map(|p| normal(&p.to_string_lossy())).unwrap_or(path)
}

fn paths(text: &str) -> Vec<String> {
    paths_in(&expand(text)).into_iter().map(full).collect()
}

/// Een sleutel die niet bestaat is prima, een sleutel die we niet mogen lezen niet.
fn key(root: HKEY, path: &str) -> io::Result<Option<RegKey>> {
    match RegKey::predef(root).open_subkey(path) {
        Ok(key) => Ok(Some(key)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn text(key: &RegKey, name: &str) -> String {
    key.get_value::<String, _>(name).unwrap_or_default().trim_end_matches('\0').trim().to_string()
}

fn program(entry: &RegKey) -> Option<Program> {
    let name = text(entry, "DisplayName");
    if name.is_empty() {
        return None;
    }
    let uninstall = text(entry, "UninstallString");
    let mut found = Vec::new();
    let place = expand(&text(entry, "InstallLocation"));
    let place = normal(&place);
    if place.len() > 3 {
        found.push(full(place));
    }
    for value in [&text(entry, "DisplayIcon"), &uninstall] {
        found.extend(paths(value));
    }
    found.retain(|p| !in_windows(p));
    let msi = entry.get_value::<u32, _>("WindowsInstaller").unwrap_or(0) == 1 || uninstall.to_lowercase().contains("msiexec");
    Some(Program { ghost: !msi && ghost(&uninstall, &found.iter().map(|p| alive(p)).collect::<Vec<_>>()), name, publisher: text(entry, "Publisher"), paths: found })
}

/// Alleen een spookvermelding als elk bekend pad echt weg is.
fn ghost(uninstall: &str, found: &[Option<bool>]) -> bool {
    if found.is_empty() {
        let command = uninstall.trim_start_matches('"').to_lowercase();
        return ["cmd ", "cmd.exe", "reg ", "reg.exe"].iter().any(|c| command.starts_with(c));
    }
    found.iter().all(|state| *state == Some(false))
}

fn programs() -> io::Result<Vec<Program>> {
    let mut all = Vec::new();
    for (root, base) in [(HKEY_LOCAL_MACHINE, "SOFTWARE"), (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node"), (HKEY_CURRENT_USER, "SOFTWARE")] {
        let Some(list) = key(root, &format!(r"{base}\{UNINSTALL}"))? else { continue };
        for id in list.enum_keys() {
            all.extend(program(&list.open_subkey(id?)?));
        }
    }
    // Zonder één programma klopt er iets niet.
    if all.is_empty() { Err(io::Error::other("geen programma's")) } else { Ok(all) }
}

fn packages() -> io::Result<Vec<String>> {
    let path = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    let list = key(HKEY_CURRENT_USER, path)?.ok_or_else(|| io::Error::other("geen Store-apps"))?;
    let mut names = HashSet::new();
    for id in list.enum_keys() {
        // Naam_versie_platform__uitgever
        names.insert(id?.split('_').next().unwrap_or_default().to_string());
    }
    Ok(names.into_iter().collect())
}

fn refer(out: &mut Vec<Reference>, kind: &'static str, name: &str, value: &str) {
    for target in paths(value) {
        if let (false, Some(alive)) = (in_windows(&target), alive(&target)) {
            out.push(Reference { kind, name: name.to_string(), target, alive });
        }
    }
}

fn services() -> io::Result<Vec<Reference>> {
    let mut out = Vec::new();
    let list = key(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Services")?.ok_or_else(|| io::Error::other("geen diensten"))?;
    for id in list.enum_keys() {
        let id = id?;
        // Een enkele beveiligde dienst is niet te lezen; die is van Windows of een virusscanner.
        let Ok(service) = list.open_subkey(&id) else { continue };
        refer(&mut out, "service", &id, &text(&service, "ImagePath"));
    }
    Ok(out)
}

fn startup() -> io::Result<Vec<Reference>> {
    let mut out = Vec::new();
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for base in ["SOFTWARE", r"SOFTWARE\WOW6432Node"] {
            for run in ["Run", "RunOnce"] {
                let Some(list) = key(root, &format!(r"{base}\Microsoft\Windows\CurrentVersion\{run}"))? else { continue };
                for value in list.enum_values() {
                    let (name, _) = value?;
                    refer(&mut out, "startup", &name, &text(&list, &name));
                }
            }
            if let Some(list) = key(root, &format!(r"{base}\Microsoft\Windows\CurrentVersion\App Paths"))? {
                for id in list.enum_keys() {
                    let id = id?;
                    if let Ok(entry) = list.open_subkey(&id) {
                        refer(&mut out, "appPath", &id, &text(&entry, ""));
                    }
                }
            }
        }
    }
    Ok(out)
}

/// Onderdelen die programma's bij Windows aanmelden, zoals een regel in het rechtermuisknopmenu.
fn components() -> io::Result<Vec<Reference>> {
    let mut out = Vec::new();
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for path in [r"SOFTWARE\Classes\CLSID", r"SOFTWARE\Classes\WOW6432Node\CLSID"] {
            let Some(list) = key(root, path)? else { continue };
            for id in list.enum_keys() {
                let id = id?;
                for server in ["InprocServer32", "LocalServer32"] {
                    if let Ok(entry) = list.open_subkey(format!(r"{id}\{server}")) {
                        refer(&mut out, "component", &id, &text(&entry, ""));
                    }
                }
            }
        }
    }
    Ok(out)
}

fn search_path() -> io::Result<Vec<Reference>> {
    let mut out = Vec::new();
    for (root, path) in [(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment"), (HKEY_CURRENT_USER, "Environment")] {
        let Some(list) = key(root, path)? else { continue };
        for value in list.enum_values() {
            let (name, _) = value?;
            for part in text(&list, &name).split(';') {
                refer(&mut out, "path", &name, part);
            }
        }
    }
    Ok(out)
}

fn tasks() -> io::Result<Vec<Reference>> {
    const NO_WINDOW: u32 = 0x0800_0000;
    let tool = format!(r"{}\System32\schtasks.exe", variable("SystemRoot"));
    let output = Command::new(tool).args(["/query", "/xml", "ONE"]).creation_flags(NO_WINDOW).output()?;
    let xml = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() || !xml.contains("<Task ") {
        return Err(io::Error::other("geen taken"));
    }
    Ok(tasks_from(&xml))
}

fn tasks_from(xml: &str) -> Vec<Reference> {
    let mut out = Vec::new();
    for tag in ["Command", "Arguments", "WorkingDirectory"] {
        for part in xml.split(&format!("<{tag}>")).skip(1) {
            let value = part.split("</").next().unwrap_or_default();
            let value = value.replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&");
            refer(&mut out, "task", "", &value);
        }
    }
    out
}

/// Waar snelkoppelingen staan die je zelf ziet: van jou, en van alle gebruikers samen.
pub fn shortcut_folders() -> Vec<(Area, PathBuf)> {
    let user = variable("USERPROFILE");
    let start = r"Microsoft\Windows\Start Menu";
    [
        (Area::Shortcut, format!(r"{user}\Desktop")),
        (Area::Shortcut, format!(r"{user}\OneDrive\Desktop")),
        (Area::Shortcut, format!(r"{user}\OneDrive\Bureaublad")),
        (Area::Shortcut, format!(r"{}\{start}", variable("APPDATA"))),
        (Area::SharedShortcut, format!(r"{}\Desktop", variable("PUBLIC"))),
        (Area::SharedShortcut, format!(r"{}\{start}", variable("ProgramData"))),
    ]
    .into_iter()
    .map(|(area, folder)| (area, folder.into()))
    .collect()
}

/// Het doel van een snelkoppeling als dat echt weg is. Bij twijfel None.
pub fn dead_target(file: &Path) -> Option<String> {
    unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = (|| -> windows::core::Result<Option<String>> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.cast::<IPersistFile>()?.Load(&HSTRING::from(file), STGM_READ)?;
            let target = || -> windows::core::Result<String> {
                let mut buffer = [0u16; 1024];
                link.GetPath(&mut buffer, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
                Ok(normal(&expand(&until_zero(&buffer))))
            };
            let before = target()?;
            if !gone(&before) {
                return Ok(None);
            }
            // Is het doel hernoemd of verplaatst, dan vindt Windows het bij het openen vaak zelf terug.
            link.Resolve(Default::default(), (SLR_NO_UI.0 | SLR_NOUPDATE.0 | SLR_NOSEARCH.0) as u32)?;
            Ok(gone(&target()?).then_some(before))
        })();
        if started.is_ok() {
            CoUninitialize();
        }
        result.ok().flatten()
    }
}

/// Zonder doel (Configuratiescherm, een Store-app) of op een andere schijf weten we het niet.
fn gone(target: &str) -> bool {
    if target.as_bytes().get(1..3) != Some(b":\\") || in_windows(target) || alive(target) != Some(false) {
        return false;
    }
    // Oude installaties schrijven soms de verkeerde van de twee Program Files op.
    let (long, short) = (r"\program files (x86)\", r"\program files\");
    let other = if target.contains(long) { target.replace(long, short) } else { target.replace(short, long) };
    alive(&other) == Some(false)
}

/// Alle snelkoppelingen in een map en de mappen daarin.
pub fn shortcuts_in(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    links(folder, 0, &mut files);
    files
}

fn shortcuts() -> io::Result<Vec<Reference>> {
    let quick = format!(r"{}\Microsoft\Internet Explorer\Quick Launch", variable("APPDATA"));
    let folders = shortcut_folders().into_iter().map(|(_, folder)| folder).chain([quick.into()]);
    let files: Vec<PathBuf> = folders.flat_map(|folder| shortcuts_in(&folder)).collect();
    let mut out = Vec::new();
    unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = (|| -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file: IPersistFile = link.cast()?;
            for path in &files {
                if file.Load(&HSTRING::from(path.as_path()), STGM_READ).is_err() {
                    continue;
                }
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                let mut buffer = [0u16; 1024];
                if link.GetPath(&mut buffer, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).is_ok() {
                    refer(&mut out, "shortcut", &name, &until_zero(&buffer));
                }
                // Discord en andere apps starten via Update.exe; de rest staat in de argumenten.
                let mut buffer = [0u16; 1024];
                if link.GetArguments(&mut buffer).is_ok() {
                    refer(&mut out, "shortcut", &name, &until_zero(&buffer));
                }
            }
            Ok(())
        })();
        if started.is_ok() {
            CoUninitialize();
        }
        result.map_err(io::Error::other)?;
    }
    Ok(out)
}

fn until_zero(buffer: &[u16]) -> String {
    String::from_utf16_lossy(&buffer[..buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len())])
}

fn links(folder: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() && depth < 5 => links(&path, depth + 1, out),
            Ok(kind) if kind.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) => out.push(path),
            _ => {}
        }
    }
}

/// Windows onthoudt welke programma's je ooit gestart hebt.
fn traces() -> io::Result<Vec<Trace>> {
    let mut out: Vec<Trace> = Vec::new();
    let mut seen = HashSet::new();
    let lists = [
        r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache",
        r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Compatibility Assistant\Store",
    ];
    for path in lists {
        let Some(list) = key(HKEY_CURRENT_USER, path)? else { continue };
        for value in list.enum_values() {
            let (name, _) = value?;
            let friendly = if name.ends_with(".FriendlyAppName") { text(&list, &name) } else { String::new() };
            for path in paths(&name) {
                if in_windows(&path) || !path.ends_with(".exe") {
                    continue;
                }
                if !seen.insert(path.clone()) {
                    if let Some(known) = out.iter_mut().find(|t| t.path == path && t.name.is_empty()) {
                        known.name = friendly.clone();
                    }
                    continue;
                }
                if let Some(alive) = alive(&path) {
                    out.push(Trace { name: friendly.clone(), path, alive });
                }
            }
        }
    }
    Ok(out)
}

fn running() -> io::Result<Vec<String>> {
    let mut out = HashSet::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(io::Error::other)?;
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            if let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, entry.th32ProcessID) {
                let mut buffer = [0u16; 2048];
                let mut length = buffer.len() as u32;
                if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length).is_ok() {
                    let path = normal(&String::from_utf16_lossy(&buffer[..length as usize]));
                    if !in_windows(&path) {
                        out.insert(full(path));
                    }
                }
                let _ = CloseHandle(process);
            }
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    if out.is_empty() { Err(io::Error::other("geen processen")) } else { Ok(out.into_iter().collect()) }
}

impl Facts {
    pub fn collect() -> Facts {
        let mut facts = Facts::default();
        std::thread::scope(|scope| {
            // De bronnen staan los van elkaar, dus ze mogen tegelijk.
            let programs = scope.spawn(programs);
            let packages = scope.spawn(packages);
            let traces = scope.spawn(traces);
            let running = scope.spawn(running);
            type Source = fn() -> io::Result<Vec<Reference>>;
            let sources: [(&'static str, Source); 6] =
                [("services", services), ("startup", startup), ("components", components), ("path", search_path), ("tasks", tasks), ("shortcuts", shortcuts)];
            let sources = sources.map(|(name, source)| (name, scope.spawn(source)));

            fn take<T: Default>(failed: &mut Vec<&'static str>, name: &'static str, result: std::thread::Result<io::Result<T>>) -> T {
                match result {
                    Ok(Ok(value)) => value,
                    _ => {
                        failed.push(name);
                        T::default()
                    }
                }
            }
            facts.programs = take(&mut facts.failed, "programs", programs.join());
            facts.packages = take(&mut facts.failed, "packages", packages.join());
            facts.traces = take(&mut facts.failed, "traces", traces.join());
            facts.running = take(&mut facts.failed, "running", running.join());
            for (name, source) in sources {
                let found = take(&mut facts.failed, name, source.join());
                facts.references.extend(found);
            }
        });
        facts
    }

    pub fn ghosts(&self) -> Vec<Ghost> {
        let mut ghosts: Vec<Ghost> = self
            .programs
            .iter()
            .filter(|p| p.ghost)
            .map(|p| Ghost { name: p.name.clone(), publisher: p.publisher.clone(), missing: p.paths.first().cloned() })
            .collect();
        ghosts.sort_by_key(|g| g.name.to_lowercase());
        ghosts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghost_entries() {
        // searcharchiver: geen enkel pad, en alleen een opdracht om de vermelding te wissen
        assert!(ghost("cmd.exe /c reg delete HKCU\\x /f & start msedge https://x", &[]));
        assert!(ghost("\"C:\\weg\\uninstall.exe\"", &[Some(false), Some(false)]));
        assert!(!ghost("\"C:\\weg\\uninstall.exe\"", &[Some(false), Some(true)]));
        // Een losse schijf die nu niet aangesloten is
        assert!(!ghost("\"E:\\spel\\uninstall.exe\"", &[None]));
        assert!(!ghost("rundll32.exe dfshim.dll,ShArpMaintain x", &[]));
        assert!(!ghost("", &[]));
    }

    #[test]
    fn unknown_variables_stay() {
        assert_eq!(expand("a %BESTAAT_NIET% b"), "a %BESTAAT_NIET% b");
        assert_eq!(expand(r"%SystemRoot%\x"), format!(r"{}\x", variable("SystemRoot")));
        assert_eq!(expand("100%"), "100%");
    }

    #[test]
    fn only_the_windows_drive_proves_that_something_is_gone() {
        let system = variable("SystemDrive").to_lowercase();
        for drive in ('d'..='z').map(|d| format!("{d}:")).filter(|d| *d != system) {
            assert_eq!(alive(&format!(r"{drive}\bestaat-echt-niet\x.exe")), None);
        }
        assert_eq!(alive(&format!(r"{system}\bestaat-echt-niet\x.exe")), Some(false));
    }
}
