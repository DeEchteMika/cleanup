// De balk met een nieuwe versie, en zelf zoeken naar updates onderaan het venster.

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (selector) => document.querySelector(selector);

const SIX_HOURS = 6 * 60 * 60 * 1000;

let found = null;
let hidden = false; // je klikte op Later
let progress = null; // null: nog niet begonnen
let failure = null;

function render() {
  $("#update").hidden = !found || hidden;
  if (found) {
    const state = progress === null ? `Versie ${found.version} is er` : progress < 100 ? `Downloaden… ${progress}%` : "Installeren, CleanUp opent zo opnieuw…";
    $("#update-text").textContent = failure ?? state;
    $("#update").title = found.notes ?? "";
  }
  for (const button of [$("#update-now"), $("#update-later"), $("#find-update")]) button.disabled = progress !== null;
}

async function find() {
  const newer = await invoke("find_update");
  if (progress !== null) return;
  found = newer;
  hidden = false;
  failure = null;
}

async function findQuietly() {
  // Geen internet of GitHub even niet bereikbaar: dan proberen we het de volgende keer weer.
  if (progress === null) await find().catch(() => {});
  render();
}

export async function initUpdates(explain) {
  const version = await window.__TAURI__.app.getVersion();
  $("#version").textContent = `CleanUp ${version}`;

  $("#find-update").addEventListener("click", async () => {
    $("#find-update").disabled = true;
    $("#version").textContent = "Zoeken naar updates…";
    try {
      await find();
      $("#version").textContent = found ? `CleanUp ${version}. Versie ${found.version} is er.` : `CleanUp ${version} is de nieuwste versie.`;
    } catch (error) {
      $("#version").textContent = explain(error);
    }
    render();
  });
  $("#update-later").addEventListener("click", () => {
    hidden = true;
    render();
  });
  $("#update-now").addEventListener("click", async () => {
    progress = 0;
    failure = null;
    render();
    try {
      await invoke("install_update");
    } catch (error) {
      failure = explain(error);
      progress = null;
      render();
    }
  });
  await listen("update-progress", (event) => {
    progress = event.payload;
    render();
  });
  setInterval(findQuietly, SIX_HOURS);
  findQuietly();
}
