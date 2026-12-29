//! Namen en paden vergelijken. Bij twijfel lijkt iets eerder wél op elkaar dan niet:
//! een rest missen is niet erg, een map van een bestaand programma aanwijzen wel.

/// Woorden die zoveel programma's gebruiken dat ze niets bewijzen.
const GENERIC: &[&str] = &[
    "app", "application", "applications", "apps", "bin", "cache", "client", "common", "company", "corp", "corporation", "data", "desktop",
    "entertainment", "exe", "files", "game", "games", "gmbh", "inc", "install", "installer", "interactive", "launcher", "limited", "llc", "local",
    "ltd", "manager", "microsoft", "player", "program", "programs", "roaming", "service", "services", "setup", "software", "studio", "studios",
    "system", "team", "technologies", "the", "tool", "tools", "uninstall", "update", "updater", "user", "users", "win32", "win64", "windows", "x64", "x86",
];

pub fn squash(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).map(str::to_lowercase).collect()
}

pub fn generic(text: &str) -> bool {
    tokens(text).iter().all(|t| GENERIC.contains(&t.as_str()) || t.chars().all(|c| c.is_ascii_digit()))
}

/// Gaat het zo goed als zeker om hetzelfde programma?
pub fn same(folder: &str, name: &str) -> bool {
    let (f, n) = (squash(folder), squash(&unversioned(name)));
    if f.is_empty() || n.is_empty() {
        return false;
    }
    if f == n {
        return true;
    }
    if generic(folder) || generic(name) {
        return false;
    }
    if (f.len() >= 4 && n.starts_with(&f)) || (n.len() >= 4 && f.starts_with(&n)) {
        return true;
    }
    let words = tokens(name);
    tokens(folder).iter().all(|t| words.contains(t))
}

/// "Wootility 5.3.1" wordt "Wootility"; bestaat een naam alleen uit cijfers, dan blijft hij heel.
fn unversioned(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().filter(|w| !w.chars().all(|c| c.is_ascii_digit() || c == '.')).collect();
    if words.is_empty() { name.to_string() } else { words.join(" ") }
}

/// Strenger dan `same`, voor bewijs dat iets weg is: hele woorden, vanaf het begin.
/// "Electronic Arts" is dus niet "Electron".
pub fn exact(folder: &str, name: &str) -> bool {
    let (f, n) = (tokens(folder), tokens(&unversioned(name)));
    let (whole_f, whole_n) = (f.concat(), n.concat());
    if whole_f.is_empty() || whole_n.is_empty() {
        return false;
    }
    if whole_f == whole_n {
        return true;
    }
    let starts = |long: &[String], short: &str| short.len() >= 4 && (1..long.len()).any(|i| long[..i].concat() == short);
    !generic(folder) && !generic(name) && (starts(&n, &whole_f) || starts(&f, &whole_n))
}

/// Delen ze een herkenbaar woord? Genoeg om voorzichtig te zijn.
pub fn similar(folder: &str, name: &str) -> bool {
    let words = tokens(name);
    tokens(folder).iter().any(|t| t.len() >= 4 && !generic(t) && words.contains(t))
}

/// Kleine letters, backslashes, zonder \\?\ en zonder schuine streep aan het eind.
pub fn normal(path: &str) -> String {
    let path = path.trim().trim_matches('"').replace('/', "\\");
    let path = lower(&path);
    let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
    path.trim_end_matches('\\').to_string()
}

/// Is `path` de map zelf, of iets daarin? Beide moeten al door `normal`.
pub fn within(path: &str, folder: &str) -> bool {
    path == folder || (path.starts_with(folder) && path.as_bytes().get(folder.len()) == Some(&b'\\'))
}

/// Kleine letters zoals Windows ze ziet: één teken blijft één teken. De Turkse İ wordt anders twee tekens, en dan
/// wijst het pad nergens meer heen.
pub fn lower(text: &str) -> String {
    let one = |c: char| {
        let mut small = c.to_lowercase();
        match (small.next(), small.next()) {
            (Some(s), None) if s.to_uppercase().eq([c]) => s,
            _ => c,
        }
    };
    text.chars().map(one).collect()
}

