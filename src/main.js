import { AREAS, SOURCES, TABS, days, explain, folders, size } from "./text.js";
import { initUpdates } from "./update.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (selector) => document.querySelector(selector);

function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
}

// Hetzelfde als MANY_FOLDERS en MANY_BYTES in remove.rs; Rust controleert het nog eens.
const MANY_FOLDERS = 20;
const MANY_BYTES = 5e9;

const STATES = {
  started: "Onderbroken, kijk zelf of de map er nog staat",
  restored: "Teruggezet",
  failed: "Niet gelukt, de map is blijven staan",
};

let report = null;
let log = [];
let own = [];
let tab = "leftover";
let selected = null; // pad van een map, of nummer in het logboek
let working = false;
const sorting = {}; // per tabblad: [kolom, aflopend]
const chosen = new Set();
const opened = new Set();

/* ---------- Meldingen ---------- */

const say = (text) => ($("#status").textContent = text);

function message(title, ...content) {
  $("#message-title").textContent = title;
  $("#message-text").replaceChildren(...content);
  if (!$("#message").open) $("#message").showModal();
}

const fail = (error) => message(explain(error));

/** Eén ding tegelijk, met een balk onderin. */
async function busy(text, job) {
  if (working) return;
  working = true;
  say(text);
  $("#bar").removeAttribute("value");
  $("#bar").hidden = false;
  $("#body").inert = true;
  buttons();
  try {
    await job();
  } catch (error) {
    say("Niet gelukt");
    fail(error);
  } finally {
    working = false;
    $("#bar").hidden = true;
    $("#body").inert = false;
    buttons();
  }
}

/* ---------- De tabel ---------- */

const state = (entry) => STATES[entry.state] ?? (entry.can_restore ? "In de prullenbak" : "Niet meer in de prullenbak gevonden");
const moment = (at) => new Date(at * 1000).toLocaleString("nl-NL", { dateStyle: "short", timeStyle: "short" });
const where = (f) => (f.area === "custom" ? f.root : AREAS[f.area]);

// Titel, breedte, wat er staat, waarop je sorteert, en of het een getal is.
const FOLDER = [
  ["Naam", "24%", (f) => f.name, (f) => f.name.toLowerCase()],
  ["Plek", "18%", where, (f) => where(f).toLowerCase()],
  ["Grootte", "74px", (f) => (f.bytes === null ? "" : size(f.bytes)), (f) => f.bytes ?? -1, true],
  ["Bestanden", "74px", (f) => f.files?.toLocaleString("nl-NL") ?? "", (f) => f.files ?? -1, true],
  ["Gewijzigd", "134px", (f) => (f.age === null ? "" : days(f.age)), (f) => f.age ?? -1],
  ["Reden", "", (f) => (f.reasons[0] ? explain(f.reasons[0]) : ""), (f) => (f.reasons[0] ? explain(f.reasons[0]) : "")],
];
const GHOST = [
  ["Naam", "35%", (g) => g.name, (g) => g.name.toLowerCase()],
  ["Uitgever", "25%", (g) => g.publisher || "Onbekend", (g) => g.publisher.toLowerCase()],
  ["Reden", "", (g) => (g.missing ? `Bestaat niet meer: ${g.missing}` : "Er is geen programma bij bekend."), (g) => g.missing ?? ""],
];
const LOG = [
  ["Wanneer", "120px", (e) => moment(e.at), (e) => e.at],
  ["Naam", "22%", (e) => e.name, (e) => e.name.toLowerCase()],
  ["Grootte", "74px", (e) => size(e.bytes), (e) => e.bytes, true],
  ["Stand", "210px", state, state],
  ["Stond in", "", (e) => e.path, (e) => e.path.toLowerCase()],
];
const columns = () => (tab === "log" ? LOG : tab === "ghosts" ? GHOST : FOLDER);
const key = (row) => row.path && row.id === undefined ? row.path : (row.id ?? row.name);

function rowsOf(name) {
  if (name === "log") return log;
  if (!report) return [];
  if (name === "ghosts") return report.ghosts;
  if (name === "kept") return report.found.filter((f) => f.kept);
  return report.found.filter((f) => f.label === name && !f.kept);
}

