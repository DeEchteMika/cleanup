# CleanUp

Windows-app die resten van verwijderde programma's vindt. Jij kiest wat weg mag, en alles gaat naar de prullenbak. Zie `PLAN.md` voor de regels en de volgende stappen.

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

De installers komen in de openbare repo `cleanup-releases`, want daar kan de app zonder inloggen bij. Deze repo blijft privé.

**De sleutel**: updates worden ondertekend met `%USERPROFILE%\.tauri\cleanup.key`. Die hoort nooit op GitHub. Bewaar een kopie op een veilige plek: zonder die sleutel kunnen bestaande installaties niet meer bijgewerkt worden.
