import { AREAS, SOURCES, TABS, TEMP, days, explain, folders, items, number, size } from "./text.js";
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
  started: "Interrupted, check if the folder is still there",
  restored: "Restored",
  failed: "Failed, the folder stayed in place",
};

let report = null;
let fresh = false; // false: de uitslag van de vorige keer, alleen om te bekijken
let seen = null; // wanneer die vorige uitslag gemaakt is
let log = [];
let own = [];
let drives = [];
let viewing = false; // Overview staat open in plaats van de tabel
let tab = "all";
let selected = null; // pad van een map, of nummer in het logboek
let working = false;
const sorting = {}; // per tabblad: [kolom, aflopend]
const chosen = new Set();
let search = "";
let grouped = false; // bij elkaar per programma
const closed = new Set(); // dichtgeklapte groepen

/* ---------- Meldingen ---------- */

const say = (text) => ($("#status").textContent = text);

function message(title, ...content) {
  $("#message-title").textContent = title;
  $("#message-text").replaceChildren(...content);
  if (!$("#message").open) $("#message").showModal();
}

const fail = (error) => message(explain(error));
// Wat nergens anders opgevangen wordt, laten we zien in plaats van stil te blijven hangen.
window.addEventListener("error", (event) => fail(event.error ?? event.message));
window.addEventListener("unhandledrejection", (event) => fail(event.reason));

/** Eén ding tegelijk, met een balk onderin. Met `browse` kun je intussen rondkijken. */
async function busy(text, job, browse = false) {
  if (working) return;
  working = true;
  say(text);
  $("#bar").removeAttribute("value");
  $("#bar").hidden = false;
  $("#body").inert = !browse;
  buttons();
  try {
    await job();
  } catch (error) {
    say("Failed");
    fail(error);
  } finally {
    working = false;
    $("#bar").hidden = true;
    $("#body").inert = false;
    buttons();
    showFill();
  }
}

/* ---------- De tabel ---------- */

const back = (entry) => entry.parts.filter((e) => e.can_restore);
const state = (entry) => (entry.parts?.length > 1 && (entry.can_restore || new Set(entry.parts.map((e) => e.state)).size > 1) ? `${back(entry).length} of ${items(entry.parts.length)} in the Recycle Bin` : one(entry));
const one = (entry) => STATES[entry.state] ?? (entry.can_restore ? "In the Recycle Bin" : "No longer found in the Recycle Bin");
const moment = (at) => new Date(at * 1000).toLocaleString("en-GB", { dateStyle: "medium", timeStyle: "short" });
const where = (f) => (f.area === "custom" ? f.root : (AREAS[f.area] ?? ""));
const loose = (f) => f.area === "temp" || f.area === "cache";
// Van alle gebruikers samen: Windows vraagt zelf om toestemming. Hetzelfde als `shared` in remove.rs.
const shared = (f) => ["programData", "programFiles", "programFilesX86", "commonFiles", "sharedShortcut"].includes(f.area);
const group = (f) => (f.kept ? "kept" : loose(f) ? "temp" : f.label);
const shortcut = (f) => f.area === "shortcut" || f.area === "sharedShortcut";
const things = (rows) => (rows.some((f) => loose(f) || shortcut(f)) ? items : folders)(rows.length);
const judged = (f) => (f.area === "cache" ? "Cache" : TEMP[f.label]);
const ORDER = Object.keys(TABS);

// Titel, breedte, wat er staat, waarop je sorteert, en of het een getal is.
const FOLDER = [
  ["Name", "24%", (f) => f.name, (f) => f.name.toLowerCase()],
  ["Location", "18%", where, (f) => where(f).toLowerCase()],
  ["Size", "74px", (f) => (f.bytes === null ? "" : size(f.bytes)), (f) => f.bytes ?? -1, true],
  ["Files", "66px", (f) => (f.files === null ? "" : number(f.files)), (f) => f.files ?? -1, true],
  ["Changed", "108px", (f) => (f.age === null ? "" : days(f.age)), (f) => f.age ?? -1],
  ["Reason", "", (f) => (f.reasons[0] ? explain(f.reasons[0]) : ""), (f) => (f.reasons[0] ? explain(f.reasons[0]) : "")],
];
// In All staan alle soorten door elkaar, dus daar hoort een kolom bij die zegt wat het is.
const ALL = [FOLDER[0], ["Status", "92px", (f) => TABS[group(f)][0], (f) => ORDER.indexOf(group(f))], ...FOLDER.slice(1)];
const TEMPORARY = [FOLDER[0], ["Status", "92px", judged, judged], ...FOLDER.slice(2)];
const GHOST = [
  ["Name", "35%", (g) => g.name, (g) => g.name.toLowerCase()],
  ["Publisher", "25%", (g) => g.publisher || "Unknown", (g) => g.publisher.toLowerCase()],
  ["Reason", "", (g) => explain({ kind: "ghost", detail: g.missing }), (g) => g.missing ?? ""],
];
const LOG = [
  ["When", "138px", (e) => moment(e.at), (e) => e.at],
  ["Name", "22%", (e) => e.name, (e) => e.name.toLowerCase()],
  ["Size", "74px", (e) => size(e.bytes), (e) => e.bytes, true],
  ["Status", "210px", state, state],
  ["Was in", "", (e) => e.path, (e) => e.path.toLowerCase()],
];
const columns = () => (tab === "all" ? ALL : tab === "log" ? LOG : tab === "ghosts" ? GHOST : tab === "temp" ? TEMPORARY : FOLDER);
const key = (row) => row.path && row.id === undefined ? row.path : (row.id ?? row.name);

/** Een spookvermelding als regel in All. Er hoort geen map bij. */
const asRow = (g) => ({ name: g.name, path: `entry:${g.name}`, area: null, label: "ghosts", reasons: [{ kind: "ghost", detail: g.missing }], bytes: null, files: null, age: null, kept: false });