function sorted() {
  const rows = [...rowsOf(tab)];
  if (!sorting[tab]) return rows;
  const [column, down] = sorting[tab];
  const value = columns()[column][3];
  const order = (a, b) => (typeof a === "string" ? a.localeCompare(b, "nl", { numeric: true }) : a - b);
  return rows.sort((a, b) => order(value(a), value(b)) * (down ? -1 : 1));
}

/** Waarom een map niet aangevinkt kan worden, of null als het mag. */
function blocked(f) {
  if (f.kept) return { kind: "kept" };
  if (f.label === "inUse" || f.label === "protected") return { kind: "notAllowed" };
  if (!f.can_trash) return { kind: "needsAdmin" };
  if (f.label === "doubt" && !opened.has(f.path)) return { kind: "notOpened" };
  return null;
}

const isFolder = () => tab !== "log" && tab !== "ghosts";
const current = () => rowsOf(tab).find((row) => key(row) === selected);

function box(f) {
  const why = blocked(f);
  const input = el("input", { type: "checkbox", checked: chosen.has(f.path), tabIndex: -1, title: why ? explain(why) : "" });
  input.setAttribute("aria-label", `${f.name} kiezen`);
  if (why) input.setAttribute("aria-disabled", "true");
  input.addEventListener("click", (event) => {
    if (why) event.preventDefault();
  });
  input.addEventListener("change", () => toggle(f, input.checked));
  return input;
}

function toggle(f, on) {
  const why = blocked(f);
  if (why) return say(`${f.name}: ${explain(why)}`);
  if (on) chosen.add(f.path);
  else chosen.delete(f.path);
  totals();
}

function tableRow(row) {
  const tr = el("tr", { tabIndex: -1 });
  tr.dataset.key = key(row);
  if (isFolder()) tr.append(el("td", { className: "box" }, box(row)));
  for (const [, , text, , number] of columns()) {
    const value = text(row);
    tr.append(el("td", { textContent: value, title: value, className: number ? "number" : "" }));
  }
  return tr;
}

function show() {
  $("#tabs").replaceChildren(
    ...Object.entries(TABS).map(([name, [title]]) => {
      const button = el("button", { type: "button", tabIndex: name === tab ? 0 : -1 }, title, el("span", { textContent: report || name === "log" ? rowsOf(name).length : "" }));
      button.setAttribute("role", "tab");
      button.setAttribute("aria-selected", name === tab);
      button.addEventListener("click", () => go(name));
      return button;
    }),
  );
  const heads = columns().map(([title, width, , , number], index) => {
    const [column, down] = sorting[tab] ?? [];
    const button = el("button", { type: "button" }, title, ...(column === index ? [el("i", { textContent: down ? "▼" : "▲" })] : []));
    button.addEventListener("click", () => {
      // Getallen beginnen bij de grootste.
      sorting[tab] = [index, column === index ? !down : Boolean(number)];
      show();
      $("thead tr").querySelectorAll("button")[index].focus();
    });
    const head = el("th", { className: number ? "number" : "" }, button);
    head.style.width = width;
    head.setAttribute("aria-sort", column === index ? (down ? "descending" : "ascending") : "none");
    return head;
  });
  if (isFolder()) {
    const head = el("th", { title: "Kiezen" });
    head.style.width = "26px";
    heads.unshift(head);
  }
  $("thead tr").replaceChildren(...heads);
  const rows = sorted();
  $("tbody").replaceChildren(...rows.map(tableRow));
  $("#nothing").textContent = rows.length ? "" : tab === "log" ? "Je hebt nog niets weggegooid." : report ? "Hier staat niets in." : "Kies links waar CleanUp moet zoeken en klik op Scannen.";
  if (!current()) selected = null;
  mark();
  totals();
}

async function go(name) {
  tab = name;
  selected = null;
  if (name === "log") log = await invoke("get_log").catch((error) => (fail(error), []));
  $("#list").scrollTo(0, 0);
  show();
  $('#tabs [aria-selected="true"]').focus();
}

/** Laat zien welke regel gekozen is, met de uitleg eronder. */
function mark(focus = false) {
  const rows = [...$("tbody").children];
  for (const tr of rows) {
    const on = tr.dataset.key === String(selected);
    tr.setAttribute("aria-selected", on);
    tr.tabIndex = on ? 0 : -1;
    if (on && focus) {
      tr.focus();
      tr.scrollIntoView({ block: "nearest" });
    }
  }
  if (rows.length && selected === null) rows[0].tabIndex = 0;
  details();
  buttons();
}

