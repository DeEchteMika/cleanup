# CleanUp

Een losse Windows-app die resten van verwijderde programma's vindt. De app zoekt en legt uit, jij beslist.
Techniek: Tauri met Rust, net als Control Center.

**Hoofdregel: bij twijfel blijft het staan.** Een rest missen is niet erg, iets belangrijks weggooien wel.

## Wat scant hij

Je vinkt zelf aan wat er gescand wordt:

- AppData (Roaming, Local, Local\Programs en LocalLow)
- ProgramData
- Program Files en Program Files (x86)
- Je map Temp, met een eigen tabblad
- Mappen die je zelf toevoegt

## Hoe herkent hij een rest

Dat een programma niet in de lijst van Windows staat, is niet genoeg bewijs. De app zoekt eerst naar redenen om een map te **houden**:

1. Hoort de map bij een geïnstalleerd programma of een Store-app (naam, uitgever, installatiemap)?
2. Verwijst een dienst, opstartitem, geplande taak, snelkoppeling of PATH ernaar?
3. Is er nu een programma actief vanuit die map? (Of een bestand in gebruik is, controleren we vlak voor het verwijderen, vanaf v0.2.)
4. Is er kort geleden nog iets in gewijzigd?
5. Staat er iets persoonlijks in: saves, werelden, screenshots, documenten, projecten, sleutels of wachtwoorden?

Daarna krijgt elke map een label, altijd met de redenen erbij:

| Label | Betekenis | Verwijderen |
|---|---|---|
| Waarschijnlijk een rest | Geen enkele reden om te houden, en wel bewijs dat het programma weg is | Kan, na zelf aanvinken |
| Twijfel | Onbekend, of er staat iets persoonlijks in | Pas na openen en apart bevestigen |
| In gebruik | Hoort bij iets dat er nog is | Kan niet |
| Beschermd | Windows, drivers, beveiliging en gedeelde onderdelen | Kan niet |

Bewijs dat een programma weg is: Windows verwijst nog naar een bestand dat er niet meer is, onthoudt dat je het
ooit gestart hebt, of heeft een spookvermelding in de programmalijst. Alleen de schijf van Windows telt mee, want
onder een andere letter kan nu een andere schijf hangen. Een map zonder bestanden mag ook een rest zijn.

Spookvermeldingen (in de programmalijst, maar het programma is weg) toont de app apart. Ze worden niet verwijderd.

Binnen de map `Microsoft` wordt alleen Edge beoordeeld. WebView2 is beschermd: veel apps hebben het nodig, ook deze.

Kan de app iets niet lezen of controleren, dan is het nooit "waarschijnlijk een rest".

## Voorbeelden van deze laptop (2026-12-29)

Deze gevallen worden tests. De verwachting is een eerste inschatting op basis van naam, datum en programmalijst.

| Map | Verwachting | Waarom |
|---|---|---|
| Roaming\McAfee, Roaming\iMobie | Rest | Programma staat niet meer in de lijst, lang niet gewijzigd |
| Local\BlueStacks X | Rest | Programma staat niet meer in de lijst, map gewijzigd in augustus 2026 |
| Local\Steam | Twijfel | Steam is weg, maar er staan inloggegevens van de ingebouwde browser in |
| Program Files (x86)\Microsoft\Edge | Rest | Edge is verwijderd |
| Local\Microsoft\Edge | Twijfel | Bladwijzers en misschien wachtwoorden |
| Program Files (x86)\EasyAntiCheat_EOS | Twijfel | Wordt door meerdere spellen gedeeld |
| Roaming\obs-studio | Twijfel | Zelfgemaakte scènes |
| Roaming\EldenRing, Local\Pal | Twijfel | Waarschijnlijk saves |
| Roaming\.minecraft | Twijfel | Bevat werelden en screenshots |
| Program Files\Common Files\PUBG | In gebruik | De dienst zksvc staat er nog en verwijst ernaar |
| Local\ms-playwright, Local\pdk-ontwerp-cache | Twijfel | Van ontwikkeltools, die niet in de programmalijst staan |
| Local\Perplexity | In gebruik | Hoort bij de browser Comet: andere naam dan het programma |
| ProgramData\Package Cache | Beschermd | Nodig om programma's te repareren of verwijderen |

## Veiligheid bij weggooien

