//! Het oordeel over één map. Zuivere logica: geen bestanden, geen register.
//! Hoofdregel: bij twijfel blijft het staan.

use crate::{
    facts::Facts,
    names::{exact, generic, normal, same, similar, within},
};
use serde::Serialize;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Label {
    Leftover,
    Doubt,
    InUse,
    Protected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Area {
    Roaming,
    Local,
    LocalPrograms,
    LocalLow,
    ProgramData,
    ProgramFiles,
    ProgramFilesX86,
    CommonFiles,
    /// Een map die je zelf hebt toegevoegd.
    Custom,
    /// De map Temp. Hier staan ook losse bestanden.
    Temp,
    /// Een cache uit de vaste lijst in `caches`.
    Cache,
    /// Mappen in je gebruikersmap die met een punt beginnen, zoals `.programma`.
    Home,
    /// Snelkoppelingen op je bureaublad en in je startmenu.
    Shortcut,
    /// Snelkoppelingen van alle gebruikers samen.
    SharedShortcut,
}

/// Het venster maakt er een zin van.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Reason {
    pub kind: &'static str,
    pub detail: String,
}

pub fn reason(kind: &'static str, detail: impl Into<String>) -> Reason {
    Reason { kind, detail: detail.into() }
}

/// Wat er in een map zit.
#[derive(Clone, Debug, Default)]
pub struct Contents {
    pub files: u64,
    pub bytes: u64,
    /// Dagen sinds de laatste wijziging.
    pub age: Option<u64>,
    /// Het laatste moment waarop iets hierin gemaakt of gewijzigd is, mappen meegeteld.
    /// Uitgepakte bestanden houden hun oude datum, dus alleen "gewijzigd" zegt niet genoeg.
    pub touched: Option<SystemTime>,
    pub personal: Option<String>,
    /// Misschien van jou: foto's, databases, back-ups. Telt niet in Temp.
    pub yours: Option<String>,
    /// Een game die hier zijn saves bewaart.
    pub game: Option<&'static str>,
    /// Aantal .exe-bestanden.
    pub programs: u64,
    pub unreadable: u64,
    pub links: u64,
    /// Staat alleen in de cloud, zoals bij OneDrive. Weggooien haalt het daar ook weg.
    pub online: u64,
}

/// Zo kort geleden gewijzigd: dan gebruikt iets de map misschien nog.
const RECENT_DAYS: u64 = 30;

/// Onderdelen van Windows, drivers, beveiliging en mappen die programma's delen.
const PROTECTED: &[&str] = &[
    // CleanUp zelf: het logboek en de lijst "altijd houden"
    "app.cleanup.desktop",
    // Windows
    "application data", "applicationdata", "comms", "connecteddevicesplatform", "d3dscache", "desktop", "documents", "elevateddiagnostics", "diagnostics",
    "history", "inethistory", "internet explorer", "isolatedstorage", "microsoft", "modifiablewindowsapps", "online services", "package cache",
    "packagemanagement", "packages", "peerdistrepub", "placeholdertilelogofolder", "publishers", "reference assemblies", "regid.1991-06.com.microsoft",
    "softwaredistribution", "ssh", "start menu", "temp", "templates", "temporary internet files", "toastnotificationmanagercompat",
    "uninstall information", "usoprivate", "usoshared", "virtualstore", "whesvc", "windows app certification kit", "windows defender",
    "windows defender advanced threat protection", "windows kits", "windows mail", "windows media player", "windows nt", "windows photo viewer",
    "windows portable devices", "windows security", "windows sidebar", "windowsapps", "windowsholographicdevices", "windowspowershell",
    "microsoft.net", "msbuild", "microsoft sdks", "dotnet", "installshield installation information", "common files", "programs",
    // Drivers en fabrikant
    "amd", "hewlett-packard", "hp", "hp_inc", "hpcommrecovery", "intel", "nvidia", "nvidia corporation", "realtek", "soundresearch",
];

/// Beveiliging tegen valsspelen: één kopie voor alle spellen samen.
const SHARED: &[&str] = &["battleye", "easyanticheat", "easyanticheat_eos"];

pub fn protected(name: &str) -> bool {
    let name = name.to_lowercase();
    PROTECTED.contains(&name.as_str())
}

