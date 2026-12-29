//! Mappen die je zelf aan de lijst toevoegt. We kijken naar de mappen die daarin staan.
//! Te ruime keuzes en mappen van Windows worden geweigerd, bij het toevoegen, bij elke scan en vlak voor het weggooien.

use crate::{
    judge::{Area, Reason, protected, reason, secret},
    names::{normal, within},
    scan::{is_link, place},
};
use std::{
    fs,
    path::{Path, PathBuf},
};
use windows::{
    Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives},
    core::HSTRING,
};

#[derive(serde::Serialize)]
pub struct Drive {
    path: PathBuf,
    /// Hier staat Windows op. Daarvan kijken we alleen op de vaste plekken, niet naar alle mappen.
    windows: bool,
}

/// Alle vaste schijven. Usb-sticks en netwerkschijven horen hier niet bij.
pub fn all_drives() -> Vec<Drive> {
    let windows = normal(&std::env::var("SystemDrive").unwrap_or_default());
    let drives = fixed().into_iter().map(|path| Drive { windows: normal(&path.to_string_lossy()) == windows, path });
    drives.filter(|d| d.windows || check(&d.path).is_ok()).collect()
}

/// Schijven naast die van Windows: daar kijken we naar alle mappen.
pub fn drives() -> Vec<PathBuf> {
    all_drives().into_iter().filter(|d| !d.windows).map(|d| d.path).collect()
}

fn fixed() -> Vec<PathBuf> {
    const FIXED: u32 = 3;
    let all = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|n| all & (1 << n) != 0)
        .map(|n| format!(r"{}:\", char::from(b'A' + n)))
        .filter(|drive| unsafe { GetDriveTypeW(&HSTRING::from(drive)) } == FIXED)
        .map(PathBuf::from)
        .collect()
}

/// Van een hele schijf kijken we ook in Program Files.
pub fn inside(root: &Path) -> Vec<PathBuf> {
    if root.parent().is_some() {
        return Vec::new();
    }
    ["Program Files", "Program Files (x86)"].iter().filter_map(|name| check(&root.join(name)).ok()).collect()
}

/// Het echte pad als de map mag, anders de reden waarom niet.
pub fn check(path: &Path) -> Result<PathBuf, Reason> {
    let missing = |_| reason("missing", "");
    let real = fs::canonicalize(path).map_err(missing)?;
    let real = real.to_string_lossy();
    let Some(real) = real.strip_prefix(r"\\?\").filter(|p| p.as_bytes().get(1) == Some(&b':')) else {
        return Err(reason("network", ""));
    };
    let meta = fs::symlink_metadata(path).map_err(missing)?;
    let folder = normal(real);
    // Via een link kom je ergens anders uit dan je denkt.
    if !meta.is_dir() || is_link(&meta) || folder.trim_end_matches('\\') != normal(&path.to_string_lossy()).trim_end_matches('\\') {
        return Err(reason("moved", ""));
    }
    let env = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(|v| normal(&v.to_string_lossy()));
    let home = env("USERPROFILE").ok_or(reason("notAllowed", ""))?;
    let system: Vec<String> = ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"].into_iter().filter_map(env).collect();
    judge(&folder, &home, &system, &listed())?;
    Ok(PathBuf::from(real))
}

/// De plekken die al vast in de lijst staan.
fn listed() -> Vec<String> {
    [Area::Roaming, Area::Local, Area::LocalPrograms, Area::LocalLow].into_iter().filter_map(place).map(|p| normal(&p.to_string_lossy())).collect()
}

fn judge(folder: &str, home: &str, system: &[String], listed: &[String]) -> Result<(), Reason> {
    let folder = folder.trim_end_matches('\\');
    if listed.iter().any(|p| p == folder) {
        return Err(reason("alreadyListed", ""));
    }
    if system.iter().any(|p| within(folder, p)) || folder.split('\\').any(|part| part.starts_with('$') || part == "system volume information" || secret(part)) {
        return Err(reason("systemFolder", ""));
    }
    // Een map waar Windows, je gebruikersmap of AppData in zit, zoals C:\ of C:\Users.
    if system.iter().chain(listed).any(|p| within(p, folder)) || within(home, folder) {
        return Err(reason("tooBroad", ""));
    }
    // De mappen van andere gebruikers.
    let users = home.rsplit_once('\\').map_or("", |(users, _)| users);
    if within(folder, users) && !within(folder, home) {
        return Err(reason("systemFolder", ""));
    }
    // In AppData staan ook onderdelen van Windows, zoals Microsoft en Packages.
    let data = format!(r"{home}\appdata");
    if within(folder, &data) && folder[data.len()..].split('\\').any(protected) {
        return Err(reason("systemFolder", ""));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(folder: &str) -> &'static str {
        let system = [r"c:\windows", r"c:\program files", r"c:\program files (x86)", r"c:\programdata"].map(String::from);
        let listed = [r"c:\users\ik\appdata\roaming", r"c:\users\ik\appdata\local"].map(String::from);
        judge(folder, r"c:\users\ik", &system, &listed).map_or_else(|r| r.kind, |_| "ok")
    }

    #[test]
    fn broad_and_windows_folders_are_refused() {
        for folder in [r"c:\", "c:", r"c:\users", r"c:\users\ik", r"c:\users\ik\appdata"] {
            assert_eq!(kind(folder), "tooBroad", "{folder}");
        }
        for folder in [
            r"c:\windows",
            r"c:\windows\system32",
            r"c:\program files\iets",
            r"c:\programdata",
            r"c:\users\ander",
            r"c:\users\public\documents",
            r"c:\users\ik\appdata\local\microsoft",
            r"c:\users\ik\appdata\local\microsoft\windows",
            r"c:\users\ik\appdata\local\packages",
            r"g:\$recycle.bin",
            r"g:\system volume information",
            r"c:\users\ik\.ssh",
            r"c:\users\ik\.claude\projects",
            r"g:\kopie\.ssh",
        ] {
            assert_eq!(kind(folder), "systemFolder", "{folder}");
        }
        assert_eq!(kind(r"c:\users\ik\appdata\local"), "alreadyListed");
    }

    #[test]
    fn your_own_folders_are_fine() {
        for folder in [r"g:\", r"g:\games", r"c:\games", r"c:\users\ik\documents\my games", r"c:\users\ik\appdata\local\ea", r"c:\windowsspullen"] {
            assert_eq!(kind(folder), "ok", "{folder}");
        }
    }

    #[test]
    fn the_windows_drive_is_never_searched_as_a_whole() {
        let all = all_drives();
        assert_eq!(all.iter().filter(|d| d.windows).count(), 1);
        let windows = all.into_iter().find(|d| d.windows).unwrap().path;
        assert!(!drives().contains(&windows));
        assert_eq!(check(&windows).unwrap_err().kind, "tooBroad");
    }

    #[test]
    fn a_link_is_refused() {
        let root = fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("cleanup-eigen-{}", std::process::id()));
        fs::create_dir_all(root.join("echt")).unwrap();
        let plain = |p: &str| PathBuf::from(root.join(p).to_string_lossy().trim_start_matches(r"\\?\"));
        std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(plain("link")).arg(plain("echt")).output().unwrap();
        let (link, gone) = (check(&plain("link")), check(&plain("weg")));
        let network = check(Path::new(r"\\localhost\c$\Windows"));
        fs::remove_dir(plain("link")).unwrap();
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(link.unwrap_err().kind, "moved");
        assert_eq!(gone.unwrap_err().kind, "missing");
        assert!(network.is_err());
    }
}
