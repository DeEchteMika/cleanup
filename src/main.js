import { initUpdates } from "./update.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (selector) => document.querySelector(selector);

function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
}

const TABS = {
  leftover: ["Waarschijnlijk een rest", "Het programma lijkt weg, en er is geen reden gevonden om de map te houden."],
  doubt: ["Twijfel", "Onbekend, kort geleden gewijzigd, of er staat misschien iets persoonlijks in. Bekijk een map eerst; daarna kun je hem per stuk weggooien."],
  kept: ["Altijd houden", "Door jou gekozen. Deze mappen kunnen niet weg tot je dat weer uitzet."],
  inUse: ["In gebruik", "Hoort bij iets dat nog op je laptop staat. Deze mappen blijven altijd staan."],
  protected: ["Beschermd", "Van Windows, drivers of gedeeld door meerdere programma's. Deze mappen blijven altijd staan."],
  ghosts: ["Spookvermeldingen", "Staan nog in de programmalijst van Windows, maar het programma zelf is niet gevonden."],
};

const AREAS = {
  roaming: "AppData\\Roaming",
  local: "AppData\\Local",
  localPrograms: "AppData\\Local\\Programs",
  localLow: "AppData\\LocalLow",
  programData: "ProgramData",
  programFiles: "Program Files",
  programFilesX86: "Program Files (x86)",
  commonFiles: "Common Files",
};

const SOURCES = {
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

const days = (n) => (n === 0 ? "vandaag" : n === 1 ? "gisteren" : n < 60 ? `${n} dagen geleden` : n < 730 ? `${Math.round(n / 30.4)} maanden geleden` : `${Math.floor(n / 365)} jaar geleden`);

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
  empty: () => "Er staan geen bestanden in.",
  save: (d) => `Hier staan saves van ${d}.`,
  executables: (d) => `Let op: er ${d === "1" ? "staat nog 1 programma" : `staan nog ${d} programma's`} (.exe) in.`,
};

// Waarom iets niet kan. Alles wat hier niet staat, is een gewone reden van hierboven.
const PROBLEMS = {
  busy: () => "CleanUp is nog met iets anders bezig.",
  failed: (d) => `Dat is niet gelukt.${d ? ` Windows meldt: ${d}` : ""}`,
  kept: () => "Je hebt gekozen om deze map altijd te houden.",
  needsAdmin: () => "Hier zijn beheerdersrechten voor nodig. Dat kan CleanUp nog niet.",
  notOpened: () => "Bekijk de map eerst met Map tonen.",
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
  parentGone: () => "De map waar dit in stond, bestaat niet meer.",
};
const explain = (problem) => (problem?.kind ? (PROBLEMS[problem.kind] ?? REASONS[problem.kind] ?? (() => problem.kind))(problem.detail) : String(problem));
const folders = (n) => `${n} ${n === 1 ? "map" : "mappen"}`;

function size(bytes) {
  const units = ["bytes", "kB", "MB", "GB"];
  let at = 0;
  while (bytes >= 1000 && at < 3) {
    bytes /= 1000;
    at += 1;
  }
  return `${bytes.toLocaleString("nl-NL", { maximumFractionDigits: at > 1 && bytes < 100 ? 1 : 0 })} ${units[at]}`;
}

// Hetzelfde als MANY_FOLDERS en MANY_BYTES in remove.rs; Rust controleert het nog eens.
const MANY_FOLDERS = 20;
const MANY_BYTES = 5e9;

let report = null;
let tab = "leftover";
let working = false;
const chosen = new Set();
const opened = new Set();

const inTab = (name) => {
  if (name === "ghosts") return report.ghosts;
  if (name === "kept") return report.found.filter((f) => f.kept);
  return report.found.filter((f) => f.label === name && !f.kept);
};

function fail(error) {
  $("#error").textContent = explain(error);
  $("#error").hidden = false;
  $("main").scrollTo({ top: 0 });
}

function clearMessages() {
  $("#error").hidden = $("#done").hidden = $("#failed").hidden = true;
}