/// In een zelf gekozen map kunnen ook je eigen spullen staan. Deze mappen blijven dan altijd staan.
const PERSONAL: &[&str] = &[
    "3d objects", "afbeeldingen", "appdata", "boot", "bureaublad", "config.msi", "contacts", "documents and settings", "efi", "gebruikers", "documenten", "downloads", "favorites", "links", "music", "muziek", "onedrive",
    "msocache", "perflogs", "pictures", "program files", "program files (x86)", "programdata", "recovery", "saved games", "searches", "system volume information",
    "users", "video's", "videos", "windows", "windows.old", "wpsystem", "wudownloadcache",
];

/// Hierin staan sleutels, wachtwoorden of gesprekken, of ze zijn van veel programma's tegelijk. Blijven altijd staan, waar ze ook zijn.
const SECRET: &[&str] = &[
    ".1password", ".android", ".aws", ".azure", ".bitcoin", ".cloudflared", ".codex", ".config", ".copilot", ".docker", ".electrum", ".ethereum", ".gcloud",
    ".gemini", ".git", ".gnupg", ".kube", ".local", ".ngrok2", ".oci", ".password-store", ".pki", ".putty", ".ssh", ".tauri", ".terraform.d",
];

pub fn secret(name: &str) -> bool {
    let name = name.to_lowercase();
    name.starts_with(".claude") || SECRET.contains(&name.as_str())
}

/// Verborgen mappen die anders heten dan hun programma: de map, en waaraan je het programma herkent.
const OWNERS: &[(&str, &[&str])] = &[
    (".vscode", &["visual studio code"]),
    (".vscode-shared", &["visual studio code"]),
    (".dotnet", &[".net sdk", "visual studio"]),
    (".nuget", &[".net sdk", "visual studio"]),
    (".templateengine", &[".net sdk", "visual studio"]),
    (".omnisharp", &[".net sdk", "visual studio"]),
    (".rustup", &[r"\.cargo\bin"]),
    (".gradle", &["android studio"]),
];

fn owner(name: &str, facts: &Facts) -> Option<String> {
    let (_, marks) = OWNERS.iter().find(|(folder, _)| folder.eq_ignore_ascii_case(name))?;
    let known = |text: &str| marks.iter().any(|m| text.to_lowercase().contains(m));
    let program = facts.programs.iter().find(|p| !p.ghost && known(&p.name)).map(|p| p.name.clone());
    program.or_else(|| facts.references.iter().find(|r| r.alive && known(&r.target)).map(|r| r.target.clone()))
}

pub fn stays(area: Area, name: &str) -> bool {
    protected(name) || secret(name) || (area == Area::Custom && (name.starts_with('$') || PERSONAL.contains(&name.to_lowercase().as_str())))
}

pub struct Folder<'a> {
    pub area: Area,
    /// De naam die iets zegt over het programma: de laatste map.
    pub name: &'a str,
    pub path: &'a str,
}

/// Edge deelt zijn naam en map met WebView2, dat veel apps nodig hebben. Daarom een eigen regel.
pub fn is_edge(path: &str) -> bool {
    normal(path).ends_with(r"\microsoft\edge")
}

fn edge_installed(facts: &Facts) -> bool {
    facts.programs.iter().any(|p| !p.ghost && p.name.eq_ignore_ascii_case("Microsoft Edge"))
}

/// Namen van mappen in een pad, zonder de algemene.
fn parts(path: &str) -> impl Iterator<Item = &str> {
    let mut parts: Vec<&str> = path.split('\\').skip(1).collect();
    let user = parts.first().is_some_and(|p| *p == "users");
    // Bij c:\users\naam zegt de gebruikersnaam niets over het programma.
    parts.drain(..if user { parts.len().min(2) } else { 0 });
    parts.into_iter().map(|p| p.strip_suffix(".exe").unwrap_or(p)).filter(|p| *p != "appdata" && !generic(p) && !protected(p))
}

