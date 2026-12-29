// Alle teksten bij wat Rust doorgeeft.

export const TABS = {
  leftover: ["Resten", "Waarschijnlijk een rest: het programma lijkt weg, en er is geen reden gevonden om de map te houden."],
  doubt: ["Twijfel", "Onbekend, kort geleden gewijzigd, of er staat misschien iets persoonlijks in. Bekijk een map eerst, dan kun je hem aanvinken."],
  kept: ["Altijd houden", "Door jou gekozen. Deze mappen kunnen niet weg tot je dat weer uitzet."],
  inUse: ["In gebruik", "Hoort bij iets dat nog op je laptop staat. Deze mappen blijven altijd staan."],
  protected: ["Beschermd", "Van Windows, drivers of gedeeld door meerdere programma's. Deze mappen blijven altijd staan."],
  ghosts: ["Spookvermeldingen", "Staan nog in de programmalijst van Windows, maar het programma zelf is niet gevonden."],
  log: ["Logboek", "Alles wat je met CleanUp hebt weggegooid. Terugzetten kan zolang de map nog in de prullenbak staat."],
};

export const AREAS = {
  roaming: "AppData\\Roaming",
  local: "AppData\\Local",
  localPrograms: "AppData\\Local\\Programs",
  localLow: "AppData\\LocalLow",
  programData: "ProgramData",
  programFiles: "Program Files",
  programFilesX86: "Program Files (x86)",
  commonFiles: "Common Files",
};

export const SOURCES = {
  programs: "de programmalijst",
  packages: "de Store-apps",
  traces: "eerder gestarte programma's",
  running: "actieve programma's",
  services: "de diensten",
  startup: "de opstartitems",
  components: "de onderdelen in Windows",
  path: "het zoekpad",
  tasks: "de geplande taken",
  shortcuts: "de snelkoppelingen",
};

export const days = (n) => (n === 0 ? "vandaag" : n === 1 ? "gisteren" : n < 60 ? `${n} dagen geleden` : n < 730 ? `${Math.round(n / 30.4)} maanden geleden` : `${Math.floor(n / 365)} jaar geleden`);

const REASONS = {
  program: (d) => `Hoort bij ${d}, dat nog geïnstalleerd is.`,
  publisher: (d) => `Er staat nog een programma van ${d} op je laptop.`,
  package: (d) => `Hoort bij de Store-app ${d}.`,
  service: (d) => `De dienst ${d} gebruikt deze map.`,
  startup: (d) => `Start mee met Windows: ${d}.`,
  appPath: (d) => `Windows kent hier een programma: ${d}.`,
  component: (d) => `Bij Windows aangemeld als onderdeel: ${d}`,
  path: (d) => `Staat in de omgevingsvariabele ${d}.`,
  task: (d) => `Een geplande taak gebruikt: ${d}`,
  shortcut: (d) => `De snelkoppeling ${d} wijst hierheen.`,
  running: (d) => `Nu actief: ${d}`,
  elsewhere: (d) => `Hoort zo te zien bij: ${d}`,
  protected: () => "Staat op de vaste lijst met beschermde mappen.",
  personal: (d) => `Er staat misschien iets persoonlijks in: ${d}`,
  unreadable: (d) => `${d} ${d === "1" ? "onderdeel kon" : "onderdelen konden"} niet gelezen worden.`,
  links: (d) => `Bevat ${d} ${d === "1" ? "link" : "links"} naar een andere plek.`,
  sourceFailed: () => "Niet alle controles zijn gelukt.",
  recent: (d) => `Kort geleden nog gewijzigd: ${days(Number(d))}.`,
  noDate: () => "De laatste wijziging is niet te bepalen.",
  shared: () => "Wordt gedeeld door meerdere programma's.",
  gameData: () => "Spellen bewaren hier vaak hun voortgang.",
  hasProgram: (d) => `Er staat nog een programma in dat je hebt gestart: ${d}`,
  startedElsewhere: (d) => `Ergens anders staat dit programma nog: ${d}`,
  similar: (d) => `De naam lijkt op ${d}.`,
  unknown: () => "Geen bewijs gevonden dat het programma verwijderd is.",
  goneProgram: (d) => `${d} is niet meer geïnstalleerd.`,
  goneReference: (d) => `Windows verwijst nog naar een bestand dat weg is: ${d}`,
  goneTrace: (d) => `Dit programma heb je ooit gestart en is nu weg: ${d}`,
  ownFolder: () => "Staat in een map die je zelf hebt toegevoegd. Alleen jij weet of dit weg mag.",
  empty: () => "Er staan geen bestanden in.",
  save: (d) => `Hier staan saves van ${d}.`,
  executables: (d) => `Let op: er ${d === "1" ? "staat nog 1 programma" : `staan nog ${d} programma's`} (.exe) in.`,
};

