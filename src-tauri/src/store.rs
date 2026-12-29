//! Het logboek en de lijst "altijd houden". Is een bestand onleesbaar, dan stoppen we:
//! doorgaan zou kunnen betekenen dat een map die je wilde houden toch weg mag.

use crate::{
    judge::{Area, Reason},
    scan::Report,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{fs, io, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// Opgeschreven vlak voor het weggooien. Blijft dit staan, dan is er iets onderbroken.
    Started,
    Trashed,
    Restored,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    pub at: i64,
    pub path: PathBuf,
    pub name: String,
    pub area: Area,
    pub bytes: u64,
    pub files: u64,
    pub why: Vec<LoggedReason>,
    pub state: State,
    /// Waar hij in de prullenbak staat.
    pub trash: Option<String>,
    /// Tijdelijke bestanden die samen zijn weggegooid, vormen één regel in het logboek.
    #[serde(default)]
    pub batch: Option<i64>,
    /// Alles wat je met één klik weggooide heeft hetzelfde nummer. Overview zet het zo bij elkaar.
    #[serde(default)]
    pub group: Option<i64>,
    /// Waar de map waar hij in stond toen echt was. Is die nu een link, dan zetten we niets terug.
    #[serde(default)]
    pub parent: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoggedReason {
    pub kind: String,
    pub detail: String,
}

impl From<&Reason> for LoggedReason {
    fn from(reason: &Reason) -> Self {
        LoggedReason { kind: reason.kind.into(), detail: reason.detail.clone() }
    }
}

pub struct Store {
    pub folder: PathBuf,
}

impl Store {
    fn read<T: DeserializeOwned + Default>(&self, name: &str) -> io::Result<T> {
        match fs::read(self.folder.join(name)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(T::default()),
            Err(error) => Err(error),
        }
    }

    /// Eerst een nieuw bestand, dan pas het oude vervangen: een half bestand kan zo niet.
    fn write<T: Serialize>(&self, name: &str, value: &T) -> io::Result<()> {
        use io::Write;
        fs::create_dir_all(&self.folder)?;
        let new = self.folder.join(format!("{name}.new"));
        let mut file = fs::File::create(&new)?;
        file.write_all(&serde_json::to_vec_pretty(value).map_err(io::Error::other)?)?;
        file.sync_all()?;
        drop(file);
        // Een virusscanner houdt een nieuw bestand soms heel even vast.
        let target = self.folder.join(name);
        for _ in 0..40 {
            if fs::rename(&new, &target).is_ok() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        fs::rename(new, target)
    }

    pub fn log(&self) -> io::Result<Vec<Entry>> {
        self.read("log.json")
    }

    pub fn save_log(&self, log: &[Entry]) -> io::Result<()> {
        self.write("log.json", &log)
    }

    /// Paden zoals `names::normal` ze schrijft.
    pub fn kept(&self) -> io::Result<Vec<String>> {
        self.read("keep.json")
    }

    /// Mappen die je zelf hebt toegevoegd.
    pub fn folders(&self) -> io::Result<Vec<PathBuf>> {
        self.read("folders.json")
    }

    /// De lijst met eigen mappen is alleen een lijst met plekken om te kijken. Is hij kapot, dan zetten we hem
    /// opzij en beginnen we leeg. Anders zou de app nooit meer kunnen scannen.
    pub fn repair_folders(&self) {
        if self.folders().is_err_and(|e| e.kind() == io::ErrorKind::InvalidData) {
            let _ = fs::rename(self.folder.join("folders.json"), self.folder.join("folders.damaged.json"));
        }
    }

    /// Waar een bestand staat, voor in een foutmelding.
    pub fn place(&self, name: &str) -> String {
        self.folder.join(name).to_string_lossy().into_owned()
    }

    pub fn save_folders(&self, folders: &[PathBuf]) -> io::Result<()> {
        self.write("folders.json", &folders)
    }

    /// De vorige uitslag, alleen om te laten zien bij het openen. Weggooien kan pas na een nieuwe scan.
    pub fn last(&self) -> serde_json::Value {
        self.read("last.json").unwrap_or_default()
    }

    pub fn save_last(&self, at: i64, report: &Report) -> io::Result<()> {
        #[derive(Serialize)]
        struct Last<'a> {
            at: i64,
            report: &'a Report,
        }
        self.write("last.json", &Last { at, report })
    }

    /// "light", "dark" of leeg voor wat Windows gebruikt. Een kapot bestand maakt hier niets uit.
    pub fn theme(&self) -> String {
        self.read("theme.json").unwrap_or_default()
    }

    pub fn save_theme(&self, theme: &str) -> io::Result<()> {
        self.write("theme.json", &theme)
    }

    pub fn save_kept(&self, kept: &[String]) -> io::Result<()> {
        self.write("keep.json", &kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_folder_list_is_set_aside_and_a_good_one_stays() {
        let store = Store { folder: std::env::temp_dir().join(format!("cleanup-folders-{}", std::process::id())) };
        store.save_folders(&["c:\\a".into()]).unwrap();
        store.repair_folders();
        let good = store.folders().unwrap().len();
        fs::write(store.folder.join("folders.json"), "[\"c:").unwrap();
        store.repair_folders();
        let (after, aside) = (store.folders().unwrap().len(), store.folder.join("folders.damaged.json").exists());
        fs::remove_dir_all(&store.folder).unwrap();
        assert_eq!((good, after, aside), (1, 0, true));
    }

    #[test]
    fn a_broken_file_is_an_error_and_a_missing_one_is_empty() {
        let store = Store { folder: std::env::temp_dir().join(format!("cleanup-store-{}", std::process::id())) };
        assert!(store.kept().unwrap().is_empty());
        store.save_kept(&["c:\\a".into()]).unwrap();
        let kept = store.kept().unwrap();
        fs::write(store.folder.join("keep.json"), "[\"c:").unwrap();
        let broken = store.kept();
        fs::remove_dir_all(&store.folder).unwrap();
        assert_eq!(kept, ["c:\\a"]);
        assert!(broken.is_err());
    }
}