/// Redenen om te houden die we weten zonder de map te openen.
pub fn keep(folder: &Folder, facts: &Facts) -> Vec<Reason> {
    let path = normal(folder.path);
    let mut reasons = Vec::new();
    for program in facts.programs.iter().filter(|p| !p.ghost) {
        if program.paths.iter().any(|p| within(p, &path) || within(&path, p)) {
            reasons.push(reason("program", &program.name));
        }
    }
    for r in facts.references.iter().filter(|r| r.alive && within(&r.target, &path)) {
        reasons.push(reason(r.kind, if r.name.is_empty() || r.kind == "component" { &r.target } else { &r.name }));
    }
    for exe in facts.running.iter().filter(|p| within(p, &path)) {
        reasons.push(reason("running", exe));
    }
    if is_edge(&path) {
        if edge_installed(facts) {
            reasons.push(reason("program", "Microsoft Edge"));
        }
        return tidy(reasons);
    }

    let name = folder.name;
    if folder.area == Area::Home
        && let Some(owner) = owner(name, facts)
    {
        reasons.push(reason("program", owner));
    }
    for program in facts.programs.iter().filter(|p| !p.ghost) {
        if same(name, &program.name) {
            reasons.push(reason("program", &program.name));
        } else if same(name, &program.publisher) {
            reasons.push(reason("publisher", &program.publisher));
        } else if program.paths.iter().any(|p| parts(p).any(|part| same(name, part))) {
            reasons.push(reason("program", &program.name));
        }
    }
    for package in &facts.packages {
        if same(name, package) || package.split('.').any(|part| !generic(part) && same(name, part)) {
            reasons.push(reason("package", package));
        }
    }
    for r in facts.references.iter().filter(|r| r.alive) {
        if parts(&r.target).any(|part| same(name, part)) {
            reasons.push(reason("elsewhere", &r.target));
        }
    }
    for exe in &facts.running {
        if parts(exe).any(|part| same(name, part)) {
            reasons.push(reason("running", exe));
        }
    }
    tidy(reasons)
}

/// Tijdelijke bestanden. De naam zegt hier niets; het gaat erom of iets ze nog gebruikt.
/// `before`: alles wat daarna nog is aangeraakt, blijft staan.
pub fn judge_temp(path: &str, facts: &Facts, contents: &Contents, before: SystemTime) -> (Label, Vec<Reason>) {
    let path = normal(path);
    let programs = facts.programs.iter().filter(|p| !p.ghost && p.paths.iter().any(|p| within(p, &path))).map(|p| reason("program", &p.name));
    let references = facts.references.iter().filter(|r| r.alive && within(&r.target, &path)).map(|r| reason(r.kind, if r.name.is_empty() { &r.target } else { &r.name }));
    let running = facts.running.iter().filter(|p| within(p, &path)).map(|p| reason("running", p));
    let mut used = tidy(programs.chain(references).chain(running).collect());
    if contents.touched.is_some_and(|t| t >= before) {
        used.push(reason("sinceStart", ""));
    }
    if !used.is_empty() {
        return (Label::InUse, used);
    }
    let mut reasons = holds(facts, contents);
    if contents.touched.is_none() {
        reasons.push(reason("noDate", ""));
    }
    if reasons.is_empty() { (Label::Leftover, vec![reason("oldTemp", "")]) } else { (Label::Doubt, reasons) }
}

/// Mag dit mee met één klik, zonder dat je elke map bekijkt? Strenger dan "Leftover".
/// Van een rest gaat alleen een lege map mee: of er in een onbekende map iets belangrijks zit, weten we nooit zeker.
pub fn sure(area: Area, label: Label, files: Option<u64>) -> bool {
    if label != Label::Leftover {
        return false;
    }
    match area {
        Area::Temp | Area::Cache => true,
        // Hier kies je zelf.
        Area::Custom | Area::Home | Area::Shortcut | Area::SharedShortcut => false,
        _ => files == Some(0),
    }
}

/// Dubbele redenen weg, en niet meer dan een handvol.
fn tidy(reasons: Vec<Reason>) -> Vec<Reason> {
    let mut out: Vec<Reason> = Vec::new();
    for r in reasons {
        if !out.contains(&r) {
            out.push(r);
        }
    }
    out.truncate(5);
    out
}

