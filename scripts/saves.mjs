// Maakt src-tauri/data/saves.txt: waar games hun saves bewaren, uit de lijst van Ludusavi (MIT).
// Gebruik: node scripts/saves.mjs pad/naar/manifest.yaml
// Lijst: https://github.com/mtkennerly/ludusavi-manifest/blob/master/data/manifest.yaml
import { readFileSync, writeFileSync } from "node:fs";

const ROOTS = [
  ["<winlocalappdatalow>/", "low"],
  ["<winlocalappdata>/", "local"],
  ["<winappdata>/", "roaming"],
  ["<winprogramdata>/", "programdata"],
  ["<home>/appdata/locallow/", "low"],
  ["<home>/appdata/local/", "local"],
  ["<home>/appdata/roaming/", "roaming"],
];
const unquote = (text) => (text.startsWith('"') ? JSON.parse(text) : text.startsWith("'") ? text.slice(1, -1).replaceAll("''", "'") : text);

const found = new Map();
let game = "";
let section = "";
let path = null;
let tags = [];
const finish = () => {
  // Zonder label weten we het niet zeker, dus dan telt het ook als save.
  if (path && (tags.includes("save") || !tags.length)) {
    const [prefix, root] = ROOTS.find(([p]) => path.toLowerCase().startsWith(p)) ?? [];
    const rest = root && path.slice(prefix.length).replace(/\/+/g, "/").replace(/\/$/, "");
    // De eerste map moet vastliggen, anders zou de regel op alles passen.
    if (rest && !/[<*?[]/.test(rest.split("/")[0]) && !rest.includes("..")) {
      const key = `${root}\t${rest.toLowerCase()}`;
      if (!found.has(key)) found.set(key, game);
    }
  }
  path = null;
  tags = [];
};
for (const line of readFileSync(process.argv[2], "utf8").split(/\r?\n/)) {
  let m;
  if ((m = line.match(/^(\S.*?):(\s*\{\})?\s*$/))) {
    finish();
    game = unquote(m[1]);
    section = "";
  } else if ((m = line.match(/^ {2}(\w+):/))) {
    finish();
    section = m[1];
  } else if (section === "files" && (m = line.match(/^ {4}(\S.*?):(\s*\{\})?\s*$/))) {
    finish();
    path = unquote(m[1]);
  } else if (section === "files" && (m = line.match(/^ {8}- (save|config)\s*$/))) tags.push(m[1]);
}
finish();
const lines = [...found].map(([key, name]) => `${key}\t${name.replace(/\s+/g, " ")}`).sort();
writeFileSync(new URL("../src-tauri/data/saves.txt", import.meta.url), lines.join("\n") + "\n");
console.log(`${lines.length} plekken`);
