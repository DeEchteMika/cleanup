//! Caches: bestanden die een programma vanzelf opnieuw maakt of ophaalt.
//!
//! Alleen een vaste lijst met precieze plekken. Een map die toevallig "Cache" heet, zegt niets: daar kan van alles in staan.
//! Bewust niet in de lijst: Service Worker en IndexedDB (offline gegevens van websites), cookies, .nuget\packages en
//! ms-playwright (die komen niet vanzelf terug).

use crate::{
    judge::Area,
    names::normal,
    scan::{is_link, place},
};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Vertaalde graphics. Elk bestand staat op zichzelf; wat in gebruik is, blijft staan.
    Graphics,
    /// Van een browser of een app die zo gemaakt is. Alles of niets: eerst moet het programma dicht zijn.
    Web,
    /// Gedownloade pakketten. Alles of niets, en niet tijdens een installatie.
    Packages,
}

#[derive(Clone, Debug)]
pub struct Cache {
    pub name: String,
    pub kind: Kind,
    /// AppData\Local, Roaming of LocalLow, en de weg daarvandaan.
    pub base: PathBuf,
    pub inside: String,
}

impl Cache {
    pub fn path(&self) -> PathBuf {
        self.base.join(&self.inside)
    }

    pub fn why(&self) -> &'static str {
        match self.kind {
            Kind::Graphics => "cacheGraphics",
            Kind::Web => "cacheWeb",
            Kind::Packages => "cachePackages",
        }
    }
}

const FIXED: &[(&str, Kind, Area, &str)] = &[
    ("NVIDIA DirectX cache", Kind::Graphics, Area::Local, r"NVIDIA\DXCache"),
    ("NVIDIA OpenGL cache", Kind::Graphics, Area::Local, r"NVIDIA\GLCache"),
    ("NVIDIA DirectX cache (per driver)", Kind::Graphics, Area::LocalLow, r"NVIDIA\PerDriverVersion\DXCache"),
    ("AMD DirectX cache", Kind::Graphics, Area::Local, r"AMD\DxCache"),
    ("AMD DirectX 12 cache", Kind::Graphics, Area::Local, r"AMD\DxcCache"),
    ("AMD Vulkan cache", Kind::Graphics, Area::Local, r"AMD\VkCache"),
    ("AMD OpenGL cache", Kind::Graphics, Area::Local, r"AMD\GLCache"),
    ("Intel graphics cache", Kind::Graphics, Area::LocalLow, r"Intel\ShaderCache"),
    ("DirectX shader cache", Kind::Graphics, Area::Local, "D3DSCache"),
    ("npm downloads", Kind::Packages, Area::Local, r"npm-cache\_cacache"),
    ("pip downloads", Kind::Packages, Area::Local, r"pip\cache"),
    ("NuGet downloads", Kind::Packages, Area::Local, r"NuGet\v3-cache"),
];

/// Browsers op basis van Chromium. Elk profiel heeft zijn eigen caches.
const CHROMIUM: &[(&str, &str)] = &[
    ("Chrome", r"Google\Chrome\User Data"),
    ("Brave", r"BraveSoftware\Brave-Browser\User Data"),
    ("Brave Beta", r"BraveSoftware\Brave-Browser-Beta\User Data"),
    ("Edge", r"Microsoft\Edge\User Data"),
    ("Vivaldi", r"Vivaldi\User Data"),
    ("Comet", r"Perplexity\Comet\User Data"),
];

/// Apps met een ingebouwde browser.
const APPS: &[(&str, Area, &str)] = &[
    ("Discord", Area::Roaming, "discord"),
    ("VS Code", Area::Roaming, "Code"),
    ("Slack", Area::Roaming, "Slack"),
    ("Steam", Area::Local, r"Steam\htmlcache\Default"),
    ("Spotify", Area::Local, r"Spotify\Browser"),
];

const WEB: &[&str] = &["Cache", "Code Cache", "GPUCache"];

/// Alle caches die er op deze laptop zijn.
pub fn all() -> Vec<Cache> {
    let mut out: Vec<Cache> = Vec::new();
    let mut add = |name: String, kind: Kind, area: Area, inside: String| {
        if let Some(base) = place(area) {
            let cache = Cache { name, kind, base, inside };
            if real(&cache) {
                out.push(cache);
            }
        }
    };
    for (name, kind, area, inside) in FIXED {
        add((*name).into(), *kind, *area, (*inside).into());
    }
    for (name, data) in CHROMIUM {
        for profile in folders(Area::Local, data).into_iter().filter(|p| p == "Default" || p.starts_with("Profile ")) {
            for cache in WEB {
                let label = if profile == "Default" { format!("{name}: {cache}") } else { format!("{name} ({profile}): {cache}") };
                add(label, Kind::Web, Area::Local, format!(r"{data}\{profile}\{cache}"));
            }
        }
    }
    for (name, area, folder) in APPS {
        for cache in WEB {
            add(format!("{name}: {cache}"), Kind::Web, *area, format!(r"{folder}\{cache}"));
        }
    }
    let firefox = r"Mozilla\Firefox\Profiles";
    for profile in folders(Area::Local, firefox) {
        add(format!("Firefox ({profile}): cache2"), Kind::Web, Area::Local, format!(r"{firefox}\{profile}\cache2"));
    }
    out
}

/// Staat dit pad in de lijst, en is het er nog?
pub fn find(path: &Path) -> Option<Cache> {
    all().into_iter().find(|c| c.path() == path)
}

fn folders(area: Area, inside: &str) -> Vec<String> {
    let entries = place(area).and_then(|base| fs::read_dir(base.join(inside)).ok());
    entries.into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.file_name().to_string_lossy().into_owned()).collect()
}

/// Een gewone map, zonder omweg: sommige mensen zetten hun cache via een link op een andere schijf.
fn real(cache: &Cache) -> bool {
    let path = cache.path();
    let plain = fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir() && !is_link(&m));
    let same = |p: &Path| fs::canonicalize(p).map(|p| normal(&p.to_string_lossy())).ok();
    plain && same(&cache.base).is_some_and(|base| same(&path) == Some(format!(r"{base}\{}", cache.inside.to_lowercase())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_never_points_at_personal_data() {
        let web = CHROMIUM.iter().map(|(_, p)| *p).chain(APPS.iter().map(|(_, _, p)| *p));
        for path in FIXED.iter().map(|(_, _, _, p)| *p).chain(web) {
            assert!(!path.starts_with('\\') && !path.ends_with('\\') && !path.contains(".."), "{path}");
        }
        for name in FIXED.iter().map(|(_, _, _, p)| p.rsplit('\\').next().unwrap()).chain(WEB.iter().copied()) {
            assert!(name.to_lowercase().contains("cache"), "{name}");
        }
    }

    #[test]
    fn a_linked_cache_is_skipped() {
        let base = std::env::temp_dir().join(format!("cleanup-cache-{}", std::process::id()));
        fs::create_dir_all(base.join(r"echt\DXCache")).unwrap();
        std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(base.join("NVIDIA")).arg(base.join("echt")).output().unwrap();
        let cache = |inside: &str| Cache { name: String::new(), kind: Kind::Graphics, base: base.clone(), inside: inside.into() };
        let results = [real(&cache(r"echt\DXCache")), real(&cache(r"NVIDIA\DXCache")), real(&cache("NVIDIA")), real(&cache("weg"))];
        fs::remove_dir(base.join("NVIDIA")).unwrap();
        fs::remove_dir_all(&base).unwrap();
        assert_eq!(results, [true, false, false, false]);
    }
}