// Waarom iets niet kan. Alles wat hier niet staat, is een gewone reden van hierboven.
const PROBLEMS = {
  busy: () => "CleanUp is nog met iets anders bezig.",
  failed: (d) => `Dat is niet gelukt.${d ? ` Windows meldt: ${d}` : ""}`,
  kept: () => "Je hebt gekozen om deze map altijd te houden.",
  needsAdmin: () => "Hier zijn beheerdersrechten voor nodig. Dat komt in de volgende versie.",
  notOpened: () => "Bekijk de map eerst: dubbelklik erop, of kies Map tonen.",
  notAllowed: () => "Deze map mag niet weg.",
  notListed: () => "Deze map staat niet in de laatste uitslag. Scan opnieuw.",
  notReviewed: () => "Bevestig eerst dat je de lijst bekeken hebt.",
  missing: () => "De map bestaat niet meer.",
  moved: () => "De map is vervangen of staat achter een link.",
  changed: () => "De map is veranderd sinds de scan. Scan opnieuw.",
  fileInUse: (d) => `Een programma gebruikt nog een bestand in deze map: ${d}`,
  binFull: () => "Dit past niet meer in de prullenbak. Leeg die eerst zelf, als er niets meer in staat dat je nodig hebt.",
  binOff: () => "De prullenbak staat uit voor deze schijf. CleanUp gooit niets definitief weg.",
  binUnknown: () => "De prullenbak kon niet gecontroleerd worden.",
  noLog: () => "Het logboek kon niet worden bijgewerkt.",
  logUnreadable: () => "Het logboek is niet leesbaar. Daarom gooit CleanUp nu niets weg.",
  keepUnreadable: () => "De lijst Altijd houden is niet leesbaar. Daarom scant CleanUp nu niet.",
  noSave: () => "Je keuze kon niet worden opgeslagen.",
  notInBin: () => "De map staat niet meer in de prullenbak.",
  alreadyThere: () => "Op de oude plek staat al een nieuwe map. Die wordt niet overschreven.",
  findUpdate: (d) => `Zoeken naar updates is niet gelukt: ${d}`,
  installUpdate: (d) => `Bijwerken is niet gelukt, er is niets veranderd: ${d}`,
  partly: () => "Een deel van de map is misschien al verplaatst. Kijk in de prullenbak en zet het zo nodig zelf terug.",
  restoredPartly: () => "De map staat terug, maar is niet precies gelijk aan wat er weggegooid was. Kijk hem even na.",
  foldersUnreadable: () => "De lijst met toegevoegde mappen is niet leesbaar. Daarom scant CleanUp nu niet.",
  network: () => "Mappen op het netwerk kunnen niet. Daar is geen prullenbak.",
  alreadyListed: () => "Deze map staat al in de lijst.",
  systemFolder: () => "Deze map is van Windows, van geïnstalleerde programma's of van een andere gebruiker. Die kun je niet toevoegen.",
  tooBroad: () => "Deze map is te ruim: Windows of je hele gebruikersmap zit erin. Kies een map daarbinnen.",
  parentGone: () => "De map waar dit in stond, bestaat niet meer.",
};
export const explain = (problem) => (problem?.kind ? (PROBLEMS[problem.kind] ?? REASONS[problem.kind] ?? (() => problem.kind))(problem.detail) : String(problem));
export const folders = (n) => `${n} ${n === 1 ? "map" : "mappen"}`;

export function size(bytes) {
  const units = ["bytes", "kB", "MB", "GB"];
  let at = 0;
  while (bytes >= 1000 && at < 3) {
    bytes /= 1000;
    at += 1;
  }
  return `${bytes.toLocaleString("nl-NL", { maximumFractionDigits: at > 1 && bytes < 100 ? 1 : 0 })} ${units[at]}`;
}
