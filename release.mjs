// Bouwt de ondertekende installer. Met --publish komt de versie ook op GitHub:
// in deze repo, en in de oude repo waar versies tot en met 0.9.2 nog updates zoeken.
// Gebruik: npm run release   of   npm run release -- --publish

import { execFileSync, execSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const REPO = "DeEchteMika/cleanup";
const OLD = "DeEchteMika/cleanup-releases";
const KEY = path.join(os.homedir(), ".tauri", "cleanup.key");
const publish = process.argv.includes("--publish");
const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim();
const stop = (why) => {
  console.error(why);
  process.exit(1);
};

const { version } = JSON.parse(fs.readFileSync("package.json", "utf8"));
const tag = `v${version}`;
if (JSON.parse(fs.readFileSync("src-tauri/tauri.conf.json", "utf8")).version !== version) stop("De versie in tauri.conf.json is anders dan in package.json.");
if (!fs.readFileSync("src-tauri/Cargo.toml", "utf8").includes(`version = "${version}"`)) stop("De versie in Cargo.toml is anders dan in package.json.");
const section = fs.readFileSync("CHANGELOG.md", "utf8").split(/^## /m).find((part) => part.startsWith(`${tag} `));
if (!section) stop(`In CHANGELOG.md staat nog niets over ${tag}.`);
const notes = section.slice(section.indexOf("\n")).trim();
if (!fs.existsSync(KEY)) stop(`De sleutel voor updates ontbreekt: ${KEY}`);
if (publish && git("status", "--porcelain")) stop("Commit eerst je wijzigingen.");
if (publish && git("tag", "--list", tag)) stop(`${tag} bestaat al.`);

const bundle = `src-tauri/target/release/bundle/nsis/CleanUp_${version}_x64-setup.exe`;
fs.rmSync(bundle, { force: true });
execSync("npx tauri build", {
  stdio: "inherit",
  env: {
    ...process.env,
    TAURI_SIGNING_PRIVATE_KEY: KEY,
    TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? "",
    // De installer is openbaar, dus de naam van je gebruikersmap hoort er niet in.
    CARGO_ENCODED_RUSTFLAGS: `--remap-path-prefix=${os.homedir()}=~`,
  },
});
const program = fs.readFileSync("src-tauri/target/release/cleanup.exe");
if (["latin1", "utf16le"].some((encoding) => program.toString(encoding).includes(os.homedir()))) stop("De naam van je gebruikersmap staat nog in het programma.");

const out = "src-tauri/target/release-files";
fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(out, { recursive: true });
const setup = `${out}/CleanUp-Setup.exe`;
fs.copyFileSync(bundle, setup);
fs.writeFileSync(
  `${out}/latest.json`,
  JSON.stringify(
    {
      version,
      notes,
      pub_date: new Date().toISOString(),
      platforms: {
        "windows-x86_64": {
          signature: fs.readFileSync(`${bundle}.sig`, "utf8"),
          url: `https://github.com/${REPO}/releases/download/${tag}/CleanUp-Setup.exe`,
        },
      },
    },
    null,
    2,
  ),
);
fs.writeFileSync(`${out}/notes.md`, `${notes}\n`);
console.log(`Klaar: ${setup}`);

if (publish) {
  git("tag", "-a", tag, "-m", tag);
  git("push", "origin", "HEAD", tag);
  const gh = (...args) => execFileSync("gh", args, { stdio: "inherit" });
  // Vanaf nu zien bestaande installaties de update.
  gh("release", "create", tag, setup, `${out}/latest.json`, "--verify-tag", "--title", tag, "--notes-file", `${out}/notes.md`);
  gh("release", "create", tag, setup, `${out}/latest.json`, "--repo", OLD, "--title", tag, "--notes-file", `${out}/notes.md`);
}