/** Eén ding tegelijk, met een balk als het even duurt. */
async function busy(text, job) {
  if (working) return;
  working = true;
  clearMessages();
  $("#busy-text").textContent = text;
  $("#bar").removeAttribute("value");
  $("#busy").hidden = false;
  $("#result").inert = $("#log").inert = true;
  $("#scan").disabled = $("#to-log").disabled = $("#places fieldset").disabled = true;
  try {
    await job();
  } catch (error) {
    fail(error);
  } finally {
    working = false;
    $("#busy").hidden = true;
    $("#result").inert = $("#log").inert = false;
    $("#scan").disabled = $("#to-log").disabled = $("#places fieldset").disabled = false;
  }
}

function action(text, label, run) {
  const button = el("button", { type: "button", textContent: text });
  button.setAttribute("aria-label", label);
  button.addEventListener("click", () => run().catch(fail));
  return button;
}

function folderRow(found) {
  const about = [AREAS[found.area]];
  if (found.age !== null) about.push(`gewijzigd: ${days(found.age)}`);
  if (found.files !== null) about.push(`${found.files.toLocaleString("nl-NL")} ${found.files === 1 ? "bestand" : "bestanden"}`);
  const free = found.label === "leftover" || found.label === "doubt";
  const buttons = el("div", { className: "actions" });
  const row = el(
    "li",
    {},
    el(
      "div",
      { className: "text" },
      el("div", { className: "name", textContent: found.name }),
      el("div", { className: "sub", textContent: about.join(" · ") }),
      el("ul", { className: "reasons" }, ...found.reasons.map((r) => el("li", { textContent: explain(r) }))),
    ),
    el("b", { className: "size", textContent: found.bytes === null ? "" : size(found.bytes) }),
    buttons,
  );

  let remove = null;
  buttons.append(
    action("Map tonen", `${found.name} tonen in Verkenner`, async () => {
      await invoke("open_folder", { path: found.path });
      opened.add(found.path);
      if (remove) remove.disabled = false;
      row.querySelector(".hint")?.remove();
    }),
  );
  if (free) {
    buttons.append(
      action(found.kept ? "Niet meer houden" : "Altijd houden", `${found.name}: ${found.kept ? "niet meer altijd houden" : "altijd houden"}`, async () => {
        await invoke("set_kept", { path: found.path, keep: !found.kept });
        found.kept = !found.kept;
        chosen.delete(found.path);
        show();
      }),
    );
  }
  if (free && !found.kept && found.can_trash) {
    if (found.label === "leftover") {
      const box = el("input", { type: "checkbox", checked: chosen.has(found.path) });
      box.setAttribute("aria-label", `${found.name} kiezen`);
      box.addEventListener("change", () => {
        if (box.checked) chosen.add(found.path);
        else chosen.delete(found.path);
        showChosen();
      });
      row.prepend(box);
    } else {
      remove = action("Naar prullenbak…", `${found.name} naar de prullenbak`, () => trash([found]));
      remove.className = "danger";
      remove.disabled = !opened.has(found.path);
      buttons.append(remove);
      if (remove.disabled) row.querySelector(".text").append(el("div", { className: "sub hint", textContent: "Bekijk de map eerst. Daarna kun je hem weggooien." }));
    }
  } else if (free && !found.kept) {
    row.querySelector(".text").append(el("div", { className: "sub", textContent: PROBLEMS.needsAdmin() }));
  }
  return row;
}

const ghostRow = (ghost) =>
  el(
    "li",
    {},
    el(
      "div",
      { className: "text" },
      el("div", { className: "name", textContent: ghost.name }),
      el("div", { className: "sub", textContent: ghost.publisher || "Uitgever onbekend" }),
      el("ul", { className: "reasons" }, el("li", { textContent: ghost.missing ? `Bestaat niet meer: ${ghost.missing}` : "Er is geen programma bij bekend." })),
    ),
  );

