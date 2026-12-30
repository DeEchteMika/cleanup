# Changelog

## v1.1.0 (2026-12-30)

- Search: type a name, folder, program or reason above the list, or press Ctrl+F. Select all only takes what you see, and CleanUp tells you if something you selected is out of sight
- Group by program: everything that belongs to the same program together, with the total size and one box for the whole group. Click a group to fold it
- This only changes what you see. What can be removed, and the checks before that, stay the same

## v1.0.0 (2026-12-30)

- The first full version. The code and all versions are now together at github.com/DeEchteMika/cleanup
- Updates come from there from now on

## v0.9.2 (2026-12-29)

A safety update. CleanUp was tested hard with fake folders, and everything found is fixed.

- Pressing Enter on the box in the Empty Recycle Bin question could empty the whole bin. Now only a click on the button itself counts
- Only one question at a time, so your answer can never count for something else
- What you always keep, or what is protected or in use, now also stops the folder around it from being removed
- Restore always takes exactly what CleanUp removed, also when a program made the folder again or you removed it twice
- Restoring never overwrites something new, and never follows a link to another place
- Quick clean only takes caches, old temporary files and empty folders. Leftovers with files in them are up to you
- Folders with photos, databases, wallets, chats or backups are "Not sure". So is everything on other drives and in your own folders
- Programs are recognised better: with special letters in the name, on a drive that isn't connected, or in scheduled tasks
- Files that are only online, for example in OneDrive, stay
- Paths too long to restore, and folders that changed since the scan, stay in place

## v0.9.1 (2026-12-29)

- All drives in your laptop are now in one list, with the Windows drive on top. Turn that one off to look only at another drive
- A folder that holds something like `.aws` or `.claude` inside it is always "Not sure"

## v0.9.0 (2026-12-29)

- New place to look: hidden program folders in your user folder, such as `.program`. They are always "Not sure" when there are files in them, because programs keep settings and sometimes passwords there
- Folders with keys, passwords or chats, such as `.ssh` and `.claude`, are always protected, wherever they are
- New: dead shortcuts on your desktop and in the Start menu. Only when the program is really gone, and Windows can't find it somewhere else
- Other drives in your laptop are listed too. They are off until you turn them on, and CleanUp never picks anything there by itself
- Quick clean never takes anything from these new places

## v0.8.0 (2026-12-29)

- You can now remove leftovers from Program Files, Common Files and ProgramData too
- Windows itself asks for permission when that is needed, once for up to 20 folders. CleanUp never gets administrator rights
- These folders also go to the Recycle Bin, and you can restore them. If Windows can't put one in the Recycle Bin, it stays in place
- Quick clean never takes folders from these places

## v0.7.0 (2026-12-29)

- New button "Overview": everything you removed, grouped per click, newest first. Restore a whole group with one button
- Overview shows how much is still in the Recycle Bin, and has a button that opens it
- New button "Empty Recycle Bin", with the icon of Windows itself. You first see what is in it and what CleanUp didn't put there, and you can choose to keep that part
- A small bar under that button shows how full the Recycle Bin is. It turns red from 90%
- New chart on the left: how much space each kind takes, and the total. Click a color to see what is in it
- Fixed: CleanUp could open without ever scanning when something it remembered was damaged or came from another version
- A damaged list of your own folders is now set aside instead of blocking every scan
- When something goes wrong you now see the real cause, also when CleanUp can't start at all

## v0.6.0 (2026-12-29)

- New button "Quick clean": one click removes everything CleanUp is sure about. That is caches, old temporary files, and leftovers of programs that are gone and haven't changed for 90 days
- Quick clean never takes anything that is marked Not sure, In use, Protected or Always keep, or that is in a folder you added yourself
- You first see what goes and how much space it takes. Everything goes to the Recycle Bin, is one line in the log, and can be restored all at once
- CleanUp now finds caches of NVIDIA, AMD, Intel and DirectX, browsers, Discord, VS Code, Slack, Steam, Spotify, npm, pip and NuGet. You find them in the tab Temporary
- Browser caches only go when the browser is closed. Passwords, bookmarks, cookies and offline data are never touched

## v0.5.3 (2026-12-29)

- "Select all" now works in every tab, also in All and Not sure. Folders CleanUp isn't sure about are still shown first, with the reasons, before anything is removed

## v0.5.2 (2026-12-29)

- Fixed: after Select all in Temporary, you couldn't undo your selection in the other tabs. "Select all" and "Select none" are now two buttons in the same place in every tab with folders
- "Select none" now clears everything you selected, also in other tabs
- Fixed: Remove was available in the tabs Log and Broken entries, where you can't see what you selected

## v0.5.1 (2026-12-29)

- New button "Select all" (or Ctrl+A) in the tabs Temporary and Leftovers. It replaces the small box at the top of the Temporary list
- Above the list you now see how many items you have selected, and how much space they take
- The icon is now a red folder with fire

## v0.5.0 (2026-12-29)

- New tab "Temporary": clean up old files in the Temp folder. One checkbox at the top selects everything old
- Old means: not created or changed since your laptop last started, and not in the last day. Anything newer or in use stays, and anything that may be personal is marked "Not sure"
- Temporary files that you remove together are one line in the log, and you can restore them together
- CleanUp now scans when you open it. Until that is done you see the results of last time, which you can look at but not remove yet
- You can look around in the results while a scan is running
- After an update, Windows shows the new icon right away

## v0.4.1 (2026-12-29)

- New icon: a folder that crumbles away in fire colours, with a sharper version for small sizes. The installer has it too

## v0.4.0 (2026-12-29)

- The whole app and its installer are in English
- New All tab with everything from the other tabs and a Status column. It opens by default
- You no longer have to open a "Not sure" folder first. When you remove it, CleanUp asks if you are sure and shows its reasons

## v0.3.0 (2026-12-29)

- New look, like a classic Windows program: menu bar, toolbar, tabs and a status bar
- A compact table that you sort by clicking a column, with the details in a panel below it
- Every folder has a checkbox. If a folder can't be removed, the checkbox is grey and tells you why
- "Not sure" folders can be selected after you have looked at them
- Choose per place where CleanUp looks, and add your own folders. Windows folders and choices that are too broad are refused
- Light, dark or same as Windows, in the View menu
- Keyboard: F5, arrow keys, space, Enter and Delete
- F5 no longer clears the results by accident

## v0.2.0 (2026-12-29)

- Move folders to the Recycle Bin after selecting and confirming them yourself. Never permanently
- Everything is checked again right before removal, including files in use and room in the Recycle Bin
- "Not sure" folders can only be removed one by one, after you have looked at them
- Log with a button to restore a folder
- "Always keep" for folders that must never go
- Recognises saved games of thousands of games with the Ludusavi list, and more spellings such as `SAVEDGAMES`
- Tells you when there are still programs (.exe) in a folder
- Updates: CleanUp looks for a new version at startup and every six hours, and only installs it when you click Update now
- ProgramData and Program Files are view only

## v0.1.0 (2026-12-29)

- Finds leftovers of uninstalled programs in AppData, ProgramData and Program Files
- Gives every folder a label with an explanation: leftover, not sure, in use or protected