function rowsOf(name) {
  if (name === "log") return log;
  if (!report) return [];
  if (name === "ghosts") return report.ghosts;
  if (name === "all") return [...report.found, ...report.ghosts.map(asRow)].sort((a, b) => ORDER.indexOf(group(a)) - ORDER.indexOf(group(b)));
  return report.found.filter((f) => group(f) === name);
}

/** Waarin je zoekt: alles wat je van een regel te zien krijgt. */
const haystacks = new WeakMap();
function haystack(f) {
  if (!haystacks.has(f)) haystacks.set(f, [f.name, f.path, f.program ?? "", TABS[group(f)]?.[0] ?? "", where(f), ...f.reasons.map(explain)].join("\n").toLowerCase());
  return haystacks.get(f);
}

/** Wat er in een tabblad overblijft bij de zoekopdracht. In Log en Broken entries zoek je niet. */
function shown(name) {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const rows = rowsOf(name);
  return words.length && name !== "log" && name !== "ghosts" ? rows.filter((f) => words.every((w) => haystack(f).includes(w))) : rows;
}

const GROUP = "group:";
const family = (f) => (f.area === "temp" ? "Temporary files" : f.program || "");

/** De regels per programma. Een programma met maar één regel krijgt geen kop. */
function families(rows) {
  const all = new Map();
  for (const f of rows) {
    const name = family(f) || key(f);
    all.set(name, [...(all.get(name) ?? []), f]);
  }
  const list = [...all].map(([name, members]) => ({ name, members, bytes: total(members) }));
  const [column, down] = sorting[tab] ?? [];
  // Op grootte telt de hele groep; anders staat een groep waar zijn eerste regel hoort.
  if (column === undefined || columns()[column][0] === "Size") list.sort((a, b) => (b.bytes - a.bytes) * (down === false ? -1 : 1));
  return list;
}

function sorted() {
  const rows = [...shown(tab)];
  if (!sorting[tab]) return rows;
  const [column, down] = sorting[tab];
  const value = columns()[column][3];
  const order = (a, b) => (typeof a === "string" ? a.localeCompare(b, "en", { numeric: true }) : a - b);
  return rows.sort((a, b) => order(value(a), value(b)) * (down ? -1 : 1));
}

/** Waarom een map niet aangevinkt kan worden, of null als het mag. */
function blocked(f) {
  if (f.kept) return { kind: "kept" };
  if (["inUse", "protected", "ghosts"].includes(f.label)) return { kind: "notAllowed" };
  if (!fresh) return { kind: "oldResults" };
  return null;
}

const isFolder = () => !viewing && tab !== "log" && tab !== "ghosts";
const current = () => shown(tab).find((row) => key(row) === selected);

function box(f) {
  const why = blocked(f);
  const input = el("input", { type: "checkbox", checked: chosen.has(f.path), tabIndex: -1, title: why ? explain(why) : "" });
  input.setAttribute("aria-label", `Select ${f.name}`);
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
  // Ook het vakje van de groep klopt weer.
  tickBoxes();
}

/** Wat er van een groep te kiezen valt, en hoeveel daarvan gekozen is. */
function groupState(members) {
  const free = members.filter((f) => !blocked(f));
  const on = free.filter((f) => chosen.has(f.path)).length;
  return { free, checked: on > 0 && on === free.length, indeterminate: on > 0 && on < free.length };
}

function toggleGroup(members, on) {
  const { free } = groupState(members);
  if (working) return;
  if (!free.length) return say("Nothing in this group can be removed.");
  for (const f of free) on ? chosen.add(f.path) : chosen.delete(f.path);
  tickBoxes();
}

function fold(name) {
  if (!closed.delete(name)) closed.add(name);
  selected = GROUP + name;
  show();
  mark(true);
}

const headRows = new Map(); // de groepen die nu in beeld zijn: naam -> regels

function groupRow({ name, members, bytes }) {
  const tr = el("tr", { tabIndex: -1, className: "group" });
  tr.dataset.key = GROUP + name;
  tr.setAttribute("aria-expanded", !closed.has(name));
  const { free, checked, indeterminate } = groupState(members);
  const input = el("input", { type: "checkbox", checked, indeterminate, tabIndex: -1, title: free.length ? "Select the whole group" : "Nothing in this group can be removed" });
  input.setAttribute("aria-label", `Select everything of ${name}`);
  if (!free.length) input.setAttribute("aria-disabled", "true");
  input.addEventListener("click", (event) => {
    if (!free.length || working) event.preventDefault();
  });
  input.addEventListener("change", () => toggleGroup(members, input.checked));
  tr.append(el("td", { className: "box" }, input));
  const count = (label) => members.filter((f) => f.label === label && !f.kept).length;
  const about = [["doubt", "not sure"], ["inUse", "in use"], ["protected", "protected"]].filter(([label]) => count(label)).map(([label, text]) => `${number(count(label))} ${text}`).join(", ");
  const cells = { Name: name, Size: bytes ? size(bytes) : "", Files: members.some((f) => f.files !== null) ? number(members.reduce((sum, f) => sum + (f.files ?? 0), 0)) : "", Reason: about };
  for (const [title, , , , numeric] of columns()) {
    const td = el("td", { textContent: cells[title] ?? "", title: cells[title] ?? "", className: numeric ? "number" : "" });
    if (title === "Name") {
      td.prepend(el("i", { textContent: closed.has(name) ? "▶" : "▼" }));
      td.append(` (${number(members.length)})`);
      td.addEventListener("click", () => fold(name));
    }
    tr.append(td);
  }
  return tr;
}