function details() {
  const row = current();
  const list = (reasons) => el("ul", {}, ...reasons.map((r) => el("li", { textContent: explain(r) })));
  const muted = (text) => el("p", { className: "muted", textContent: text });
  if (!row) {
    const about = TABS[tab][1];
    return $("#details").replaceChildren(el("h2", { textContent: TABS[tab][0] }), el("p", { textContent: about }));
  }
  if (tab === "log") {
    const parts = [el("h2", { textContent: row.name }), el("p", { textContent: `${state(row)}. Weggegooid op ${moment(row.at)}.` }), muted(row.path), list(row.why)];
    if (row.can_restore) {
      const button = el("button", { type: "button", id: "restore", textContent: "Terugzetten" });
      button.addEventListener("click", () => restore(row));
      parts.splice(2, 0, el("p", {}, button));
    }
    return $("#details").replaceChildren(...parts);
  }
  if (tab === "ghosts") return $("#details").replaceChildren(el("h2", { textContent: row.name }), el("p", { textContent: GHOST[2][2](row) }));
  const why = blocked(row);
  $("#details").replaceChildren(el("h2", { textContent: row.name }), muted(row.path), list(row.reasons), ...(why ? [el("p", { textContent: explain(why) })] : []));
}

function buttons() {
  const row = isFolder() ? current() : null;
  $("#scan").disabled = $("#add").disabled = $("#to-log").disabled = working;
  $("#open").disabled = working || !row;
  $("#keep").disabled = working || !row || !["leftover", "doubt"].includes(row.label);
  $("#keep span").textContent = row?.kept ? "Niet meer houden" : "Altijd houden";
  $("#trash").disabled = working || !chosen.size;
}

const total = (rows) => rows.reduce((sum, row) => sum + (row.bytes ?? 0), 0);
const picked = () => report?.found.filter((f) => chosen.has(f.path)) ?? [];

function totals() {
  const rows = picked();
  $("#chosen").textContent = rows.length ? `${folders(rows.length)} gekozen, ${size(total(rows))}` : "Niets gekozen";
  buttons();
}

/* ---------- Acties ---------- */

async function openFolder() {
  const row = isFolder() && current();
  if (!row || working) return;
  await invoke("open_folder", { path: row.path });
  opened.add(row.path);
  if (row.label === "doubt" && !blocked(row)) say(`${row.name} is bekeken. Je kunt hem nu aanvinken.`);
  show();
}

async function keep() {
  const row = isFolder() && current();
  if (!row || $("#keep").disabled) return;
  await invoke("set_kept", { path: row.path, keep: !row.kept });
  row.kept = !row.kept;
  chosen.delete(row.path);
  say(row.kept ? `${row.name} blijft altijd staan.` : `${row.name} staat niet meer bij Altijd houden.`);
  show();
}

/** Vraagt om bevestiging. Bij twijfel of veel mappen moet je ook een vinkje zetten. */
function confirmed(rows) {
  const dialog = $("#confirm");
  const doubt = rows.some((f) => f.label === "doubt");
  const check = doubt || rows.length > MANY_FOLDERS || total(rows) > MANY_BYTES;
  const one = rows.length === 1;
  $("#confirm-title").textContent = one ? `${rows[0].name} naar de prullenbak?` : `${folders(rows.length)} naar de prullenbak?`;
  $("#confirm-text").textContent = `${one ? "" : "Samen "}${size(total(rows))}. Terugzetten kan zolang ${one ? "de map" : "ze"} in de prullenbak ${one ? "staat" : "staan"}.`;
  $("#confirm-list").replaceChildren(
    ...rows.map((f) => {
      const warnings = f.reasons.filter((r) => f.label === "doubt" || r.kind === "executables").map(explain);
      return el("li", {}, el("b", { textContent: f.name }), ` ${where(f)}, ${size(f.bytes)}`, ...warnings.map((w) => el("small", { textContent: w })));
    }),
  );
  const input = $("#confirm-check input");
  $("#confirm-check").hidden = !check;
  $("#confirm-check span").textContent = doubt ? "Ik heb gekeken en heb hier niets meer uit nodig" : "Ik heb de hele lijst bekeken";
  input.checked = false;
  $("#confirm-yes").disabled = check;
  input.onchange = () => ($("#confirm-yes").disabled = !input.checked);
  dialog.returnValue = "no";
  dialog.showModal();
  $("#confirm-no").focus();
  // `yes` alleen als het ook echt bevestigd is; Rust weigert twijfel en grote aantallen zonder vinkje.
  return new Promise((resolve) => dialog.addEventListener("close", () => resolve(dialog.returnValue === "yes" && { reviewed: input.checked }), { once: true }));
}

