//! The folder of the images sent to nodes: `sends/<node>/` in the extension's
//! data folder. Each send gets its own file, never overwritten: an agent may
//! read it long after.

use std::path::{Path, PathBuf};

use crate::application::{KeptImage, Sends, StoreError};
use crate::domain::send::valid_file;

/// The folder, under the data folder.
pub const SENDS: &str = "sends";

/// The images sent, as files of one folder per node.
pub struct SendFolder {
    folder: PathBuf,
}

impl SendFolder {
    /// The folder `sends/` of `data_dir`, made absolute: the path laid in a
    /// node's input is read from the node's own folder.
    pub fn new(data_dir: &Path) -> Self {
        let folder = data_dir.join(SENDS);
        let folder = std::path::absolute(&folder).unwrap_or(folder);
        Self { folder }
    }

    /// The folder of the node `node`; `None` for an id that is no plain name.
    fn of(&self, node: &str) -> Option<PathBuf> {
        let plain = !node.is_empty() && node.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        plain.then(|| self.folder.join(node))
    }

    fn file(&self, node: &str, file: &str) -> Option<PathBuf> {
        let folder = self.of(node)?;
        valid_file(file).then(|| folder.join(file))
    }
}

fn storage(error: std::io::Error) -> StoreError {
    StoreError::Storage(format!("cannot keep the image sent: {error}"))
}

impl Sends for SendFolder {
    fn keep(
        &self,
        node: &str,
        stem: &str,
        extension: &str,
        bytes: &[u8],
    ) -> Result<KeptImage, StoreError> {
        let folder = self
            .of(node)
            .ok_or_else(|| StoreError::Storage(format!("`{node}` is no node id")))?;
        std::fs::create_dir_all(&folder).map_err(storage)?;
        let unique = uuid::Uuid::new_v4().simple().to_string();
        let file = format!("{stem}-{}.{extension}", &unique[..12]);
        let path = folder.join(&file);
        // `create_new`: a file never replaces another.
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, bytes))
            .map_err(storage)?;
        Ok(KeptImage {
            path: path.to_string_lossy().into_owned(),
            file,
        })
    }

    fn read(&self, node: &str, file: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let Some(path) = self.file(node, file) else {
            return Ok(None);
        };
        match std::fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(StoreError::Storage(format!(
                "cannot read the image sent: {e}"
            ))),
        }
    }

    fn discard(&self, node: &str, file: &str) {
        if let Some(path) = self.file(node, file) {
            let _ = std::fs::remove_file(path);
        }
    }

    fn forget(&self, node: &str) {
        if let Some(folder) = self.of(node) {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}