- Niets is vooraf aangevinkt.
- Definitief verwijderen kan alleen met "Empty Recycle Bin". De vraag laat apart zien wat niet van CleanUp komt, en dat kun je laten liggen. Nooit gaat er iets weg wat niet eerst in de vraag stond.
- Quick clean neemt alleen mee wat Rust zelf zeker genoeg vindt (`judge::sure`): caches, oude Temp en lege mappen. Nooit een map met bestanden erin, nooit twijfel, nooit uit eigen mappen of van andere schijven.
- Caches komen uit een vaste lijst met precieze plekken (`caches.rs`). Een map die toevallig Cache heet telt niet. Service Worker, IndexedDB en cookies blijven staan.
- Alles gaat naar de prullenbak. Past iets daar niet in, dan blijft het staan.
- Een volle prullenbak kan oudere inhoud kwijtraken. Daarom moet het er samen met wat er al in zit bij passen.
- Vlak voor het weggooien worden alle controles opnieuw gedaan. Is er iets veranderd of in gebruik, dan blijft de map staan.
- Twijfel kan alleen na een vraag "Are you sure?" met de redenen erbij.
- In mappen die je zelf toevoegt is alles twijfel, tenzij er een programma in stond dat nu weg is. Te ruime keuzes en mappen van Windows worden geweigerd.
- In Temp is alleen oud wat niet gemaakt of gewijzigd is sinds de laatste keer opstarten, en ook niet in de laatste dag. De aanmaakdatum telt mee, want uitgepakte bestanden houden hun oude wijzigingsdatum. Alleen `AppData\Local\Temp` telt, niet de variabele TEMP.
- De vorige uitslag is alleen om te bekijken. Aanvinken kan pas na een nieuwe scan.
- Boven 20 mappen of 5 GB vraagt de app een extra bevestiging.
- De regels zitten in Rust en gelden altijd, wat het venster ook vraagt.
- Hoofdmappen zoals AppData zelf kunnen nooit weg. Links naar andere mappen worden niet gevolgd.
- De app krijgt nooit beheerdersrechten, en er is geen eigen hulpje: de app staat in een map die elk programma kan aanpassen. Mappen in Program Files en ProgramData verplaatst Windows zelf, met zijn eigen vraag (`elevate.rs`). Ze gaan nooit mee in Quick clean.
- Windows zou iets definitief verwijderen als het niet in de prullenbak kan. `Careful` houdt dat tegen, en ook een map die intussen een link is geworden.
- Het register wordt niet aangepast. Microsoft ondersteunt het opschonen daarvan niet.
- Het logboek wordt bijgewerkt voordat er iets verplaatst wordt. Lukt dat niet, dan gebeurt er niets.

## Stappen

- [x] **v0.1: alleen kijken**
- [x] **v0.2: veilig opruimen**: prullenbak, logboek met terugzetten, altijd houden, gamelijst, updateknop
- [x] **v0.3: Windows-look**: menubalk, tabel, vakjes met reden, zelf mappen kiezen, licht/donker
- [x] **v0.4: Engels**: de hele app in het Engels, tabblad All, een vraag met de reden bij twijfel
- [x] **v0.4.1: nieuw icoon**: map die verkruimelt in vuurkleuren
- [x] **v0.5: Temp en openen**: Temp opruimen in een eigen tabblad, scannen bij het openen met intussen de vorige uitslag
- [x] **v0.5.1: Select all**: knop met het aantal en de grootte erbij, voor Temp en Leftovers; icoon nu een rode map met vuur
- [x] **v0.5.2: selecteren gerepareerd**: Select all en Select none in elk tabblad op dezelfde plek
- [x] **v0.5.3: Select all in elk tabblad**
- [x] **v0.6: Quick clean en caches**: één klik voor alles wat zeker is; caches uit een vaste lijst
- [x] **v0.7: Overview en cirkel**: weggegooid per klik, terugzetten per groep; cirkel met de verdeling; openen gaat altijd goed, ook als er iets kapot is onthouden
- [x] **v0.8: Program Files en ProgramData**: Windows verplaatst ze zelf en vraagt toestemming
- [x] **v0.9: meer plekken**: andere vaste schijven (standaard uit), verborgen programmamappen in je gebruikersmap, dode snelkoppelingen. Niets hiervan gaat mee in Quick clean. Mappen met sleutels of gesprekken (`SECRET` in `judge.rs`) blijven altijd staan
- [x] **v0.9.1: Drives**: één lijst met alle vaste schijven
- [x] **v0.9.2: veiligheid**: twee agents hebben geprobeerd CleanUp kapot te krijgen; de gevallen staan als test in `mod hard_cases`
- [ ] **Later**: groeperen per programma, zoeken, in een map kijken, caches van npm, pip en Playwright, grote, oude en dubbele bestanden, zip-kopie bij twijfel
- [ ] **Misschien**: bijhouden wat programma's achterlaten
