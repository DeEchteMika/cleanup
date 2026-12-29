// Alle teksten bij wat Rust doorgeeft. De app is in het Engels.

export const TABS = {
  all: ["All", "Everything CleanUp looked at. Click a column to sort."],
  leftover: ["Leftovers", "Probably left behind: the program seems to be gone, and there is no reason to keep the folder."],
  doubt: ["Not sure", "Unknown, changed recently, or it may hold something personal. You can remove these, but CleanUp shows you why it isn't sure first."],
  temp: ["Temporary", "Files that programs left in the Temp folder. Old means: not touched since your laptop last started, and not in the last day. Caches are files that programs make again by themselves."],
  kept: ["Always keep", "Chosen by you. These folders can't be removed until you turn that off."],
  inUse: ["In use", "Belongs to something that is still on your laptop. These folders always stay."],
  protected: ["Protected", "Part of Windows, drivers, or shared by several programs. These folders always stay."],
  ghosts: ["Broken entries", "Still in the Windows list of programs, but the program itself can't be found."],
  log: ["Log", "Everything you removed with CleanUp. You can restore a folder as long as it is still in the Recycle Bin."],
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
  temp: "Temp",
  cache: "Cache",
  home: "User folder",
  shortcut: "Shortcuts",
  sharedShortcut: "Shortcuts (all users)",
};

export const SOURCES = {
  programs: "the list of programs",
  packages: "Store apps",
  traces: "programs you started before",
  running: "running programs",
  services: "services",
  startup: "startup items",
  components: "Windows components",
  path: "the search path",
  tasks: "scheduled tasks",
  shortcuts: "shortcuts",
};

const count = (n, one, many = `${one}s`) => `${n} ${Number(n) === 1 ? one : many}`;

export const days = (n) => (n === 0 ? "Today" : n === 1 ? "Yesterday" : n < 60 ? `${n} days ago` : n < 730 ? `${Math.round(n / 30.4)} months ago` : `${Math.floor(n / 365)} years ago`);

// Temp heeft een eigen tabblad; daar staat het oordeel in een kolom.
export const TEMP = { leftover: "Old", doubt: "Not sure", inUse: "In use" };

const REASONS = {
  cacheGraphics: () => "Prepared graphics of your games. Your games make them again, so they may load slower the first time.",
  cacheWeb: () => "Copies of pages and pictures, which are downloaded again. You stay signed in. Close the program first, or this stays in place.",
  cachePackages: () => "Downloaded packages. They are downloaded again when you need them.",
  deadShortcut: (d) => `This shortcut points to something that is gone: ${d}`,
  shortcutWorks: () => "This shortcut works again.",
  homeFolder: () => "Programs keep settings here, and sometimes passwords. Look inside before you remove it.",
  oldTemp: () => "Temporary, and nothing has touched it since your laptop last started.",
  sinceStart: () => "Created or changed since your laptop last started, or in the last day. A program may still need it.",
  program: (d) => `Belongs to ${d}, which is still installed.`,
  publisher: (d) => `There is still a program by ${d} on your laptop.`,
  package: (d) => `Belongs to the Store app ${d}.`,
  service: (d) => `The service ${d} uses this folder.`,
  startup: (d) => `Starts with Windows: ${d}`,
  appPath: (d) => `Windows knows a program here: ${d}`,
  component: (d) => `Registered with Windows as a component: ${d}`,
  path: (d) => `Listed in the environment variable ${d}.`,
  task: (d) => `Used by a scheduled task: ${d}`,
  shortcut: (d) => `The shortcut ${d} points here.`,
  running: (d) => `Running now: ${d}`,
  elsewhere: (d) => `Seems to belong to: ${d}`,
  protected: () => "On the fixed list of protected folders.",
  personal: (d) => `May hold something personal: ${d}`,
  unreadable: (d) => `${count(d, "item")} couldn't be read.`,
  links: (d) => `Holds ${count(d, "link")} to another place.`,
  sourceFailed: () => "Not every check succeeded.",
  recent: (d) => `Changed recently: ${days(Number(d)).toLowerCase()}.`,
  online: (d) => `${count(d, "file")} ${Number(d) === 1 ? "is" : "are"} only online, for example in OneDrive. Removing would take ${Number(d) === 1 ? "it" : "them"} away there too.`,
  keptInside: (d) => `You chose to always keep ${d}.`,
  holdsOther: (d) => `Holds something that must stay: ${d}`,
  noDate: () => "The last change can't be determined.",
  shared: () => "Shared by several programs.",
  gameData: () => "Games often keep their progress here.",
  hasProgram: (d) => `Still holds a program you have started: ${d}`,
  startedElsewhere: (d) => `This program still exists somewhere else: ${d}`,
  similar: (d) => `The name looks like ${d}.`,
  unknown: () => "No proof found that the program was removed.",
  goneProgram: (d) => `${d} is no longer installed.`,
  goneReference: (d) => `Windows still points to a file that is gone: ${d}`,
  goneTrace: (d) => `You started this program once and it is gone now: ${d}`,
  ownFolder: () => "It is on another drive or in a folder you chose yourself. Only you know if this can go.",
  empty: () => "There are no files in it.",
  save: (d) => `Holds saved games of ${d}.`,
  executables: (d) => `Note: there ${Number(d) === 1 ? "is" : "are"} still ${count(d, "program")} (.exe) in it.`,
  ghost: (d) => (d ? `No longer exists: ${d}` : "There is no program that goes with it."),
};

