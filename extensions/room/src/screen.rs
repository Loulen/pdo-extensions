//! The Écran partagé of each Room: the one content Claude shows there, the same
//! for everyone, until another replaces it. One file per Room in the folder of
//! the extension: it survives a restart and goes with the Room.
//!
//! Beside them, `pages/`: where Claude writes a page before it shows it, a folder
//! per Room, out of the repository. The Harnais vocal lets it write there.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use pdo_extension_kit::serde_json;
use serde::{Deserialize, Serialize};

use crate::page;

/// What Claude shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Content {
    /// A page Claude wrote.
    Page { html: String },
    /// A screen of PDO, by its link: `#/runs/…`.
    Pdo { link: String },
    /// A remote site, by its address.
    Site { url: String },
}

/// A content and its place in what the Room was shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    /// Grows with each content of the Room, a clear in between included.
    pub revision: u64,
    /// The same from a page to its corrections: they keep their scroll position.
    pub document: u64,
    pub title: String,
    #[serde(flatten)]
    pub content: Content,
}

/// The Écran partagé, as the page of Room reads it.
#[derive(Debug, Clone, Serialize)]
pub struct ScreenView {
    pub revision: u64,
    pub document: u64,
    pub title: String,
    /// `page`, `pdo` or `site`.
    pub kind: &'static str,
    /// What the frame, and a new tab, open.
    pub href: String,
}

pub struct Screens {
    folder: PathBuf,
    pages: PathBuf,
    /// By the id of the Room.
    shown: Mutex<HashMap<String, Arc<Shown>>>,
}

