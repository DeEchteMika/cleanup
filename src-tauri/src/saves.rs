//! Waar games hun saves bewaren. De lijst komt van Ludusavi (MIT, zie data/saves-LICENSE.txt)
//! en wordt gemaakt met scripts/saves.mjs.

use crate::judge::Area;
use std::{collections::HashMap, fs, path::Path, sync::LazyLock};

struct Place {
    /// Mappen onder de eerste map, met * en <...> als jokers.
    rest: Vec<&'static str>,
    game: &'static str,
}

type Key = (&'static str, &'static str);

static PLACES: LazyLock<HashMap<Key, Vec<Place>>> = LazyLock::new(|| {
    let mut places: HashMap<Key, Vec<Place>> = HashMap::new();
    for line in include_str!("../data/saves.txt").lines() {
        let mut fields = line.split('\t');
        let (Some(root), Some(path), Some(game)) = (fields.next(), fields.next(), fields.next()) else { continue };
        let mut parts = path.split('/');
        let first = parts.next().unwrap_or_default();
        places.entry((root, first)).or_default().push(Place { rest: parts.collect(), game });
    }
    places
});

/// De game waarvan er echt een save in deze map staat.
pub fn game_in(area: Area, folder: &Path) -> Option<&'static str> {
    let root = match area {
        Area::Roaming => "roaming",
        Area::Local => "local",
        Area::LocalLow => "low",
        Area::ProgramData => "programdata",
        _ => return None,
    };
    let name = folder.file_name()?.to_string_lossy().to_lowercase();
    PLACES.get(&(root, name.as_str()))?.iter().find(|p| present(folder, &p.rest)).map(|p| p.game)
}

fn present(folder: &Path, rest: &[&str]) -> bool {
    let Some((part, rest)) = rest.split_first() else {
        // Een lege map is geen save.
        return folder.is_file() || fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some());
    };
    if !part.contains(['*', '<', '?', '[']) {
        return present(&folder.join(part), rest);
    }
    let Ok(entries) = fs::read_dir(folder) else { return false };
    entries.flatten().any(|e| fits(&e.file_name().to_string_lossy().to_lowercase(), part) && present(&e.path(), rest))
}

/// Eenvoudige jokers: * en <...> passen op alles, ? op één teken. Bij [..] doen we niet moeilijk: dat past altijd.
fn fits(name: &str, pattern: &str) -> bool {
    if pattern.contains('[') {
        return true;
    }
    let Some(joker) = pattern.find(['*', '<', '?']) else { return name == pattern };
    let Some(name) = name.strip_prefix(&pattern[..joker]) else { return false };
    let rest = &pattern[joker..];
    if let Some(rest) = rest.strip_prefix('?') {
        let mut chars = name.chars();
        return chars.next().is_some() && fits(chars.as_str(), rest);
    }
    let rest = if rest.starts_with('<') { rest.split_once('>').map_or("", |(_, r)| r) } else { &rest[1..] };
    name.char_indices().map(|(i, _)| i).chain([name.len()]).any(|i| fits(&name[i..], rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jokers() {
        assert!(fits("76561199", "<storeuserid>"));
        assert!(fits("slot1.sav", "*.sav"));
        assert!(fits("save_12_a.dat", "save_*_?.dat"));
        assert!(!fits("slot1.txt", "*.sav"));
        assert!(!fits("ander", "saves"));
    }

    #[test]
    fn only_real_saves_count() {
        let root = std::env::temp_dir().join(format!("cleanup-saves-{}", std::process::id()));
        let lego = root.join("Warner Bros. Interactive Entertainment");
        let saves = lego.join(r"LEGO Star Wars - The Skywalker Saga\SAVEDGAMES");
        fs::create_dir_all(&saves).unwrap();
        // Dezelfde uitgever, maar geen saves van deze game: alleen een lege map.
        let empty = game_in(Area::Roaming, &lego);
        fs::write(saves.join("slot"), "x").unwrap();
        let filled = game_in(Area::Roaming, &lego);
        let elsewhere = game_in(Area::Local, &lego);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(empty, None);
        assert!(filled.is_some_and(|g| g.to_lowercase().contains("skywalker")), "{filled:?}");
        assert_eq!(elsewhere, None);
    }

    #[test]
    fn the_list_is_there() {
        assert!(PLACES.len() > 4000);
    }
}
