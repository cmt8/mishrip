//! What stays when the app is closed: settings, and what it has downloaded.

/// What the player last chose for `setting`, if anything.
pub fn setting(name: &str) -> Option<String> {
    memory::setting(name)
}

/// Remembers a choice of the player.
pub fn set(name: &str, value: &str) {
    if let Err(error) = memory::set(name, value) {
        log::warn!("could not remember {name}: {error}");
    }
}

/// Something small that was downloaded before. It can be gone at any time.
pub fn download(name: &str) -> Option<String> {
    place::download(name)
}

/// Keeps something small, so that it does not have to be downloaded again.
pub fn keep_download(name: &str, value: &str) {
    if let Err(error) = place::keep_download(name, value) {
        log::warn!("could not keep {name}: {error}");
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use place::{downloads, keep_in, store};

#[cfg(not(test))]
use place as memory;

/// Tests remember things for themselves, and leave the choices of the player alone.
#[cfg(test)]
mod memory {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::io::Result;

    thread_local! {
        static SETTINGS: RefCell<HashMap<String, String>> = RefCell::default();
    }

    pub fn setting(name: &str) -> Option<String> {
        SETTINGS.with_borrow(|settings| settings.get(name).cloned())
    }

    pub fn set(name: &str, value: &str) -> Result<()> {
        SETTINGS.with_borrow_mut(|settings| settings.insert(name.into(), value.into()));
        Ok(())
    }
}

/// Files, in the folders that are meant for them.
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(test, allow(dead_code))]
mod place {
    use std::fs;
    use std::io::Result;
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    /// Android has no such folders, see [`keep_in`].
    #[cfg(target_os = "android")]
    mod dirs {
        pub fn cache_dir() -> Option<super::PathBuf> {
            None
        }

        pub fn config_dir() -> Option<super::PathBuf> {
            None
        }
    }

    /// For systems that give every app a folder of its own, and no others.
    static OWN: OnceLock<PathBuf> = OnceLock::new();

    /// Keeps everything in this folder. Call it before the app starts. The names of the two folders
    /// in it are those of Android, which empties "cache" when the phone is full, and leaves it out
    /// of backups.
    pub fn keep_in(folder: PathBuf) {
        OWN.set(folder).ok();
    }

    /// Where downloads go, which can be deleted at any time.
    pub fn downloads() -> Option<PathBuf> {
        match OWN.get() {
            Some(own) => Some(own.join("cache")),
            None => Some(dirs::cache_dir()?.join("mishrip")),
        }
    }

    fn settings() -> Option<PathBuf> {
        match OWN.get() {
            Some(own) => Some(own.join("files")),
            None => Some(dirs::config_dir()?.join("mishrip")),
        }
    }

    pub fn setting(name: &str) -> Option<String> {
        fs::read_to_string(settings()?.join(name)).ok()
    }

    pub fn set(name: &str, value: &str) -> Result<()> {
        match settings() {
            Some(folder) => store(&folder.join(name), value.as_bytes()),
            None => Ok(()),
        }
    }

    pub fn download(name: &str) -> Option<String> {
        fs::read_to_string(downloads()?.join(name)).ok()
    }

    pub fn keep_download(name: &str, value: &str) -> Result<()> {
        match downloads() {
            Some(folder) => store(&folder.join(name), value.as_bytes()),
            None => Ok(()),
        }
    }

    /// Writes next to the target first, so a crash cannot leave half a file behind.
    pub fn store(path: &Path, bytes: &[u8]) -> Result<()> {
        let unfinished = path.with_extension("part");
        fs::create_dir_all(path.parent().unwrap_or(path))?;
        fs::write(&unfinished, bytes)?;
        fs::rename(unfinished, path)
    }
}

/// The storage that a browser has for every website.
#[cfg(target_arch = "wasm32")]
mod place {
    use web_sys::Storage;

    fn storage() -> Option<Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub fn setting(name: &str) -> Option<String> {
        storage()?.get_item(&format!("mishrip/{name}")).ok()?
    }

    pub fn set(name: &str, value: &str) -> Result<(), String> {
        let Some(storage) = storage() else {
            return Ok(());
        };
        let set = storage.set_item(&format!("mishrip/{name}"), value);
        set.map_err(|error| format!("{error:?}"))
    }

    // There is only one place for everything here.
    pub use set as keep_download;
    pub use setting as download;
}