async function trash() {
  const rows = picked();
  if (working || !rows.length) return;
  const answer = await confirmed(rows);
  if (!answer) return;
  await busy("Alles nog een keer controleren…", async () => {
    const outcomes = await invoke("trash_folders", { paths: rows.map((f) => f.path), reviewed: answer.reviewed });
    const gone = outcomes.filter((o) => !o.refused);
    const stayed = outcomes.filter((o) => o.refused);
    report.found = report.found.filter((f) => !gone.some((o) => f.path === o.path || f.path.startsWith(`${o.path}\\`)));
    chosen.clear();
    show();
    const text = gone.length ? `${folders(gone.length)} naar de prullenbak, samen ${size(total(gone))}.` : "Er is niets weggegooid.";
    say(text);
    if (stayed.length) {
      message(
        text,
        el("p", { textContent: `${folders(stayed.length)} ${stayed.length === 1 ? "is" : "zijn"} blijven staan:` }),
        el("ul", {}, ...stayed.map((o) => el("li", { textContent: `${o.name}: ${explain(o.refused)}` }))),
      );
    }
  });
}

const restore = (entry) =>
  busy("Terugzetten…", async () => {
    try {
      await invoke("restore", { id: entry.id });
      say(`${entry.name} staat weer op zijn oude plek. Scan opnieuw om hem in de lijst te zien.`);
    } finally {
      log = await invoke("get_log");
      show();
    }
  });

/* ---------- Waar zoeken ---------- */

const ticks = () => [...document.querySelectorAll("#places input")];
const remember = () => localStorage.setItem("off", JSON.stringify(ticks().filter((b) => !b.checked).map((b) => b.value)));

function showOwn(off = ticks().filter((b) => !b.checked).map((b) => b.value)) {
  $("#own").replaceChildren(
    ...own.map((path) => {
      const input = el("input", { type: "checkbox", value: path, checked: !off.includes(path) });
      const remove = el("button", { type: "button", textContent: "×", title: "Uit deze lijst halen. De map zelf blijft staan." });
      remove.setAttribute("aria-label", `${path} uit de lijst halen`);
      remove.addEventListener("click", async () => {
        try {
          await invoke("forget_folder", { path });
          own = own.filter((p) => p !== path);
          showOwn();
        } catch (error) {
          fail(error);
        }
      });
      return el("div", { title: path }, el("label", {}, input, el("span", { textContent: path })), remove);
    }),
  );
  $("#own-none").hidden = own.length > 0;
}

async function addFolder() {
  if (working) return;
  const path = await invoke("add_folder");
  if (!path) return;
  own.push(path);
  showOwn();
  say(`${path} is toegevoegd. Klik op Scannen.`);
}

function scan() {
  if (working) return;
  const on = ticks().filter((b) => b.checked).map((b) => b.value);
  const areas = on.filter((value) => value in AREAS);
  const mine = on.filter((value) => own.includes(value));
  if (!on.length) return message("Kies links minstens één plek om te zoeken.");
  busy("Kijken welke programma's er zijn…", async () => {
    report = null;
    selected = null;
    chosen.clear();
    opened.clear();
    tab = "leftover";
    show();
    report = await invoke("start_scan", { areas, folders: mine });
    show();
    say(`Klaar. ${folders(report.found.length)} bekeken.`);
    if (report.failed.length) {
      message("Niet alles kon gecontroleerd worden", el("p", { textContent: `Dit lukte niet: ${report.failed.map((f) => SOURCES[f] ?? f).join(", ")}. De lijst kan dus onvolledig zijn.` }));
    }
  });
}

/* ---------- Bediening ---------- */