// Waarom iets niet kan. Alles wat hier niet staat, is een gewone reden van hierboven.
const PROBLEMS = {
  cacheBusy: () => "This was used in the last ten minutes. Try again later.",
  oldResults: () => "These are the results of last time. You can remove things after a new scan.",
  busy: () => "CleanUp is still busy with something else.",
  failed: (d) => `That didn't work.${d ? ` Windows says: ${d}` : ""}`,
  kept: () => "You chose to always keep this folder.",
  noPermission: () => "Windows didn't move this. You may have clicked No, or Windows doesn't allow it.",
  notConfirmed: () => "Confirm first that you want to remove this folder.",
  notAllowed: () => "This folder can't be removed.",
  notListed: () => "This folder isn't in the latest results. Scan again.",
  notReviewed: () => "Confirm first that you have checked the list.",
  missing: () => "The folder no longer exists.",
  moved: () => "The folder was replaced or is behind a link.",
  changed: () => "The folder has changed since the scan. Scan again.",
  fileInUse: (d) => `A program is still using a file in this folder: ${d}`,
  binFull: () => "This doesn't fit in the Recycle Bin anymore. Empty it yourself first, if there is nothing in it that you need.",
  binOff: () => "The Recycle Bin is turned off for this drive. CleanUp only removes things that you can restore.",
  binUnknown: () => "The Recycle Bin couldn't be checked.",
  noLog: () => "The log couldn't be updated.",
  logUnreadable: (d) => `The log is damaged, so CleanUp won't remove anything now. To start with an empty log, rename this file: ${d}`,
  keepUnreadable: (d) => `The Always keep list is damaged, so CleanUp won't scan now. To start with an empty list, rename this file: ${d}`,
  foldersUnreadable: () => "The list of added folders can't be read, so CleanUp won't scan now.",
  noSave: () => "Your choice couldn't be saved.",
  notInBin: () => "The folder is no longer in the Recycle Bin.",
  alreadyThere: () => "There is already a new folder in the old place. It won't be overwritten.",
  findUpdate: (d) => `Looking for updates failed: ${d}`,
  installUpdate: (d) => `Updating failed, nothing was changed: ${d}`,
  partly: () => "Part of the folder may have been moved already. Look in the Recycle Bin and restore it yourself if needed.",
  restoredPartly: () => "The folder is back, but isn't exactly the same as what was removed. Please check it.",
  network: () => "Network folders aren't supported. They have no Recycle Bin.",
  alreadyListed: () => "This folder is already in the list.",
  systemFolder: () => "This folder belongs to Windows, installed programs or another user, or holds keys and passwords. You can't add it.",
  tooBroad: () => "This folder is too broad: it holds Windows or your whole user folder. Pick a folder inside it.",
  parentGone: () => "The folder this was in no longer exists, or is now a link to another place.",
  tooLong: () => "The path is so long that CleanUp couldn't restore it from the Recycle Bin, so it stays.",
};
export const explain = (problem) => (problem?.kind ? (PROBLEMS[problem.kind] ?? REASONS[problem.kind] ?? (() => problem.kind))(problem.detail) : String(problem));
export const folders = (n) => count(n, "folder");
export const items = (n) => count(n, "item");
export const number = (n) => n.toLocaleString("en-GB");

export function size(bytes) {
  const units = [bytes === 1 ? "byte" : "bytes", "kB", "MB", "GB"];
  let at = 0;
  while (bytes >= 1000 && at < 3) {
    bytes /= 1000;
    at += 1;
  }
  return `${bytes.toLocaleString("en-GB", { maximumFractionDigits: at > 1 && bytes < 100 ? 1 : 0 })} ${units[at]}`;
}