impl Screens {
    /// The contents kept in `data`, the folder of the extension.
    pub fn kept_in(data: &Path) -> Self {
        let folder = data.join("screens");
        let mut shown = HashMap::new();
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let id = path.file_stem().and_then(|id| id.to_str());
            let (Some(id), Some("json")) = (id, path.extension().and_then(|e| e.to_str())) else {
                continue;
            };
            match read(&path) {
                Ok(content) => {
                    shown.insert(id.to_string(), Arc::new(content));
                }
                Err(e) => eprintln!("room: {} cannot be read: {e}", path.display()),
            }
        }
        Self {
            folder,
            pages: data.join("pages"),
            shown: Mutex::new(shown),
        }
    }

    pub fn of(&self, room: &str) -> Option<Arc<Shown>> {
        self.lock().get(room).cloned()
    }

    pub fn view(&self, room: &str) -> Option<ScreenView> {
        let shown = self.of(room)?;
        let (kind, href) = match &shown.content {
            Content::Page { .. } => (
                "page",
                // The address changes with the page: never an older one.
                format!("/ext/room/v1/rooms/{room}/page?v={}", shown.revision),
            ),
            Content::Pdo { link } => ("pdo", format!("/{link}")),
            Content::Site { url } => ("site", url.clone()),
        };
        Some(ScreenView {
            revision: shown.revision,
            document: shown.document,
            title: shown.title.clone(),
            kind,
            href,
        })
    }

    /// Replaces what `room` shows; its new revision.
    pub fn show(&self, room: &str, title: String, content: Content) -> std::io::Result<u64> {
        let mut shown = self.lock();
        let before = shown.get(room);
        let revision = now().max(before.map_or(0, |before| before.revision + 1));
        let document = before
            .filter(|before| corrects(before, &title, &content))
            .map_or(revision, |before| before.document);
        let next = Shown {
            revision,
            document,
            title,
            content,
        };
        self.write(room, &next)?;
        shown.insert(room.to_string(), Arc::new(next));
        Ok(revision)
    }

    /// Where the Claude of the Room `name` writes the page it is about to show.
    pub fn draft(&self, name: &str) -> PathBuf {
        self.pages.join(folder_name(name)).join("page.html")
    }

    /// The Room `room`, named `name`, is deleted: so is all it showed.
    pub fn forget(&self, room: &str, name: &str) -> std::io::Result<()> {
        self.clear(room)?;
        match std::fs::remove_dir_all(self.pages.join(folder_name(name))) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// `room` shows nothing any more; whether it showed something.
    pub fn clear(&self, room: &str) -> std::io::Result<bool> {
        let mut shown = self.lock();
        match self.path(room).map(std::fs::remove_file) {
            Some(Err(e)) if e.kind() != ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        Ok(shown.remove(room).is_some())
    }

    /// Beside its place, then moved there: never half a file.
    fn write(&self, room: &str, shown: &Shown) -> std::io::Result<()> {
        let path = self
            .path(room)
            .ok_or_else(|| std::io::Error::other("the room's id names no file"))?;
        std::fs::create_dir_all(&self.folder)?;
        let aside = path.with_extension("tmp");
        std::fs::write(&aside, serde_json::to_vec(shown)?)?;
        std::fs::rename(aside, path)
    }

    fn path(&self, room: &str) -> Option<PathBuf> {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        let named = !room.is_empty() && room.chars().all(plain);
        named.then(|| self.folder.join(format!("{room}.json")))
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Arc<Shown>>> {
        self.shown.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn read(path: &Path) -> std::io::Result<Shown> {
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

/// A folder's name for the Room `name`, that a person recognises: its letters,
/// then what tells it from a name with the same ones (FNV-1a).
fn folder_name(name: &str) -> String {
    let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    let letters: String = name.chars().take(40).map(plain).collect();
    let hash = name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    format!("{}-{hash:08x}", letters.to_ascii_lowercase())
}

/// In milliseconds: a revision given after a clear is still a new one.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// Whether `content` is the page shown before, corrected: under the same title,
/// or with most of its lines.
fn corrects(before: &Shown, title: &str, content: &Content) -> bool {
    let (Content::Page { html: old }, Content::Page { html: new }) = (&before.content, content)
    else {
        return false;
    };
    (before.title == title && title != page::UNTITLED) || mostly_the_same(old, new)
}

fn mostly_the_same(old: &str, new: &str) -> bool {
    fn lines(html: &str) -> impl Iterator<Item = &str> {
        html.lines().map(str::trim).filter(|line| line.len() > 3)
    }
    let known: std::collections::HashSet<&str> = lines(old).collect();
    let (mut kept, mut all) = (0, 0);
    for line in lines(new) {
        all += 1;
        kept += usize::from(known.contains(line));
    }
    kept * 2 > all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(html: &str) -> (String, Content) {
        let html = html.to_string();
        (page::title(&html), Content::Page { html })
    }

    fn screens(folder: &Path) -> Screens {
        Screens::kept_in(folder)
    }

    #[test]
    fn a_corrected_page_is_the_same_document_and_another_one_is_not() {
        let folder = tempfile::tempdir().unwrap();
        let screens = screens(folder.path());
        let show = |html: &str| {
            let (title, content) = page(html);
            screens.show("r", title, content).unwrap();
            screens.of("r").unwrap()
        };
        let map =
            show("<title>Map</title>\n<h1>Big</h1>\n<p>one branch</p>\n<p>another branch</p>");
        let smaller = show("<title>Map</title>\n<h2>Rewritten</h2>");
        assert!(smaller.revision > map.revision);
        assert_eq!(smaller.document, map.document, "under the same title");
        let first =
            show("<title>Plan</title>\n<p>first step</p>\n<p>second step</p>\n<p>third</p>");
        assert_eq!(first.document, first.revision, "another page");
        let renamed =
            show("<title>Our plan</title>\n<p>first step</p>\n<p>second step</p>\n<p>third</p>");
        assert_eq!(renamed.document, first.document, "with most of its lines");
        let link = "#/runs/1".to_string();
        screens
            .show("r", "Run 1".into(), Content::Pdo { link })
            .unwrap();
        let back = show("<title>Our plan</title>");
        assert_eq!(back.document, back.revision, "something else came between");
    }

    #[test]
    fn each_room_has_a_folder_of_its_own_for_its_pages() {
        let folder = tempfile::tempdir().unwrap();
        let screens = screens(folder.path());
        let names = [
            "Canvas bugs",
            "Canvas-bugs",
            "../../etc",
            "équipe",
            "équipa",
        ];
        let drafts: std::collections::HashSet<PathBuf> =
            names.iter().map(|name| screens.draft(name)).collect();
        assert_eq!(drafts.len(), names.len());
        for draft in &drafts {
            let pages = draft.parent().unwrap().parent().unwrap();
            assert_eq!(pages, folder.path().join("pages"), "{draft:?}");
        }
        for name in &names[..2] {
            std::fs::create_dir_all(screens.draft(name).parent().unwrap()).unwrap();
        }
        screens.forget("r", names[0]).unwrap();
        screens.forget("r", names[0]).unwrap();
        assert!(!screens.draft(names[0]).parent().unwrap().exists());
        assert!(screens.draft(names[1]).parent().unwrap().exists());
    }

    #[test]
    fn a_revision_never_comes_back_after_a_clear() {
        let folder = tempfile::tempdir().unwrap();
        let screens = screens(folder.path());
        let (title, content) = page("<h1>One</h1>");
        let first = screens.show("r", title.clone(), content.clone()).unwrap();
        assert!(screens.clear("r").unwrap());
        assert!(!screens.clear("r").unwrap(), "nothing left to clear");
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(screens.show("r", title, content).unwrap() > first);
    }

    #[test]
    fn an_id_that_is_no_file_name_writes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let screens = screens(folder.path());
        for id in ["", "../r", "a/b", "."] {
            let (title, content) = page("<h1>One</h1>");
            assert!(screens.show(id, title, content).is_err(), "{id:?}");
        }
    }
}