const run = (job) => () => Promise.resolve(job()).catch(fail);
const ACTIONS = {
  scan: run(scan),
  add: run(addFolder),
  open: run(openFolder),
  keep: run(keep),
  trash: run(trash),
  log: run(() => !working && go("log")),
  clear: run(() => {
    chosen.clear();
    show();
  }),
  update: () => $("#find-update").click(),
  about: () => message($("#version").textContent, el("p", { textContent: "Zoekt resten van verwijderde programma's. Jij kiest wat weg mag, en alles gaat naar de prullenbak." }), el("p", { textContent: "Plekken van gamesaves: Ludusavi Manifest (MIT)." })),
};
for (const id of ["scan", "add", "open", "keep", "trash"]) $(`#${id}`).addEventListener("click", ACTIONS[id]);
$("#to-log").addEventListener("click", ACTIONS.log);
listen("menu", ({ payload }) => {
  if (!document.querySelector("dialog[open]")) ACTIONS[payload]?.();
});

$("tbody").addEventListener("mousedown", (event) => {
  const tr = event.target.closest("tr");
  if (!tr) return;
  selected = tab === "log" ? Number(tr.dataset.key) : tr.dataset.key;
  mark();
});
$("tbody").addEventListener("click", (event) => {
  // Een grijs vakje legt uit waarom het niet kan.
  if (event.target.getAttribute("aria-disabled") === "true" && current()) toggle(current(), true);
});
$("tbody").addEventListener("dblclick", (event) => {
  if (!event.target.closest(".box")) ACTIONS.open();
});
$("#list").addEventListener("keydown", (event) => {
  if (!event.target.closest("tbody")) return;
  const rows = [...$("tbody").children];
  const at = rows.indexOf(event.target.closest("tr"));
  const page = Math.max(1, Math.floor($("#list").clientHeight / 21) - 2);
  const to = { ArrowDown: at + 1, ArrowUp: at - 1, PageDown: at + page, PageUp: at - page, Home: 0, End: rows.length - 1 }[event.key];
  if (to !== undefined) {
    event.preventDefault();
    const id = rows[Math.min(Math.max(to, 0), rows.length - 1)].dataset.key;
    selected = tab === "log" ? Number(id) : id;
    mark(true);
  } else if (event.key === " " && isFolder() && current()) {
    event.preventDefault();
    toggle(current(), !chosen.has(current().path));
    rows[at].querySelector("input").checked = chosen.has(current().path);
  } else if (event.key === "Enter") {
    ACTIONS.open();
  }
});
$("#tabs").addEventListener("keydown", (event) => {
  const names = Object.keys(TABS);
  const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
  if (step) go(names[(names.indexOf(tab) + step + names.length) % names.length]);
});
document.addEventListener("keydown", (event) => {
  // F5 en Ctrl+R zouden de pagina opnieuw laden, en dan ben je de uitslag kwijt.
  if (event.key === "F5" || (event.ctrlKey && event.key.toLowerCase() === "r")) {
    event.preventDefault();
    if (event.key === "F5" && !document.querySelector("dialog[open]")) ACTIONS.scan();
  } else if (!document.querySelector("dialog[open]") && !working) {
    if (event.key === "Delete") ACTIONS.trash();
    if (event.key === "Escape") ACTIONS.clear();
  }
});
document.addEventListener("contextmenu", (event) => event.preventDefault());
$("#places").addEventListener("change", remember);
$("#places").addEventListener("submit", (event) => event.preventDefault());

listen("progress", ({ payload: [done, all] }) => {
  // Meldingen kunnen door elkaar binnenkomen; de balk gaat niet terug.
  if (!working || done < ($("#bar").hasAttribute("value") ? $("#bar").value : 0)) return;
  $("#bar").max = all;
  $("#bar").value = done;
  say(`Mappen bekijken: ${done} van ${all}`);
});
listen("wait", () => say("Nog even: CleanUp verplaatst nu iets. Daarna kun je het venster sluiten."));
listen("trashing", ({ payload: [done, all] }) => {
  $("#bar").max = all;
  $("#bar").value = done;
  say(`Controleren en naar de prullenbak: ${done + 1} van ${all}`);
});

let off = [];
try {
  off = JSON.parse(localStorage.getItem("off") ?? "[]");
} catch {
  // Dan staat gewoon alles aan.
}
for (const input of ticks()) input.checked = !off.includes(input.value);
say("Klaar om te scannen");
show();
invoke("get_folders").then((list) => {
  own = list;
  showOwn(off);
}, fail);
initUpdates(explain, say);
