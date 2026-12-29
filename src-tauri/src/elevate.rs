//! Mappen van alle gebruikers (Program Files, ProgramData). Windows verplaatst ze zelf en vraagt daar zo nodig
//! toestemming voor. CleanUp krijgt nooit beheerdersrechten.

use crate::scan::is_link;
use std::{ffi::OsStr, fs, path::{Path, PathBuf}};
use windows::{
    Win32::{
        Foundation::{E_ABORT, HWND},
        System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::Shell::{
            FILEOPERATION_FLAGS, FOF_NOCONFIRMATION, FOF_NOCONFIRMMKDIR, FOF_NOERRORUI, FOF_SILENT, FOFX_RECYCLEONDELETE, FOFX_SHOWELEVATIONPROMPT,
            FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName,
            SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
        },
    },
    core::{HRESULT, HSTRING, PCWSTR, Ref, Result, implement},
};

pub enum Job {
    /// Naar de prullenbak.
    Recycle(Vec<PathBuf>),
    /// Uit de prullenbak: plek in de prullenbak, map waar het in hoort, naam.
    Restore(Vec<(String, PathBuf, String)>),
    /// Alleen voor de proef: een nepmap neerzetten.
    #[cfg(test)]
    Copy(PathBuf, PathBuf),
    /// Definitief uit de prullenbak: plekken in de prullenbak.
    Purge(Vec<String>),
}

/// Eén opdracht, dus ook maar één vraag van Windows. `owner` is ons venster, zodat de vraag ervoor komt te staan.
/// Of iets echt verplaatst is, kijkt de aanroeper zelf na.
pub fn run(job: Job, owner: isize) -> std::result::Result<(), String> {
    // De verkenner wil hiervoor een eigen draad.
    let thread = std::thread::spawn(move || unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = perform(&job, owner);
        CoUninitialize();
        result
    });
    thread.join().map_err(|_| "unknown".to_string())?.map_err(|e| e.message())
}

unsafe fn perform(job: &Job, owner: isize) -> Result<()> {
    unsafe {
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        let quiet = FOF_NOCONFIRMATION | FOF_NOCONFIRMMKDIR | FOF_NOERRORUI | FOF_SILENT | FOFX_SHOWELEVATIONPROMPT;
        let recycle = if matches!(job, Job::Recycle(_)) { FOFX_RECYCLEONDELETE } else { FILEOPERATION_FLAGS(0) };
        operation.SetOperationFlags(quiet | recycle)?;
        if owner != 0 {
            operation.SetOwnerWindow(HWND(owner as *mut _))?;
        }
        match job {
            Job::Recycle(paths) => {
                let guard: IFileOperationProgressSink = OnlyRecycle.into();
                for path in paths {
                    operation.DeleteItem(&item(path.as_os_str())?, &guard)?;
                }
            }
            Job::Restore(items) => {
                for (id, parent, name) in items {
                    operation.MoveItem(&item(OsStr::new(id))?, &item(parent.as_os_str())?, &HSTRING::from(name), None)?;
                }
            }
            #[cfg(test)]
            Job::Copy(from, to) => operation.CopyItem(&item(from.as_os_str())?, &item(to.as_os_str())?, PCWSTR::null(), None)?,
            Job::Purge(ids) => {
                for id in ids {
                    operation.DeleteItem(&item(OsStr::new(id))?, None)?;
                }
            }
        }
        operation.PerformOperations()
    }
}

unsafe fn item(path: &OsStr) -> Result<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }
}

/// Windows verwijdert iets definitief als het niet in de prullenbak kan. Dat houden we hier tegen.
#[implement(IFileOperationProgressSink)]
struct OnlyRecycle;

fn may_delete(flags: u32, path: &Path) -> bool {
    // Tussen onze controle en de toestemming zit tijd; een link is intussen dus niet te vertrouwen.
    flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0 && fs::symlink_metadata(path).is_ok_and(|meta| !is_link(&meta))
}

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for OnlyRecycle_Impl {
    fn PreDeleteItem(&self, flags: u32, item: Ref<IShellItem>) -> Result<()> {
        let path = unsafe {
            let name = item.ok()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string();
            CoTaskMemFree(Some(name.0.cast()));
            path.map_err(|_| E_ABORT)?
        };
        if may_delete(flags, Path::new(&path)) { Ok(()) } else { Err(E_ABORT.into()) }
    }
    fn StartOperations(&self) -> Result<()> { Ok(()) }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> { Ok(()) }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> { Ok(()) }
    fn ResetTimer(&self) -> Result<()> { Ok(()) }
    fn PauseTimer(&self) -> Result<()> { Ok(()) }
    fn ResumeTimer(&self) -> Result<()> { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_without_the_recycle_bin_and_never_a_link() {
        let root = std::env::temp_dir().join(format!("cleanup-elevate-{}", std::process::id()));
        let (real, link) = (root.join("echt"), root.join("link"));
        fs::create_dir_all(&real).unwrap();
        std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&real).output().unwrap();
        let recycle = TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32;
        let results = [may_delete(recycle, &real), may_delete(0, &real), may_delete(recycle, &link), may_delete(recycle, &root.join("weg"))];
        fs::remove_dir(&link).unwrap();
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(results, [true, false, false, false]);
    }
}
