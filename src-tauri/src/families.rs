//! Welke gevonden mappen horen bij hetzelfde programma? Alleen om ze bij elkaar te laten zien.
//! Dit telt nooit mee in het oordeel, dus een verkeerde groep maakt niets onveilig.

use crate::{
    judge::{Area, protected},
    names::{exact, generic, squash},
    scan::Found,
};
use std::collections::{HashMap, HashSet};

/// Mappen in een programma die niets over het programma zeggen.
const INSIDE: &[&str] = &["binaries", "current", "release", "resources", "64bit", "32bit", "win32", "win64", "x64", "x86", "appdata", "local", "roaming", "locallow"];

/// Ligt het bewijs tussen je eigen spullen, dan zegt de map erboven niets over het programma.
const YOURS: &[&str] = &["onedrive", "documents", "downloads", "desktop", "pictures", "photos", "music", "videos", "afbeeldingen", "bureaublad", "documenten"];

/// De naam van de map zelf, zonder wat er bij ons omheen staat.
fn own_name(found: &Found) -> String {
    let name = match found.area {
        // "Firefox (profiel): cache2" en "Chrome: Cache"
        Area::Cache => found.name.split([':', '(']).next().unwrap_or_default(),
        Area::Shortcut | Area::SharedShortcut => found.path.file_stem().and_then(|s| s.to_str()).unwrap_or_default(),
        _ => found.path.file_name().and_then(|s| s.to_str()).unwrap_or_default(),
    };
    name.trim().trim_start_matches('.').to_string()
}

/// De map van het programma, uit een pad dat als bewijs dient. None als het pad gewoon over deze map gaat.
fn program_folder<'a>(path: &'a str, own: &str) -> Option<&'a str> {
    let mut folders: Vec<&str> = path.split('\\').skip(1).collect();
    folders.pop();
    if folders.first() == Some(&"users") {
        folders.drain(..folders.len().min(2));
    }
    if folders.iter().any(|f| exact(own, f) || YOURS.contains(f)) {
        return None;
    }
    folders.into_iter().rev().find(|f| !generic(f) && !protected(f) && !INSIDE.contains(f) && !f.starts_with("app-") && !f.starts_with(|c: char| c.is_ascii_digit()))
}

/// Alle namen waaronder dit programma bekend is, en of een deel van de naam ook telt. De eerste is die van de map.
fn names_of(found: &Found) -> Vec<(String, bool)> {
    let own = own_name(found);
    let mut names = vec![(own.clone(), true)];
    for r in &found.reasons {
        match r.kind {
            "goneProgram" => names.push((r.detail.clone(), true)),
            // "Microsoft Visual Studio Code" en "... Installer" zijn niet hetzelfde programma.
            "program" if !r.detail.contains('\\') => names.push((r.detail.clone(), false)),
            "goneTrace" | "goneReference" | "deadShortcut" => names.extend(program_folder(&r.detail, &own).map(|f| (f.to_string(), true))),
            _ => {}
        }
    }
    names
}

/// "BlueStacks X" geeft "bluestacks" en "bluestacksx". Dezelfde regel als `names::exact`: hele woorden, vanaf het begin.
fn keys((name, parts): &(String, bool)) -> Vec<String> {
    let words: Vec<String> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(squash).collect();
    let whole = words.concat();
    let mut out = Vec::new();
    if *parts && !generic(name) {
        out.extend((1..words.len()).map(|n| words[..n].concat()).filter(|k| k.len() >= 4 && !generic(k)));
    }
    out.push(whole);
    out
}