/// Bewijs dat het programma er wel was en nu weg is.
fn gone(folder: &Folder, facts: &Facts) -> Vec<Reason> {
    let path = normal(folder.path);
    if is_edge(&path) {
        return vec![reason("goneProgram", "Microsoft Edge")];
    }
    let mut reasons = Vec::new();
    for program in facts.programs.iter().filter(|p| p.ghost) {
        if exact(folder.name, &program.name) || program.paths.iter().any(|p| within(p, &path)) {
            reasons.push(reason("goneProgram", &program.name));
        }
    }
    for r in facts.references.iter().filter(|r| !r.alive) {
        if within(&r.target, &path) || parts(&r.target).any(|part| exact(folder.name, part)) {
            reasons.push(reason("goneReference", &r.target));
        }
    }
    for t in facts.traces.iter().filter(|t| !t.alive && !installer(&t.path)) {
        if within(&t.path, &path) || exact(folder.name, &t.name) || parts(&t.path).any(|part| exact(folder.name, part)) {
            reasons.push(reason("goneTrace", &t.path));
        }
    }
    reasons.truncate(3);
    reasons
}

/// Een weggegooid installatiebestand zegt niets over het programma zelf.
fn installer(path: &str) -> bool {
    let name = path.rsplit('\\').next().unwrap_or_default();
    ["setup", "install", "unins", "update"].iter().any(|word| name.contains(word)) || [r"\downloads\", r"\temp\"].iter().any(|place| path.contains(place))
}

/// Twijfel om wat erin zit, of omdat we iets niet konden nagaan.
fn holds(facts: &Facts, contents: &Contents) -> Vec<Reason> {
    let mut reasons = Vec::new();
    if let Some(game) = contents.game {
        reasons.push(reason("save", game));
    }
    if let Some(what) = &contents.personal {
        reasons.push(reason("personal", what));
    }
    if contents.unreadable > 0 {
        reasons.push(reason("unreadable", contents.unreadable.to_string()));
    }
    if contents.links > 0 {
        reasons.push(reason("links", contents.links.to_string()));
    }
    if contents.online > 0 {
        reasons.push(reason("online", contents.online.to_string()));
    }
    if !facts.failed.is_empty() {
        reasons.push(reason("sourceFailed", facts.failed.join(", ")));
    }
    reasons
}

/// Redenen om te twijfelen, nu we weten wat erin zit.
fn doubts(folder: &Folder, facts: &Facts, contents: &Contents) -> Vec<Reason> {
    let mut reasons = holds(facts, contents);
    if let (None, Some(what)) = (&contents.personal, &contents.yours) {
        reasons.push(reason("personal", what));
    }
    let path = normal(folder.path);
    match contents.age {
        Some(days) if days < RECENT_DAYS => reasons.push(reason("recent", days.to_string())),
        None if contents.files > 0 => reasons.push(reason("noDate", "")),
        // Een lege map kan van een installatie zijn die nog bezig is.
        None => {
            let days = contents.touched.map(|t| t.elapsed().map_or(0, |d| d.as_secs() / 86_400));
            if let Some(days) = days.filter(|days| *days < RECENT_DAYS) {
                reasons.push(reason("recent", days.to_string()));
            }
        }
        _ => {}
    }
    match folder.area {
        _ if SHARED.contains(&folder.name.to_lowercase().as_str()) => reasons.push(reason("shared", "")),
        Area::CommonFiles => reasons.push(reason("shared", "")),
        // Windows maakt deze map zelf aan.
        Area::LocalPrograms if folder.name.eq_ignore_ascii_case("Common") => reasons.push(reason("shared", "")),
        // Hier staan ook je eigen spullen. Alleen jij weet of dit weg kan.
        Area::Custom => reasons.push(reason("ownFolder", "")),
        Area::Home if contents.files > 0 => reasons.push(reason("homeFolder", "")),
        Area::LocalLow if contents.files > 0 => reasons.push(reason("gameData", "")),
        _ => {}
    }
    if let Some(t) = facts.traces.iter().find(|t| t.alive && within(&t.path, &path)) {
        reasons.push(reason("hasProgram", &t.path));
    }
    if !is_edge(&path) {
        if let Some(t) = facts
            .traces
            .iter()
            .find(|t| t.alive && !within(&t.path, &path) && (same(folder.name, &t.name) || parts(&t.path).any(|part| same(folder.name, part))))
        {
            reasons.push(reason("startedElsewhere", &t.path));
        }
        let living = facts.programs.iter().filter(|p| !p.ghost).flat_map(|p| [&p.name, &p.publisher]);
        if let Some(name) = living.chain(&facts.packages).find(|n| similar(folder.name, n)) {
            reasons.push(reason("similar", name));
        }
    }
    reasons
}

pub fn judge(folder: &Folder, facts: &Facts, contents: &Contents) -> (Label, Vec<Reason>) {
    if !is_edge(folder.path) && stays(folder.area, folder.name) {
        return (Label::Protected, vec![reason("protected", "")]);
    }
    let keep = keep(folder, facts);
    if !keep.is_empty() {
        return (Label::InUse, keep);
    }
    let mut reasons = doubts(folder, facts, contents);
    let mut evidence = gone(folder, facts);
    if contents.files == 0 && contents.unreadable == 0 && contents.links == 0 {
        evidence.push(reason("empty", ""));
    }
    if evidence.is_empty() {
        reasons.push(reason("unknown", ""));
    }
    let label = if reasons.is_empty() { Label::Leftover } else { Label::Doubt };
    reasons.extend(evidence);
    // Geen reden om te houden, wel goed om te weten.
    if contents.programs > 0 {
        reasons.push(reason("executables", contents.programs.to_string()));
    }
    (label, reasons)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{Program, Reference, Trace};

    const LOCAL: &str = r"C:\Users\ik\AppData\Local";

    #[test]
    fn only_sure_things_go_with_one_click() {
        assert!(sure(Area::Local, Label::Leftover, Some(0)));
        assert!(!sure(Area::Local, Label::Leftover, Some(5)) && !sure(Area::Local, Label::Leftover, None));
        assert!(sure(Area::Temp, Label::Leftover, Some(5)) && sure(Area::Cache, Label::Leftover, Some(5)));
        for area in [Area::Custom, Area::Home, Area::Shortcut, Area::SharedShortcut] {
            assert!(!sure(area, Label::Leftover, Some(0)));
        }
        for label in [Label::Doubt, Label::InUse, Label::Protected] {
            for area in [Area::Local, Area::Temp, Area::Cache] {
                assert!(!sure(area, label, Some(0)));
            }
        }
    }

    #[test]
    fn temporary_files() {
        use std::time::Duration;
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let (old, new) = (start - Duration::from_secs(1), start);
        let path = r"C:\Users\ik\AppData\Local\Temp\abc";
        let judge = |facts: &Facts, contents: Contents| {
            let (label, reasons) = judge_temp(path, facts, &contents, start);
            (label, reasons[0].kind)
        };
        let calm = || Contents { files: 1, touched: Some(old), ..Default::default() };
        let none = Facts::default();
        assert_eq!(judge(&none, calm()), (Label::Leftover, "oldTemp"));
        assert_eq!(judge(&none, Contents { touched: Some(new), ..calm() }), (Label::InUse, "sinceStart"));
        assert_eq!(judge(&none, Contents { touched: None, ..calm() }), (Label::Doubt, "noDate"));
        assert_eq!(judge(&none, Contents { personal: Some("cv.docx".into()), ..calm() }), (Label::Doubt, "personal"));
        assert_eq!(judge(&none, Contents { unreadable: 1, ..calm() }), (Label::Doubt, "unreadable"));
        assert_eq!(judge(&none, Contents { links: 1, ..calm() }), (Label::Doubt, "links"));
        assert_eq!(judge(&Facts { failed: vec!["running"], ..Default::default() }, calm()), (Label::Doubt, "sourceFailed"));
        let running = |exe: &str| Facts { running: vec![exe.to_lowercase()], ..Default::default() };
        assert_eq!(judge(&running(&format!(r"{path}\setup.exe")), calm()), (Label::InUse, "running"));
        // Een buurman met bijna dezelfde naam telt niet.
        assert_eq!(judge(&running(&format!(r"{path}d\setup.exe")), calm()), (Label::Leftover, "oldTemp"));
    }

    fn program(name: &str, publisher: &str, path: &str) -> Program {
        Program { name: name.into(), publisher: publisher.into(), paths: if path.is_empty() { vec![] } else { vec![normal(path)] }, ghost: false }
    }

    fn trace(path: &str, alive: bool) -> Trace {
        Trace { name: String::new(), path: normal(path), alive }
    }

    fn facts() -> Facts {
        Facts {
            programs: vec![
                program("Comet", "The Comet Authors", r"C:\Users\ik\AppData\Local\Perplexity\Comet\Application"),
                program("Microsoft Edge WebView2 Runtime", "Microsoft Corporation", r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application"),
                program("SteelSeries GG 101.0.0", "SteelSeries ApS", ""),
            ],
            packages: vec!["Microsoft.MicrosoftEdge.Stable".into(), "com.tinyspeck.slackdesktop".into()],
            references: vec![Reference { kind: "service", name: "Updater".into(), target: normal(r"C:\Program Files\LGHUB\lghub_updater.exe"), alive: true }],
            traces: vec![trace(r"C:\Program Files (x86)\Steam\steam.exe", false), trace(r"C:\Program Files\McAfee\x.exe", false)],
            running: vec![normal(r"C:\Program Files\Spelletje\spel.exe")],
            failed: vec![],
        }
    }

    fn old() -> Contents {
        Contents { files: 10, bytes: 1000, age: Some(200), ..Default::default() }
    }

    fn check(area: Area, path: &str, facts: &Facts, contents: &Contents) -> (Label, Vec<&'static str>) {
        let name = path.rsplit('\\').next().unwrap();
        let (label, reasons) = judge(&Folder { area, name, path }, facts, contents);
        (label, reasons.iter().map(|r| r.kind).collect())
    }

    fn local(name: &str, facts: &Facts, contents: &Contents) -> (Label, Vec<&'static str>) {
        check(Area::Local, &format!(r"{LOCAL}\{name}"), facts, contents)
    }

    #[test]
    fn a_program_that_is_gone_leaves_a_leftover() {
        assert_eq!(local("Steam", &facts(), &old()), (Label::Leftover, vec!["goneTrace"]));
        assert_eq!(local("McAfee", &facts(), &old()).0, Label::Leftover);
    }

    #[test]
    fn not_in_the_list_is_not_enough_proof() {
        assert_eq!(local("ms-playwright", &facts(), &old()), (Label::Doubt, vec!["unknown"]));
    }

    #[test]
    fn every_doubt_blocks_leftover() {
        for contents in [
            Contents { personal: Some("saves".into()), ..old() },
            Contents { game: Some("Spel"), ..old() },
            Contents { unreadable: 1, ..old() },
            Contents { links: 1, ..old() },
            Contents { age: Some(3), ..old() },
            Contents { age: None, ..old() },
        ] {
            assert_eq!(local("Steam", &facts(), &contents).0, Label::Doubt, "{contents:?}");
        }
        let blind = Facts { failed: vec!["services"], ..facts() };
        assert_eq!(local("Steam", &blind, &old()).0, Label::Doubt);
        assert_eq!(check(Area::CommonFiles, r"C:\Program Files\Common Files\Steam", &facts(), &old()).0, Label::Doubt);
        assert_eq!(check(Area::LocalLow, r"C:\Users\ik\AppData\LocalLow\Steam", &facts(), &old()).0, Label::Doubt);
    }

    #[test]
    fn a_folder_with_another_name_than_its_program_is_in_use() {
        assert_eq!(local("Perplexity", &facts(), &old()).0, Label::InUse);
        // De dienst staat in Program Files, de gegevens ergens anders.
        assert_eq!(check(Area::ProgramData, r"C:\ProgramData\LGHUB", &facts(), &old()).0, Label::InUse);
        assert_eq!(local("Spelletje", &facts(), &old()).0, Label::InUse);
        assert_eq!(local("slackdesktop", &facts(), &old()).0, Label::InUse);
    }

    #[test]
    fn a_portable_program_still_counts() {
        let mut facts = facts();
        facts.traces.push(trace(r"D:\Tools\Steam\steam.exe", true));
        assert_eq!(local("Steam", &facts, &old()).0, Label::Doubt);
    }

    #[test]
    fn a_ghost_entry_does_not_keep_a_folder() {
        let mut facts = facts();
        facts.programs.push(Program { ghost: true, ..program("iMobie", "iMobie Inc", "") });
        assert_eq!(local("iMobie", &facts, &old()), (Label::Leftover, vec!["goneProgram"]));
    }

    #[test]
    fn edge_is_judged_apart_from_webview() {
        let edge = r"C:\Program Files (x86)\Microsoft\Edge";
        assert_eq!(check(Area::ProgramFilesX86, edge, &facts(), &old()).0, Label::Leftover);
        let profile = Contents { personal: Some("Bookmarks".into()), ..old() };
        assert_eq!(local(r"Microsoft\Edge", &facts(), &profile).0, Label::Doubt);

        let mut facts = facts();
        facts.programs.push(program("Microsoft Edge", "Microsoft Corporation", ""));
        assert_eq!(check(Area::ProgramFilesX86, edge, &facts, &old()).0, Label::InUse);
    }

    #[test]
    fn shared_folders_are_never_leftovers() {
        let mut facts = facts();
        facts.traces.push(trace(r"C:\Spel\EasyAntiCheat\setup.exe", false));
        assert_eq!(check(Area::ProgramFilesX86, r"C:\Program Files (x86)\EasyAntiCheat_EOS", &facts, &old()).0, Label::Doubt);
        assert_eq!(check(Area::LocalPrograms, r"C:\Users\ik\AppData\Local\Programs\Common", &facts, &Contents::default()).0, Label::Doubt);
    }

    #[test]
    fn windows_is_protected_even_when_empty() {
        for name in ["Microsoft", "Package Cache", "Packages", "NVIDIA", "Windows Defender", "WindowsApps", "Temp", "app.cleanup.desktop"] {
            assert_eq!(local(name, &facts(), &Contents::default()).0, Label::Protected, "{name}");
        }
    }

    #[test]
    fn your_own_folders_need_more_proof() {
        let mut facts = facts();
        // Dezelfde naam als iets dat weg is, zegt hier te weinig. Leeg ook, en zelfs een verdwenen programma in die map.
        assert_eq!(check(Area::Custom, r"C:\Spullen\Steam", &facts, &old()).0, Label::Doubt);
        assert_eq!(check(Area::Custom, r"C:\Spullen\Leeg", &facts, &Contents::default()).0, Label::Doubt);
        facts.traces.push(trace(r"C:\Spullen\Oud spel\spel.exe", false));
        assert_eq!(check(Area::Custom, r"C:\Spullen\Oud spel", &facts, &old()).0, Label::Doubt);
        for name in ["Downloads", "Pictures", "Users", "$Recycle.Bin", "Windows", "Documents"] {
            assert_eq!(check(Area::Custom, &format!(r"G:\{name}"), &facts, &Contents::default()).0, Label::Protected, "{name}");
        }
    }

    #[test]
    fn hidden_folders_in_your_user_folder() {
        let mut facts = facts();
        let home = |name: &str, facts: &Facts, contents: &Contents| check(Area::Home, &format!(r"C:\Users\ik\{name}"), facts, contents);
        for name in [".ssh", ".claude", ".Claude-backup", ".tauri", ".aws", ".config"] {
            assert_eq!(home(name, &facts, &Contents::default()).0, Label::Protected, "{name}");
            assert_eq!(check(Area::Custom, &format!(r"G:\kopie\{name}"), &facts, &old()).0, Label::Protected, "{name}");
        }
        // Ook met bewijs dat het programma weg is: er kunnen wachtwoorden in staan.
        assert_eq!(home(".steam", &facts, &old()), (Label::Doubt, vec!["homeFolder", "goneTrace"]));
        assert_eq!(home(".leeg", &facts, &Contents::default()), (Label::Leftover, vec!["empty"]));
        assert_eq!(home(".vscode", &facts, &old()).0, Label::Doubt);
        facts.programs.push(program("Microsoft Visual Studio Code (User)", "Microsoft Corporation", ""));
        assert_eq!(home(".vscode", &facts, &old()).0, Label::InUse);
        facts.references.push(Reference { kind: "path", name: "Path".into(), target: normal(r"C:\Users\ik\.cargo\bin"), alive: true });
        assert_eq!(home(".cargo", &facts, &old()).0, Label::InUse);
        assert_eq!(home(".rustup", &facts, &old()).0, Label::InUse);
    }

    #[test]
    fn an_empty_unknown_folder_is_a_leftover() {
        assert_eq!(local("Ndemic Creations", &facts(), &Contents::default()), (Label::Leftover, vec!["empty"]));
    }
}