/// Alle volledige paden in een opdrachtregel, met of zonder aanhalingstekens. Zonder aanhalingstekens is niet altijd te
/// zien waar een pad ophoudt; `exists` (pad, moet het een bestand zijn?) helpt dan kiezen.
pub fn paths_in(text: &str, exists: &dyn Fn(&str, bool) -> bool) -> Vec<String> {
    const ENDS: &[&str] = &[".exe", ".dll", ".sys", ".bat", ".cmd", ".ps1", ".vbs", ".js", ".ico", ".msi", ".jar", ".lnk"];
    let chars: Vec<char> = text.chars().collect();
    let part = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    let mut found = Vec::new();
    let mut at = 0;
    while at + 2 < chars.len() {
        let starts = chars[at].is_ascii_alphabetic()
            && chars[at + 1] == ':'
            && matches!(chars[at + 2], '\\' | '/')
            && (at == 0 || !chars[at - 1].is_alphanumeric());
        if !starts {
            at += 1;
            continue;
        }
        let quoted = at > 0 && chars[at - 1] == '"';
        let stop = (at..chars.len()).find(|&i| chars[i] == '"').unwrap_or(chars.len());
        let whole = normal(&part(at, stop));
        // Windows vult .exe zelf aan.
        let program = |path: &str| Some(format!("{path}.exe")).filter(|p| exists(p, true));
        if quoted {
            found.push(if exists(&whole, false) { whole } else { program(&whole).unwrap_or(whole) });
            at = stop.max(at + 1);
            continue;
        }
        // Meestal houdt het op na .exe of iets dergelijks. In "Three.js Editor\editor.exe" dus pas bij de tweede.
        let ends: Vec<usize> = (at + 4..=stop)
            .filter(|&end| chars.get(end).is_none_or(|c| !c.is_alphanumeric()))
            .filter(|&end| ENDS.iter().any(|e| end - at >= e.len() && part(end - e.len(), end).eq_ignore_ascii_case(e)))
            .collect();
        let known = ends.iter().find(|&&end| exists(&normal(&part(at, end)), false)).map(|&end| (end, normal(&part(at, end))));
        let known = known.or_else(|| exists(&whole, false).then(|| (stop, whole.clone())));
        let known = known.or_else(|| {
            // "C:\map\dienst -k run"
            (at..=stop).filter(|&end| end == stop || chars[end] == ' ').find_map(|end| {
                let path = normal(&part(at, end));
                if exists(&path, true) { Some((end, path)) } else { program(&path).map(|p| (end, p)) }
            })
        });
        let (end, path) = known.unwrap_or_else(|| ends.first().map_or((stop, whole), |&end| (end, normal(&part(at, end)))));
        found.push(path);
        at = end.max(at + 1);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_program_under_other_spelling() {
        assert!(same("GitHubDesktop", "GitHub Desktop"));
        assert!(same("BraveSoftware", "Brave Software Inc"));
        assert!(same("wootility-updater", "Wootility 5.3.1"));
        assert!(same("Code", "Microsoft Visual Studio Code (User)"));
        assert!(same("HP", "HP Audio Switch"));
    }

    #[test]
    fn different_programs() {
        assert!(!same("Steam", "SteelSeries GG 101.0.0"));
        assert!(!same("EA Games", "Epic Games, Inc."));
        assert!(!same("McAfee", "Microsoft Corporation"));
        assert!(!same("Games", "Epic Games"));
    }

    #[test]
    fn proof_needs_whole_words() {
        assert!(exact("riot-client-ux", "Riot Client"));
        assert!(exact("Bluestacks", "bluestacks_nxt"));
        assert!(exact("Rocket League", "rocketleague"));
        assert!(!exact("Electronic Arts", "Electron"));
        assert!(!exact("Steam", "steamsetup"));
        assert!(!exact("Games", "Games for Windows"));
    }

    #[test]
    fn shared_word_is_only_similar() {
        assert!(similar("Riot Vanguard", "Riot Client"));
        assert!(!similar("EA Games", "Epic Games"));
    }

    #[test]
    fn a_folder_with_the_same_beginning_is_not_inside() {
        assert!(within(r"c:\a\edge\x.exe", r"c:\a\edge"));
        assert!(within(r"c:\a\edge", r"c:\a\edge"));
        assert!(!within(r"c:\a\edgewebview\x.exe", r"c:\a\edge"));
    }

    #[test]
    fn paths_from_command_lines() {
        let plain = |text: &str| paths_in(text, &|_, _| false);
        assert_eq!(plain(r#""C:\Program Files\A b\x.exe" /svc"#), [r"c:\program files\a b\x.exe"]);
        assert_eq!(plain(r"C:/Program Files/A b/x64.exe --updater y"), [r"c:\program files\a b\x64.exe"]);
        assert_eq!(plain(r"\??\C:\Program Files\D\d.sys"), [r"c:\program files\d\d.sys"]);
        assert_eq!(plain(r"rundll32.exe C:\X\y.dll,Run"), [r"c:\x\y.dll"]);
        assert_eq!(plain(r#""C:\a.exe" -d "D:\data map\z""#), [r"c:\a.exe", r"d:\data map\z"]);
        assert!(plain("cmd.exe /c start https://x.nl").is_empty());
    }
}