/** Alle regels van de tabel, met koppen als je groepeert. */
function tableRows(rows) {
  headRows.clear();
  if (!grouped || !isFolder()) return rows.map(tableRow);
  return families(rows).flatMap(({ name, members, bytes }) => {
    if (members.length === 1) return [tableRow(members[0])];
    headRows.set(GROUP + name, members);
    const inside = closed.has(name) ? [] : members.map((f) => Object.assign(tableRow(f), { className: "member" }));
    return [groupRow({ name, members, bytes }), ...inside];
  });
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

/** Alles wat je nu ziet en wat weg mag, dus zonder wat de zoekopdracht verbergt. Twijfel hoort daarbij: vooraf zie je die apart, met de reden. */
const pickable = () => (isFolder() ? shown(tab).filter((f) => !blocked(f)) : []);

function selectAll() {
  if (working) return;
  for (const f of pickable()) chosen.add(f.path);
  tickBoxes();
}

/** Wist de hele keuze, ook die in andere tabbladen. */
function selectNone() {
  if (working) return;
  chosen.clear();
  tickBoxes();
}

function tickBoxes() {
  if (isFolder()) {
    for (const tr of $("tbody").children) {
      const members = headRows.get(tr.dataset.key);
      const input = tr.querySelector("input");
      if (members) {
        const { checked, indeterminate } = groupState(members);
        Object.assign(input, { checked, indeterminate });
      } else input.checked = chosen.has(tr.dataset.key);
    }
  }
  totals();
}

function show() {
  $("#tabs").replaceChildren(
    ...Object.entries(TABS).map(([name, [title]]) => {
      const button = el("button", { type: "button", tabIndex: name === tab ? 0 : -1 }, title, el("span", { textContent: report || name === "log" ? shown(name).length : "" }));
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
    const head = el("th", { title: "Select" });
    head.style.width = "26px";
    heads.unshift(head);
  }
  $("thead tr").replaceChildren(...heads);
  const rows = sorted();
  $("tbody").replaceChildren(...tableRows(rows));
  $("#nothing").textContent = rows.length ? "" : tab === "log" ? "You haven't removed anything yet." : working && !report ? "Looking…" : report && search.trim() && isFolder() ? `Nothing found for "${search.trim()}" in this tab.` : working ? "Looking…" : report ? "Nothing here." : "Choose on the left where CleanUp should look, then click Scan.";
  if (!current() && !headRows.has(selected)) selected = null;
  mark();
  totals();
  pie();
}

/** Tijdelijke bestanden die samen weggingen, worden één regel. */
const getLog = async () => collect(await invoke("get_log"), (e) => e.batch);

/** Zet regels met hetzelfde nummer bij elkaar. Zonder nummer blijft een regel los. */
function collect(entries, by) {
  const rows = [];
  const batches = new Map();
  for (const e of entries) {
    const id = by(e);
    let row = id && batches.get(id);
    if (!row) {
      row = id ? { ...e, bytes: 0, parts: [], why: [] } : { ...e, parts: [] };
      if (id) batches.set(id, row);
      rows.push(row);
    }
    row.parts.push(e);
    if (id) {
      row.bytes += e.bytes;
      row.can_restore ||= e.can_restore;
    }
  }
  for (const row of batches.values()) {
    const areas = new Set(row.parts.map((e) => e.area));
    const folder = row.parts.find((e) => !loose(e));
    row.name = folder ? (folder.batch ? "Quick clean" : row.parts.length === 1 ? folder.name : things(row.parts)) : areas.size > 1 ? "Temporary files and caches" : areas.has("cache") ? "Caches" : "Temporary files";
    const places = new Set(row.parts.map((e) => e.path.slice(0, e.path.lastIndexOf("\\"))));
    row.path = places.size === 1 ? [...places][0] : `${places.size} places`;
  }
  return rows;
}

/* ---------- Overview ---------- */

const SHOWN = 6;

/** Wat er in één klik wegging, grootste eerst. Losse bestanden tellen we op per map. */
function lines(group) {
  const sums = new Map();
  for (const e of group.parts) {
    const path = loose(e) ? e.path.slice(0, e.path.lastIndexOf("\\")) : e.path;
    const line = sums.get(path) ?? { path, bytes: 0, count: 0, loose: loose(e) };
    line.bytes += e.bytes;
    line.count += 1;
    sums.set(path, line);
  }
  return [...sums.values()].sort((a, b) => b.bytes - a.bytes).map((l) => el("li", {}, el("span", { textContent: l.path, title: l.path }), l.loose ? items(number(l.count)) : "", el("b", { textContent: size(l.bytes) })));
}

function card(group) {
  const rows = lines(group);
  const button = el("button", { type: "button", className: "restore", textContent: group.parts.length > 1 ? "Restore all" : "Restore", disabled: working });
  button.setAttribute("aria-label", `${button.textContent}: ${group.name}, ${moment(group.at)}`);
  button.addEventListener("click", () => restore(group));
  return el(
    "article",
    {},
    el("div", {}, el("h3", { textContent: `${group.name}, ${size(group.bytes)}` }), el("p", { textContent: `${moment(group.at)}. ${state(group)}.` })),
    group.can_restore ? button : "",
    el("ul", {}, ...rows.slice(0, SHOWN)),
    rows.length > SHOWN ? el("details", {}, el("summary", { textContent: `${rows.length - SHOWN} more` }), el("ul", {}, ...rows.slice(SHOWN))) : "",
  );
}

async function fillOverview() {
  // Wat bleef staan, is niet weggegooid en hoort hier niet.
  const entries = (await invoke("get_log")).filter((e) => e.state !== "failed");
  const waiting = total(entries.filter((e) => e.can_restore));
  $("#overview-text").textContent = !entries.length ? "You haven't removed anything yet." : waiting ? `Everything goes to the Windows Recycle Bin. ${size(waiting)} is still in there. That space is free once you empty it, and then you can't restore it anymore.` : "Nothing you removed is in the Recycle Bin anymore, so there is nothing to restore.";
  $("#groups").replaceChildren(...collect(entries, (e) => e.group ?? e.batch).map(card));
}

async function overview() {
  if ($("#to-overview").disabled) return;
  await fillOverview();
  setView(true);
  $("#groups").scrollTo(0, 0);
}

/** Het prullenbak-icoon van Windows zelf: eerst leeg, dan vol. Lukt dat niet, dan blijft onze eigen tekening staan. */
async function loadBinIcons() {
  const icons = await invoke("bin_icons").catch(() => null);
  if (!icons) return;
  const canvases = document.querySelectorAll("#empty-bin canvas");
  icons.forEach(({ width, height, pixels }, i) => {
    Object.assign(canvases[i], { width, height });
    canvases[i].getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(pixels), width, height), 0, 0);
  });
  $("#empty-bin svg").remove();
  binIcon(false);
}

function binIcon(full) {
  if ($("#empty-bin svg")) return;
  document.querySelectorAll("#empty-bin canvas").forEach((canvas, i) => (canvas.hidden = i !== Number(full)));
}

/** Het balkje onder de knop: hoe vol de prullenbak is van de schijf waar je bestanden vandaan komen. */
async function showFill() {
  const fill = await invoke("bin_fill").catch(() => null);
  binIcon(Boolean(fill?.[0]));
  $("#fill").classList.toggle("known", Boolean(fill?.[1]));
  if (!fill?.[1]) return ($("#empty-bin").title = "");
  const [used, room] = fill;
  const share = Math.min(100, (used / room) * 100);
  // 100% alleen als hij echt vol is, en 0% alleen als hij echt leeg is.
  const percent = used && share < 1 ? 1 : share < 100 ? Math.floor(share) : 100;
  $("#fill b").style.width = `${percent}%`;
  $("#fill small").textContent = `${percent}%`;
  $("#fill").classList.toggle("full", percent >= 90);
  $("#empty-bin").title = `The Recycle Bin is ${percent}% full: ${size(used)} of ${size(room)}`;
}

/** Leegt de hele prullenbak van Windows. Dit is definitief, dus je ziet eerst wat er in ligt dat niet van CleanUp komt. */
async function emptyBin() {
  if ($("#empty-bin").disabled) return;
  let bin = null;
  await busy("Looking in the Recycle Bin…", async () => {
    bin = await invoke("bin_contents");
    say("Ready");
  });
  if (!bin) return;
  if (!bin.length) return message("The Recycle Bin is already empty.");
  const own = bin.filter((f) => f.own);
  const others = bin.filter((f) => !f.own);
  const places = new Map();
  for (const f of others) {
    const at = f.path.lastIndexOf("\\");
    const [folder, name] = [f.path.slice(0, at), f.path.slice(at + 1)];
    if (!places.has(folder)) places.set(folder, []);
    places.get(folder).push({ ...f, name });
  }
  const names = (list) => `${list.slice(0, 5).map((f) => f.name).join(", ")}${list.length > 5 ? ` and ${number(list.length - 5)} more` : ""}`;
  const keepOthers = `Keep the ${items(number(others.length))} that CleanUp didn't put there`;
  const yes = await ask({
    title: `Empty the Recycle Bin? ${items(number(bin.length))}, ${size(total(bin))}`,
    text: "This deletes files permanently. You can't restore them after this, not even from Overview.",
    rows: [
      ...(own.length ? [el("li", {}, el("b", { textContent: "Removed with CleanUp" }), ` ${items(number(own.length))}, ${size(total(own))}`)] : []),
      ...(others.length ? [el("li", {}, el("b", { textContent: "Not from CleanUp" }), ` ${items(number(others.length))}, ${size(total(others))}`, el("em", { textContent: "Check these" }), el("small", { textContent: own.length ? "These are deleted too, unless you tick the box below." : "You or another program put these there." }))] : []),
      ...[...places].sort((a, b) => total(b[1]) - total(a[1])).map(([folder, list]) => el("li", {}, `${folder}, ${size(total(list))}`, el("small", { textContent: names(list) }))),
    ],
    yes: "Delete permanently",
    option: own.length && others.length ? keepOthers : null,
  });
  if (!yes) return;
  const everything = !$("#confirm-check input").checked;
  await busy("Emptying the Recycle Bin…", async () => {
    try {
      const done = await invoke("empty_bin", { others: everything });
      say(`${items(number(done.count))} deleted permanently, ${size(done.bytes)} free again.`);
      if (done.left) message(`${items(number(done.left))} couldn't be deleted`, el("p", { textContent: "A program may still be using them. Try again later, or empty the Recycle Bin in Windows." }));
    } finally {
      if (viewing) await fillOverview();
    }
  });
}

function setView(on) {
  viewing = on;
  $("#overview").hidden = !on;
  $("main").hidden = on;
  $("#to-overview").setAttribute("aria-pressed", on);
  show();
}

/* ---------- De cirkel ---------- */

// Soort, naam, tabblad. Een soort houdt altijd zijn eigen kleur.
const PARTS = [
  ["cache", "Caches", "temp"],
  ["temp", "Temporary files", "temp"],
  ["leftover", "Leftovers", "leftover"],
  ["doubt", "Not sure", "doubt"],
  ["kept", "Always keep", "kept"],
];

/** Hoeveel ruimte elke soort inneemt. Een map in een andere gevonden map telt maar één keer mee. */
function shares() {
  const rows = report.found.filter((f) => f.bytes).map((f) => ({ kind: f.kept ? "kept" : loose(f) ? f.area : f.label, bytes: f.bytes, path: `${f.path.toLowerCase()}\\` }));
  rows.sort((a, b) => (a.path < b.path ? -1 : 1));
  const above = [];
  for (const row of rows) {
    while (above.length && !row.path.startsWith(above.at(-1).path)) above.pop();
    if (above.length) above.at(-1).bytes -= row.bytes;
    above.push(row);
  }
  const sums = {};
  for (const row of rows) sums[row.kind] = (sums[row.kind] ?? 0) + Math.max(0, row.bytes);
  return sums;
}

function pie() {
  const sums = report ? shares() : {};
  const parts = PARTS.filter(([kind]) => sums[kind] > 0);
  const all = parts.reduce((sum, [kind]) => sum + sums[kind], 0);
  $("#pie").hidden = !all;
  if (!all) return;
  const svg = (tag, attributes, ...children) => {
    const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
    for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
    node.append(...children);
    return node;
  };
  const RADIUS = 50;
  const round = 2 * Math.PI * RADIUS;
  const gap = parts.length > 1 ? 2 : 0;
  const share = (kind) => `${(sums[kind] / all) * 100 < 1 ? "less than 1" : Math.round((sums[kind] / all) * 100)}%`;
  let from = 0;
  const slices = parts.map(([kind, name, to]) => {
    const long = (sums[kind] / all) * round;
    // Ook een heel klein deel blijft zichtbaar.
    const slice = svg("circle", { cx: 66, cy: 66, r: RADIUS, "stroke-dasharray": `${Math.max(long - gap, 1)} ${round}`, "stroke-dashoffset": -from, transform: "rotate(-90 66 66)" }, svg("title", {}, `${name}: ${size(sums[kind])}, ${share(kind)}`));
    slice.style.stroke = `var(--${kind})`;
    slice.addEventListener("click", () => go(to));
    from += long;
    return slice;
  });
  const legend = parts.map(([kind, name, to]) => {
    const swatch = el("i");
    swatch.style.background = `var(--${kind})`;
    const button = el("button", { type: "button", title: `${share(kind)} of what was found. Click to see it.` }, swatch, el("span", { textContent: name }), el("b", { textContent: size(sums[kind]) }));
    button.addEventListener("click", () => go(to));
    return button;
  });
  const picture = svg("svg", { viewBox: "0 0 132 132", role: "img", "aria-label": `${size(all)} found in total` }, ...slices, svg("text", { x: 66, y: 67 }, size(all)), svg("text", { x: 66, y: 82 }, "in total"));
  $("#pie div").replaceChildren(picture, ...legend);
}

async function go(name) {
  if (viewing) setView(false);
  tab = name;
  selected = null;
  if (name === "log") log = await getLog().catch((error) => (fail(error), []));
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

/** Wat er in één keer is weggegaan: de mappen bij naam, de rest opgeteld. */
function contents(row) {
  if (!row.batch) return [];
  const sum = (area, name) => {
    const parts = row.parts.filter((e) => e.area === area);
    return parts.length ? [`${name}: ${items(parts.length)}, ${size(total(parts))}`] : [];
  };
  const named = row.parts.filter((e) => !loose(e)).map((e) => `${e.name}, ${size(e.bytes)}: ${e.path}`);
  return [el("ul", {}, ...[...sum("temp", "Temporary files"), ...sum("cache", "Caches"), ...named].map((text) => el("li", { textContent: text })))];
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
    const parts = [el("h2", { textContent: row.name }), el("p", { textContent: `${state(row)}. Removed on ${moment(row.at)}.` }), muted(row.path), list(row.why), ...contents(row)];
    if (row.can_restore) {
      const button = el("button", { type: "button", id: "restore", textContent: "Restore", disabled: working });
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
  $("#open").disabled = working || !fresh || !row || row.label === "ghosts";
  $("#quick").disabled = working || !fresh || !sure().length;
  $("#to-overview").disabled = $("#body").inert;
  for (const button of document.querySelectorAll("#groups .restore, #empty-bin")) button.disabled = working;
  $("#keep").disabled = working || !fresh || !row || !["leftover", "doubt"].includes(row.label);
  $("#keep span").textContent = row?.kept ? "Stop keeping" : "Always keep";
  // In Log en Broken entries zie je niet wat er gekozen is.
  $("#trash").disabled = working || !chosen.size || !isFolder();
  const all = pickable();
  $("#picks").hidden = !isFolder() || !report;
  $("#all").disabled = working || all.every((f) => chosen.has(f.path));
  $("#all").title = all.length ? "" : "Nothing in this tab can be removed";
  $("#none").disabled = working || !chosen.size;
  if ($("#restore")) $("#restore").disabled = working;
}

const total = (rows) => rows.reduce((sum, row) => sum + (row.bytes ?? 0), 0);
/** Wat Rust zeker genoeg vindt om met één klik mee te nemen. */
const sure = () => report?.found.filter((f) => f.sure && !f.kept) ?? [];
const picked = () => report?.found.filter((f) => chosen.has(f.path)) ?? [];

function totals() {
  const rows = picked();
  $("#chosen").textContent = rows.length ? `${things(rows)} selected, ${size(total(rows))}` : "Nothing selected";
  if (isFolder() && report) {
    // Wat je in een ander tabblad koos, gaat ook mee; dat moet je kunnen zien.
    const here = shown(tab).filter((f) => chosen.has(f.path));
    const other = rows.length - here.length;
    const fixed = shown(tab).filter(blocked).length;
    $("#picks b").textContent = `${number(here.length)} of ${number(shown(tab).length)} selected${here.length ? `, ${size(total(here))}` : ""}`;
    $("#picks span").textContent = [other && `${number(other)} more ${search.trim() ? "that you don't see now" : "in other tabs"}`, fresh && fixed > 0 && `${number(fixed)} can't be removed now`].filter(Boolean).join(" · ");
  }
  buttons();
}

/* ---------- Acties ---------- */

async function openFolder() {
  const row = isFolder() && current();
  if (!row || $("#open").disabled) return;
  await invoke("open_folder", { path: row.path });
}

async function keep() {
  const row = isFolder() && current();
  if (!row || $("#keep").disabled) return;
  await invoke("set_kept", { path: row.path, keep: !row.kept });
  row.kept = !row.kept;
  chosen.delete(row.path);
  say(row.kept ? `${row.name} will always be kept.` : `${row.name} is no longer on the Always keep list.`);
  show();
  if (document.activeElement === document.body) $('tbody tr[tabindex="0"]')?.focus();
}

/** Een vraag met een lijst. Met `check` moet je eerst een vakje aanvinken; bij `option` mag dat, en lees je het daarna zelf uit. */
function ask({ title, text, rows, yes, check, option }) {
  const dialog = $("#confirm");
  // Eén vraag tegelijk: anders verandert de vraag onder je muis, en geldt je antwoord voor iets anders.
  if (dialog.open || working) return Promise.resolve(false);
  $("#confirm-title").textContent = title;
  $("#confirm-text").textContent = text;
  $("#confirm-list").replaceChildren(...rows);
  $("#confirm-yes").textContent = yes;
  const input = $("#confirm-check input");
  $("#confirm-check").hidden = !check && !option;
  $("#confirm-check span").textContent = check ?? option ?? "";
  input.checked = false;
  $("#confirm-yes").disabled = Boolean(check);
  input.onchange = () => ($("#confirm-yes").disabled = Boolean(check) && !input.checked);
  dialog.returnValue = "no";
  dialog.showModal();
  $("#confirm-list").scrollTop = 0;
  $("#confirm-no").focus();
  return new Promise((resolve) => dialog.addEventListener("close", () => resolve(dialog.returnValue === "yes"), { once: true }));
}

// Alleen een klik op de knop zelf telt. Met Enter in het vakje zou de browser anders zelf op de eerste knop drukken.
$("#confirm form").addEventListener("submit", (event) => event.preventDefault());
$("#confirm-yes").addEventListener("click", () => $("#confirm").close("yes"));
$("#confirm-no").addEventListener("click", () => $("#confirm").close("no"));

/** Vraagt of je het zeker weet, met de redenen erbij. Twijfelgevallen staan bovenaan. */
async function trash() {
  const rows = picked();
  if ($("#trash").disabled || !rows.length) return;
  const doubts = rows.filter((f) => f.label === "doubt");
  const many = rows.length > MANY_FOLDERS || total(rows) > MANY_BYTES;
  const one = rows.length === 1;
  const unsure = !doubts.length ? "" : one ? `CleanUp isn't sure that ${rows[0].name} can go. See why below. ` : `CleanUp isn't sure about ${doubts.length} of these ${things(rows)}. See why below. `;
  const asks = rows.filter(shared).length;
  const permission = asks ? ` Windows may ask for permission for ${asks === rows.length ? (one ? "this" : "these") : `${asks} of them`}.` : "";
  const yes = await ask({
    title: doubts.length ? "Are you sure?" : one ? `Move ${rows[0].name} to the Recycle Bin?` : `Move ${things(rows)} to the Recycle Bin?`,
    text: `${unsure}${size(total(rows))}${one ? "" : " in total"}. You can restore ${one ? "it" : "them"} as long as ${one ? "it is" : "they are"} in the Recycle Bin.${permission}`,
    rows: [...doubts, ...rows.filter((f) => f.label !== "doubt")].map((f) => {
      const reasons = f.reasons.filter((r) => f.label === "doubt" || r.kind === "executables").map(explain);
      return el("li", {}, el("b", { textContent: f.name }), ` ${where(f)}, ${size(f.bytes)}`, ...(f.label === "doubt" ? [el("em", { textContent: "Not sure" })] : []), ...reasons.map((r) => el("small", { textContent: r })));
    }),
    yes: "Move to Recycle Bin",
    check: many ? "I have checked the whole list" : null,
  });
  // Rust weigert twijfel en grote aantallen zonder deze bevestiging.
  if (yes) await remove(rows, { reviewed: doubts.length > 0 || many, quick: false });
}

/** Eén klik: alleen wat zeker genoeg is, opgeteld per soort. */
async function quick() {
  if ($("#quick").disabled) return;
  // Grote caches als laatste: past niet alles in de prullenbak, dan is de rest al weg.
  const last = (f) => (f.area === "cache" ? 1 + (f.bytes ?? 0) : 0);
  const rows = sure().sort((a, b) => last(a) - last(b));
  const room = await invoke("bin_room");
  const tight = total(rows) > room ? ` Your Recycle Bin only has room for ${size(room)} now, so not everything fits. What doesn't fit stays in place. Use Empty Recycle Bin first to clean it all.` : "";
  const line = (name, about, list) => (list.length ? [el("li", {}, el("b", { textContent: name }), ` ${things(list)}, ${size(total(list))}`, el("small", { textContent: about }))] : []);
  const left = rows.filter((f) => !loose(f));
  const yes = await ask({
    title: `Quick clean: ${size(total(rows))}`,
    text: `Only things CleanUp is sure about. Anything in use stays. Everything goes to the Recycle Bin, and you can restore it all at once from Overview.${tight}`,
    rows: [
      ...line("Caches", "Your programs make these again. Some things may load slower the first time. Close your browsers and games first to clean more.", rows.filter((f) => f.area === "cache")),
      ...line("Old temporary files", "Not touched since your laptop last started.", rows.filter((f) => f.area === "temp")),
      ...line("Empty leftovers", `Folders without any files in them: ${left.map((f) => f.name).join(", ")}`, left),
    ],
    yes: "Clean",
  });
  if (yes) await remove(rows, { reviewed: true, quick: true });
}

const remove = (rows, options) =>
  busy("Checking everything once more…", async () => {
    const outcomes = await invoke("trash_folders", { paths: rows.map((f) => f.path), ...options });
    const row = new Map(rows.map((f) => [f.path, f]));
    const gone = outcomes.filter((o) => !o.refused);
    const stayed = outcomes.filter((o) => o.refused);
    const partly = gone.filter((o) => o.left);
    const away = new Set(gone.map((o) => o.path));
    const inside = gone.filter((o) => !loose(row.get(o.path)));
    report.found = report.found.filter((f) => !away.has(f.path) && !inside.some((o) => f.path.startsWith(`${o.path}\\`)));
    const kind = (list) => things(list.map((o) => row.get(o.path)));
    chosen.clear();
    show();
    const text = gone.length ? `${kind(gone)} moved to the Recycle Bin, ${size(total(gone))}.` : "Nothing was removed.";
    say(text);
    const parts = [];
    if (options.quick && gone.length) parts.push(el("p", { textContent: "The space is free once you click Empty Recycle Bin. Check first that everything still works. Until then you can restore it from Overview." }));
    const names = (list) => list.map((o) => `${o.name} (${items(o.left)})`).join(", ");
    const full = partly.filter((o) => o.full);
    const used = partly.filter((o) => !o.full);
    if (full.length) parts.push(el("p", { textContent: `The Recycle Bin is full, so this stayed: ${names(full)}. Empty it, scan and try again.` }));
    if (used.length) parts.push(el("p", { textContent: `Parts that are in use stayed: ${names(used)}.` }));
    if (stayed.length) parts.push(el("p", { textContent: `${kind(stayed)} stayed in place:` }), el("ul", {}, ...stayed.map((o) => el("li", { textContent: `${o.name}: ${explain(o.refused)}` }))));
    if (parts.length) message(text, ...parts);
  });

const restore = (entry) =>
  busy(entry.parts.some((e) => e.can_restore && shared(e)) ? "Restoring… Windows may ask for permission." : "Restoring…", async () => {
    try {
      const parts = back(entry);
      const failed = (await invoke("restore", { ids: parts.map((e) => e.id) })).filter((o) => o.refused);
      if (parts.length === 1 && failed.length) throw failed[0].refused;
      say(parts.length === 1 ? `${parts[0].name} is back in its old place. Scan again to see it in the list.` : `${items(parts.length - failed.length)} restored. Scan again to see them in the list.`);
      if (failed.length) message(`${items(failed.length)} couldn't be fully restored`, el("ul", {}, ...failed.map((o) => el("li", { textContent: `${o.name}: ${explain(o.refused)}` }))));
    } finally {
      log = await getLog();
      if (viewing) await fillOverview();
      show();
    }
  });

/* ---------- Waar zoeken ---------- */

const ticks = () => [...document.querySelectorAll("#places input")];
const windows = () => drives.find((d) => d.windows)?.path;
const others = () => drives.filter((d) => !d.windows).map((d) => d.path);
const remember = () => {
  // Andere schijven staan uit tot je ze kiest, dus daarvan onthouden we wat aan staat. Al het andere staat aan tot je het uitzet.
  const [off, on] = [ticks().filter((b) => !b.checked && !others().includes(b.value)), ticks().filter((b) => b.checked && others().includes(b.value))];
  localStorage.setItem("off", JSON.stringify(off.map((b) => b.value)));
  localStorage.setItem("drives", JSON.stringify(on.map((b) => b.value)));
};

/** De vaste plekken staan allemaal op de schijf van Windows. */
function standard() {
  const input = ticks().find((b) => b.value === windows());
  $("#standard").disabled = Boolean(input) && !input.checked;
}

function showDrives(on) {
  // Heb je de hele schijf al zelf toegevoegd, dan hoeft hij hier niet nog eens.
  const rest = drives.filter((d) => !own.includes(d.path));
  const about = (d) => (d.windows ? "Turn this off to skip every place below" : "CleanUp looks at the folders on this drive");
  $("#drives div").replaceChildren(
    ...rest.map((d) => el("label", { title: about(d) }, el("input", { type: "checkbox", value: d.path, checked: on.includes(d.path) }), `Drive ${d.path}${d.windows ? " (Windows)" : ""}`)),
  );
  $("#drives").hidden = !rest.length;
  standard();
}

function showOwn(off = ticks().filter((b) => !b.checked).map((b) => b.value)) {
  $("#own").replaceChildren(
    ...own.map((path) => {
      const input = el("input", { type: "checkbox", value: path, checked: !off.includes(path) });
      const remove = el("button", { type: "button", textContent: "×", title: "Remove from this list. The folder itself stays." });
      remove.setAttribute("aria-label", `Remove ${path} from the list`);
      remove.addEventListener("click", async () => {
        try {
          await invoke("forget_folder", { path });
          own = own.filter((p) => p !== path);
          showOwn();
          showDrives(ticks().filter((b) => b.checked).map((b) => b.value));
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
  showDrives(ticks().filter((b) => b.checked).map((b) => b.value));
  say(`${path} was added. Click Scan.`);
}

/** Met `auto` (bij het openen) verspringt er niets en komen er geen vragen of meldingen in beeld. */
function scan(auto = false) {
  if (working) return;
  const on = ticks().filter((b) => b.checked).map((b) => b.value);
  const areas = $("#standard").disabled ? [] : on.filter((value) => value in AREAS);
  const mine = on.filter((value) => own.includes(value) || others().includes(value));
  if (!areas.length && !mine.length) return auto ? undefined : message("Choose at least one place to look on the left.");
  const job = async () => {
    if (!auto && viewing) setView(false);
    fresh = false;
    chosen.clear();
    if (!auto) [tab, selected] = ["all", null];
    show();
    const result = await invoke("start_scan", { areas, folders: mine });
    // De tabel wordt opnieuw gemaakt; wie er met het toetsenbord in zit, blijft op zijn plek.
    const inside = $("tbody").contains(document.activeElement);
    [report, fresh, seen] = [result, true, Date.now() / 1000];
    show();
    if (inside) mark(true);
    const failed = report.failed.map((f) => SOURCES[f] ?? f).join(", ");
    say(`Done. Looked at ${things(report.found)}.${failed ? ` This couldn't be checked: ${failed}.` : ""}`);
    if (failed && !auto) message("Not everything could be checked", el("p", { textContent: `This failed: ${failed}. The list may be incomplete.` }));
  };
  return busy("Looking at which programs there are…", job, true);
}

/* ---------- Bediening ---------- */

const run = (job) => () => Promise.resolve(job()).catch(fail);
const ACTIONS = {
  scan: run(() => scan()),
  add: run(addFolder),
  open: run(openFolder),
  keep: run(keep),
  trash: run(trash),
  quick: run(quick),
  empty: run(emptyBin),
  all: selectAll,
  overview: run(() => (viewing ? setView(false) : overview())),
  log: run(() => !working && go("log")),
  clear: selectNone,
  none: selectNone,
  update: () => $("#find-update").click(),
  about: () => message($("#version").textContent, el("p", { textContent: "Finds leftovers of uninstalled programs. You choose what goes, and everything goes to the Recycle Bin." }), el("p", { textContent: "Locations of saved games: Ludusavi Manifest (MIT)." })),
};
for (const id of ["scan", "add", "open", "keep", "trash", "all", "none", "quick"]) $(`#${id}`).addEventListener("click", ACTIONS[id]);
$("#to-log").addEventListener("click", ACTIONS.log);
$("#to-overview").addEventListener("click", ACTIONS.overview);
$("#overview-close").addEventListener("click", () => setView(false));
$("#empty-bin").addEventListener("click", ACTIONS.empty);
// Misschien heb je hem intussen in Windows zelf geleegd.
window.addEventListener("focus", showFill);
$("#open-bin").addEventListener("click", run(() => invoke("open_bin")));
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
  if (event.target.getAttribute("aria-disabled") !== "true") return;
  if (headRows.has(selected)) toggleGroup(headRows.get(selected), true);
  else if (current()) toggle(current(), true);
});
$("tbody").addEventListener("dblclick", (event) => {
  if (!event.target.closest(".box, .group")) ACTIONS.open();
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
  } else if (headRows.has(selected) && [" ", "Enter", "ArrowLeft", "ArrowRight"].includes(event.key)) {
    event.preventDefault();
    const name = selected.slice(GROUP.length);
    if (event.key === " ") toggleGroup(headRows.get(selected), !groupState(headRows.get(selected)).checked);
    else if (event.key === "Enter" || (event.key === "ArrowLeft") !== closed.has(name)) fold(name);
  } else if (event.key === " " && isFolder() && current()) {
    event.preventDefault();
    toggle(current(), !chosen.has(current().path));
  } else if (event.key === "Enter") {
    ACTIONS.open();
  }
});
$("#tabs").addEventListener("keydown", (event) => {
  const names = Object.keys(TABS);
  const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
  if (step) go(names[(names.indexOf(tab) + step + names.length) % names.length]);
});
/** Een andere zoekopdracht verandert alleen wat je ziet, niet wat je gekozen hebt. */
function find(text) {
  if (text === search) return;
  search = text;
  $("#list").scrollTo(0, 0);
  show();
}
let typing;
$("#search").addEventListener("input", () => {
  clearTimeout(typing);
  typing = setTimeout(() => find($("#search").value), 120);
});
// Deze toetsen horen hier bij de tekst. Kwamen ze bij de lijst terecht, dan zou Delete de vraag om weg te gooien openen.
$("#search").addEventListener("keydown", (event) => {
  if (event.key === "F5" || (event.ctrlKey && ["r", "f"].includes(event.key.toLowerCase()))) return;
  event.stopPropagation();
  if (["Escape", "Enter", "ArrowDown"].includes(event.key)) {
    event.preventDefault();
    clearTimeout(typing);
    if (event.key === "Escape") $("#search").value = "";
    find($("#search").value);
    if (event.key !== "Escape") $('tbody tr[tabindex="0"]')?.focus();
  }
});
$("#grouped").addEventListener("change", () => {
  grouped = $("#grouped").checked;
  localStorage.setItem("grouped", grouped);
  show();
});
document.addEventListener("keydown", (event) => {
  if (event.ctrlKey && event.key.toLowerCase() === "f") {
    event.preventDefault();
    if (!$("#picks").hidden && !viewing && !document.querySelector("dialog[open]")) $("#search").select();
    return;
  }
  // F5 en Ctrl+R zouden de pagina opnieuw laden, en dan ben je de uitslag kwijt.
  if (event.key === "F5" || (event.ctrlKey && event.key.toLowerCase() === "r")) {
    event.preventDefault();
    if (event.key === "F5" && !document.querySelector("dialog[open]")) ACTIONS.scan();
  } else if (!document.querySelector("dialog[open]") && !working) {
    if (event.ctrlKey && event.key.toLowerCase() === "a") {
      event.preventDefault();
      selectAll();
    }
    if (event.key === "Delete") ACTIONS.trash();
    if (event.key === "Escape") ACTIONS.clear();
  }
});
document.addEventListener("contextmenu", (event) => event.preventDefault());
$("#places").addEventListener("change", () => {
  remember();
  standard();
});
$("#places").addEventListener("submit", (event) => event.preventDefault());

listen("progress", ({ payload: [done, all] }) => {
  // Meldingen kunnen door elkaar binnenkomen; de balk gaat niet terug.
  if (!working || done < ($("#bar").hasAttribute("value") ? $("#bar").value : 0)) return;
  $("#bar").max = all;
  $("#bar").value = done;
  say(report && !fresh && seen ? `Looking again: ${done} of ${all}. Until then you see the results of ${moment(seen)}.` : `Looking: ${done} of ${all}`);
});
listen("restoring", ({ payload: [done, all] }) => {
  $("#bar").max = all;
  $("#bar").value = done;
});
listen("wait", () => say("One moment: CleanUp is moving something. You can close the window after that."));
listen("trashing", ({ payload: [done, all] }) => {
  $("#bar").max = all;
  $("#bar").value = done;
  say(`Checking and moving to the Recycle Bin: ${done + 1} of ${all}`);
});

grouped = $("#grouped").checked = localStorage.getItem("grouped") === "true";
let off = [];
try {
  const saved = JSON.parse(localStorage.getItem("off"));
  if (Array.isArray(saved)) off = saved;
} catch {
  // Dan staat gewoon alles aan.
}
for (const input of ticks()) input.checked = !off.includes(input.value);
say("Ready to scan");
initUpdates(explain, say);
loadBinIcons().finally(showFill);
// Eerst de uitslag van de vorige keer, en intussen opnieuw kijken. Wat we onthouden hebben mag het openen nooit
// tegenhouden: is die uitslag kapot of van een andere versie, dan beginnen we zonder.
try {
  const last = await invoke("last_report");
  if (last) [report, seen] = [last.report, last.at];
  show();
} catch {
  [report, seen] = [null, null];
  show();
}
own = await invoke("get_folders").catch((error) => (fail(error), []));
showOwn(off);
drives = await invoke("get_drives").catch(() => []);
let on = [];
try {
  const saved = JSON.parse(localStorage.getItem("drives"));
  if (Array.isArray(saved)) on = saved;
} catch {
  // Dan staan ze uit.
}
if (!off.includes(windows())) on.push(windows());
showDrives(on);
scan(true);
