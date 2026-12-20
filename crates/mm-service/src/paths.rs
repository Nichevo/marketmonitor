//! The data folder. Order: the `MARKETMONITOR_HOME` environment variable, then `D:\Marketmonitor`
//! when a D: drive exists, then the usual per-user app data folder. Price history and settings
//! live in `<home>\data\marketmonitor.db`.

use std::path::{Path, PathBuf};

pub fn home() -> PathBuf {
    if let Some(h) = std::env::var_os("MARKETMONITOR_HOME").filter(|h| !h.is_empty()) {
        return PathBuf::from(h);
    }
    if cfg!(windows) && Path::new("D:\\").exists() {
        return PathBuf::from("D:\\Marketmonitor");
    }
    if let Some(a) = std::env::var_os("APPDATA") {
        return PathBuf::from(a).join("MarketMonitor");
    }
    if let Some(h) = std::env::var_os("HOME") {
        return PathBuf::from(h).join(".local/share/marketmonitor");
    }
    PathBuf::from("marketmonitor")
}

pub fn data_dir(home: &Path) -> PathBuf {
    home.join("data")
}

pub fn database(home: &Path) -> PathBuf {
    data_dir(home).join("marketmonitor.db")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_lives_in_data() {
        let d = database(Path::new("/x"));
        assert!(d.ends_with("data/marketmonitor.db"));
    }
}