/// Geeft elke map de naam van zijn groep. Tijdelijke bestanden doen niet mee: hun naam zegt niets.
pub fn sort_out(found: &mut [Found]) {
    let all: Vec<Vec<(String, bool)>> = found.iter().map(|f| if f.area == Area::Temp { Vec::new() } else { names_of(f) }).collect();
    let mut wholes: HashMap<String, usize> = HashMap::new();
    let mut parent: Vec<usize> = (0..found.len()).collect();
    fn top(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let join = |parent: &mut Vec<usize>, a: usize, b: usize| {
        let (a, b) = (top(parent, a), top(parent, b));
        parent[a.max(b)] = a.min(b);
    };
    for (i, names) in all.iter().enumerate() {
        for whole in names.iter().filter_map(|n| keys(n).pop()).filter(|k| !k.is_empty()) {
            match wholes.get(&whole) {
                Some(&j) => join(&mut parent, i, j),
                None => drop(wholes.insert(whole, i)),
            }
        }
    }
    for (i, names) in all.iter().enumerate() {
        for key in names.iter().flat_map(keys) {
            if let Some(&j) = wholes.get(&key) {
                join(&mut parent, i, j);
            }
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..found.len() {
        groups.entry(top(&mut parent, i)).or_default().push(i);
    }
    for members in groups.values() {
        // De naam die bij de meeste past, en dan de kortste.
        let mut fits: HashMap<String, usize> = HashMap::new();
        for &i in members {
            for key in all[i].iter().flat_map(keys).collect::<HashSet<_>>() {
                *fits.entry(key).or_default() += 1;
            }
        }
        let names: HashSet<&(String, bool)> = members.iter().flat_map(|&i| &all[i]).filter(|(n, _)| !n.is_empty()).collect();
        let score = |n: &(String, bool)| keys(n).pop().and_then(|whole| fits.get(&whole).copied()).unwrap_or(0);
        let best = names.into_iter().min_by_key(|name| {
            let n = &name.0;
            (std::cmp::Reverse(score(name)), n.len(), n.to_lowercase(), n.chars().all(char::is_lowercase), n.as_str())
        });
        let best = best.map(|(n, _)| n.clone()).unwrap_or_default();
        for &i in members {
            found[i].program = best.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::judge::{Label, reason};

    fn found(area: Area, name: &str, reasons: &[(&'static str, &str)]) -> Found {
        Found {
            area,
            root: r"C:\x".into(),
            name: name.into(),
            path: format!(r"C:\x\{}", name.replace(": ", "-")).into(),
            label: Label::Leftover,
            reasons: reasons.iter().map(|(k, d)| reason(k, *d)).collect(),
            bytes: None,
            files: None,
            age: None,
            kept: false,
            sure: false,
            touched: None,
            program: String::new(),
        }
    }

    fn groups(mut all: Vec<Found>) -> Vec<String> {
        sort_out(&mut all);
        all.into_iter().map(|f| f.program).collect()
    }

    #[test]
    fn folders_of_one_program_come_together() {
        let trace = r"c:\program files\bluestacks_nxt\hd-player.exe";
        let all = groups(vec![
            found(Area::Local, "BlueStacks X", &[("goneTrace", r"c:\program files (x86)\bluestacks x\bluestacks x.exe")]),
            found(Area::Local, "Bluestacks", &[("goneReference", trace)]),
            found(Area::Local, "bluestacks-services-updater", &[]),
            found(Area::Roaming, "HD-Player", &[("goneTrace", trace)]),
            found(Area::Roaming, "iMobie", &[]),
            found(Area::Local, "iMobie_Inc", &[]),
        ]);
        assert_eq!(all, ["Bluestacks", "Bluestacks", "Bluestacks", "Bluestacks", "iMobie", "iMobie"]);
    }

    #[test]
    fn neighbours_in_the_same_store_stay_apart() {
        let all = groups(vec![
            found(Area::Local, "Rocket League", &[("goneTrace", r"c:\program files\epic games\rocketleague\binaries\win64\rocketleague.exe")]),
            found(Area::Local, "Fortnite", &[("goneTrace", r"c:\program files\epic games\fortnite\binaries\win64\fortnite.exe")]),
            found(Area::Local, "Electronic Arts", &[]),
            found(Area::Local, "Electron", &[]),
            found(Area::Local, "Games", &[]),
            found(Area::Local, "Games for Windows", &[]),
            found(Area::Local, "Data", &[]),
            found(Area::Home, ".nuget", &[("program", "Microsoft Visual Studio Installer")]),
            found(Area::Home, ".vscode", &[("program", "Microsoft Visual Studio Code (User)")]),
            found(Area::Local, "OneDrive", &[]),
            found(Area::Roaming, "Minecraft Bedrock", &[("goneTrace", r"c:\users\ik\onedrive\photos\x.exe")]),
        ]);
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len(), "{all:?}");
    }

    #[test]
    fn caches_and_shortcuts_go_with_their_program() {
        let mut shortcut = found(Area::Shortcut, r"Programs\Oud\Discord.lnk", &[("deadShortcut", r"c:\users\ik\appdata\local\discord\update.exe")]);
        shortcut.path = r"C:\x\Programs\Oud\Discord.lnk".into();
        let all = groups(vec![found(Area::Cache, "Discord: Cache", &[]), found(Area::Cache, "Discord: GPUCache", &[]), found(Area::Roaming, "discord", &[]), shortcut, found(Area::Home, ".vscode", &[]), found(Area::Temp, "discord", &[])]);
        assert_eq!(all[..4], ["Discord", "Discord", "Discord", "Discord"].map(String::from));
        assert_eq!(all[4..], ["vscode".to_string(), String::new()]);
    }

    #[test]
    fn odd_names_and_many_folders() {
        assert_eq!(groups(vec![found(Area::Local, "...", &[]), found(Area::Local, "日本", &[]), found(Area::Local, "🎉", &[])]).len(), 3);
        let many = (0..3000).map(|i| found(Area::Local, &format!("Map {i} van iets"), &[("goneTrace", r"c:\program files\a b\c.exe")])).collect();
        let start = std::time::Instant::now();
        assert_eq!(groups(many).len(), 3000);
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }
}