const picked = () => report.found.filter((f) => chosen.has(f.path));
const total = (rows) => rows.reduce((sum, row) => sum + (row.bytes ?? 0), 0);

function showChosen() {
  const rows = picked();
  $("#chosen").hidden = tab !== "leftover" || !rows.length;
  $("#chosen-text").textContent = `${folders(rows.length)} gekozen, samen ${size(total(rows))}`;
}

function show() {
  $("#tabs").replaceChildren(
    ...Object.entries(TABS).map(([name, [title]]) => {
      const button = el("button", { type: "button" }, title, el("span", { textContent: inTab(name).length }));
      button.setAttribute("aria-pressed", name === tab);
      button.addEventListener("click", () => {
        tab = name;
        show();
        $('#tabs [aria-pressed="true"]').focus();
      });
      return button;
    }),
  );
  const rows = inTab(tab);
  $("#about").textContent = TABS[tab][1] + (total(rows) ? ` Samen ${size(total(rows))}.` : "");
  $("#rows").replaceChildren(...rows.map(tab === "ghosts" ? ghostRow : folderRow));
  $("#nothing").hidden = rows.length > 0;
  showChosen();
}

/** Vraagt om bevestiging. Bij veel mappen of een twijfelgeval moet je ook een vinkje zetten. */
function confirmed(rows) {
  const dialog = $("#confirm");
  const doubt = rows.some((f) => f.label === "doubt");
  const many = rows.length > MANY_FOLDERS || total(rows) > MANY_BYTES;
  $("#confirm-title").textContent = rows.length === 1 ? `${rows[0].name} naar de prullenbak?` : `${folders(rows.length)} naar de prullenbak?`;
  $("#confirm-text").textContent = `Samen ${size(total(rows))}. Je kunt ze terugzetten zolang ze in de prullenbak staan.`;
  if (rows.length === 1) $("#confirm-text").textContent = `${size(total(rows))}. Je kunt de map terugzetten zolang hij in de prullenbak staat.`;
  $("#confirm-list").replaceChildren(
    ...rows.map((f) => {
      const warnings = f.reasons.filter((r) => f.label === "doubt" || r.kind === "executables").map(explain);
      return el("li", {}, el("b", { textContent: f.name }), ` ${AREAS[f.area]}, ${size(f.bytes)}`, ...warnings.map((w) => el("div", { className: "sub", textContent: w })));
    }),
  );
  const check = $("#confirm-check input");
  $("#confirm-check").hidden = !(doubt || many);
  $("#confirm-check span").textContent = doubt ? "Ik heb gekeken en heb niets uit deze map nodig" : "Ik heb de hele lijst bekeken";
  check.checked = false;
  $("#confirm-yes").disabled = doubt || many;
  check.onchange = () => ($("#confirm-yes").disabled = !check.checked);
  dialog.returnValue = "no";
  dialog.showModal();
  return new Promise((resolve) => dialog.addEventListener("close", () => resolve(dialog.returnValue === "yes"), { once: true }));
}

async function trash(rows) {
  if (working || !rows.length || !(await confirmed(rows))) return;
  await busy("Alles nog een keer controleren…", async () => {
    const outcomes = await invoke("trash_folders", { paths: rows.map((f) => f.path), reviewed: true });
    const gone = outcomes.filter((o) => !o.refused);
    const stayed = outcomes.filter((o) => o.refused);
    report.found = report.found.filter((f) => !gone.some((o) => o.path === f.path));
    chosen.clear();
    show();
    $("#done").replaceChildren(
      el("p", { textContent: gone.length ? `${folders(gone.length)} naar de prullenbak, samen ${size(total(gone))}. Terugzetten kan in het logboek.` : "Er is niets weggegooid." }),
    );
    if (stayed.length) {
      $("#done").append(el("p", { textContent: `${folders(stayed.length)} ${stayed.length === 1 ? "is" : "zijn"} blijven staan:` }), el("ul", {}, ...stayed.map((o) => el("li", { textContent: `${o.name}: ${explain(o.refused)}` }))));
    }
    $("#done").hidden = false;
    $("main").scrollTo({ top: 0 });
  });
}

