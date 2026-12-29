# CleanUp

A Windows app that finds what uninstalled programs leave behind. CleanUp looks and explains, you decide. Everything goes to the Recycle Bin, and you can restore it.

**[Download the latest version](https://github.com/DeEchteMika/cleanup/releases/latest/download/CleanUp-Setup.exe)** and run the file. Windows may warn about an unknown publisher, because the app has no paid certificate. After that the app updates itself: every update is signed, and only installs if the signature is valid.

- Looks in AppData, ProgramData, Program Files, Temp, hidden program folders, shortcuts, other drives and folders you add
- Tells you why a folder is a leftover, or why it isn't sure
- Never touches Windows, drivers, programs you still have, or folders with keys and passwords such as `.ssh`
- Quick clean only takes caches, old temporary files and empty folders
- Overview shows what you removed, with a button to put it back

There is always a risk with cleaning up. Only empty the Recycle Bin when everything still works.

---

De rest is voor ontwikkelaars, in het Nederlands. Zie `PLAN.md` voor de regels en de volgende stappen.

| Wat | Commando |
|---|---|
| Ontwikkelen, met het venster erbij | `npm run tauri dev` |
| Tests | `cargo test` (in `src-tauri`) |
| Uitslag van deze laptop als tekst | `cargo test laptop -- --ignored --nocapture` (in `src-tauri`) |
| Weggooien en terugzetten met een nepmap in de echte prullenbak | `cargo test round_trip -- --ignored` (in `src-tauri`) |
| Lijst met saveplekken vernieuwen | `node scripts/saves.mjs pad/naar/manifest.yaml` |
| Iconen maken uit `icon.svg` en `icon-small.svg` | `node scripts/icons.mjs` |
| Ondertekende installer bouwen | `npm run release` |
| Nieuwe versie uitbrengen | `npm run release -- --publish` |

## Code

- `facts.rs`: wat Windows weet over programma's (register, diensten, taken, snelkoppelingen, actieve programma's)
- `names.rs`: namen en paden vergelijken
- `judge.rs`: het oordeel over één map, met de beschermde lijst. Zuivere logica, dus goed te testen
- `scan.rs`: de gekozen plekken langslopen
- `custom.rs`: welke mappen je zelf mag toevoegen
- `menu.rs`: de menubalk en het thema
- `saves.rs`: plekken waar games hun saves bewaren, uit `data/saves.txt`
- `remove.rs`: weggooien en terugzetten, met alle controles. De enige plek die iets verplaatst
- `store.rs`: het logboek en de lijst "altijd houden"
- `lib.rs`: de commando's die het venster kan aanroepen
- `src`: het venster

Je logboek en de lijst "altijd houden" staan in `%APPDATA%\app.cleanup.desktop`. Zet `CLEANUP_DATA` op een andere map om te testen zonder die te raken.

De saveplekken komen van [Ludusavi](https://github.com/mtkennerly/ludusavi-manifest) (MIT, zie `src-tauri/data/saves-LICENSE.txt`).

## Nieuwe versie

1. Zet het versienummer in `package.json`, `package-lock.json`, `src-tauri/Cargo.toml` en `src-tauri/tauri.conf.json`, en schrijf in `CHANGELOG.md` wat er nieuw is.
2. Commit, en start `npm run release -- --publish`.

De installers staan bij de releases van deze repo. Versies tot en met 0.9.2 zoeken updates nog in `cleanup-releases`; daarom komt elke versie daar ook te staan.

**De sleutel**: updates worden ondertekend met `%USERPROFILE%\.tauri\cleanup.key`. Die hoort nooit op GitHub. Bewaar een kopie op een veilige plek: zonder die sleutel kunnen bestaande installaties niet meer bijgewerkt worden.