const STATES = {
  started: "Onderbroken. Kijk zelf of de map er nog staat.",
  restored: "Teruggezet",
  failed: "Niet gelukt, de map is blijven staan",
};

async function showLog() {
  const log = await invoke("get_log");
  $("#log-rows").replaceChildren(
    ...log.map((entry) => {
      const when = new Date(entry.at * 1000).toLocaleString("nl-NL", { day: "numeric", month: "long", year: "numeric", hour: "2-digit", minute: "2-digit" });
      const state = STATES[entry.state] ?? (entry.can_restore ? "In de prullenbak" : "Niet meer in de prullenbak gevonden");
      const row = el(
        "li",
        {},
        el(
          "div",
          { className: "text" },
          el("div", { className: "name", textContent: entry.name }),
          el("div", { className: "sub", textContent: `${when} · ${state}` }),
          el("div", { className: "sub", textContent: entry.path }),
          el("ul", { className: "reasons" }, ...entry.why.map((r) => el("li", { textContent: explain(r) }))),
        ),
        el("b", { className: "size", textContent: size(entry.bytes) }),
      );
      if (entry.can_restore) {
        const back = action("Terugzetten", `${entry.name} terugzetten`, () =>
          busy("Terugzetten…", async () => {
            await invoke("restore", { id: entry.id });
            await showLog();
            $("#done").replaceChildren(el("p", { textContent: `${entry.name} staat weer op zijn oude plek. Scan opnieuw om hem in de lijst te zien.` }));
            $("#done").hidden = false;
          }),
        );
        row.append(el("div", { className: "actions" }, back));
      }
      return row;
    }),
  );
  $("#log-nothing").hidden = log.length > 0;
}

function page(log) {
  $("#log").hidden = !log;
  $("#places").hidden = $("#scan").hidden = log;
  $("#result").hidden = log || !report;
  $("#to-log").textContent = log ? "Terug" : "Logboek";
}

$("#to-log").addEventListener("click", async () => {
  clearMessages();
  const log = $("#log").hidden;
  page(log);
  if (log) await showLog().catch(fail);
});
$("#clear").addEventListener("click", () => {
  chosen.clear();
  show();
});
$("#trash").addEventListener("click", () => trash(picked()));

$("#places").addEventListener("submit", (event) => {
  event.preventDefault();
  const areas = [...document.querySelectorAll("#places input:checked")].flatMap((box) => box.value.split(","));
  if (!areas.length) return fail("Kies minstens één plek om te scannen.");
  $("#result").hidden = true;
  busy("Kijken welke programma's er zijn…", async () => {
    report = null;
    chosen.clear();
    opened.clear();
    report = await invoke("start_scan", { areas });
    tab = "leftover";
    show();
    page(false);
    $("#scan").textContent = "Opnieuw scannen";
    if (report.failed.length) {
      $("#failed").textContent = `Niet alles kon gecontroleerd worden: ${report.failed.map((f) => SOURCES[f] ?? f).join(", ")}. Wat hieronder staat kan dus onvolledig zijn.`;
      $("#failed").hidden = false;
    }
  });
});

listen("progress", ({ payload: [done, all] }) => {
  // Meldingen kunnen door elkaar binnenkomen; de balk gaat niet terug.
  if (done < ($("#bar").hasAttribute("value") ? $("#bar").value : 0)) return;
  $("#bar").max = all;
  $("#bar").value = done;
  $("#busy-text").textContent = `Mappen bekijken: ${done} van ${all}`;
});
listen("wait", () => ($("#busy-text").textContent = "Nog even: CleanUp verplaatst nu iets. Daarna kun je het venster sluiten."));
listen("trashing", ({ payload: [done, all] }) => {
  $("#bar").max = all;
  $("#bar").value = done;
  $("#busy-text").textContent = `Controleren en naar de prullenbak: ${done + 1} van ${all}`;
});

initUpdates(explain);
