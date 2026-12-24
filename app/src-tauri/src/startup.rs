//! Starting with Windows: one line in the person's own list of programs opened when they sign in,
//! the list Task Manager shows. It opens MarketMonitor in the tray. Uninstalling takes the line away.

use serde::Serialize;

/// Opens in the tray, without the window.
pub const TRAY: &str = "--tray";

#[derive(Debug, Clone, Serialize)]
pub struct Startup {
    /// Only Windows has the list.
    pub can: bool,
    pub on: bool,
}

pub fn now() -> Startup {
    Startup { can: cfg!(windows), on: os::is_on() }
}

pub fn set(on: bool) -> Result<Startup, String> {
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        os::add(&line(&exe.to_string_lossy()))?;
    } else {
        os::remove()?;
    }
    Ok(now())
}

/// Quoted, because folders have spaces in their names.
fn line(exe: &str) -> String {
    format!("\"{exe}\" {TRAY}")
}

#[cfg(windows)]
mod os {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ};

    const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// What Task Manager switched off: the first byte is odd for those.
    const SWITCHED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    /// The installer's name for the program: its uninstaller removes the line by it.
    const NAME: &str = "MarketMonitor";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn done(code: u32) -> Result<(), String> {
        if code == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(std::io::Error::from_raw_os_error(code as i32).to_string())
        }
    }

    pub fn is_on() -> bool {
        let (name, list, switched) = (wide(NAME), wide(LIST), wide(SWITCHED));
        // SAFETY: the names end in a zero, and the buffer is as long as said.
        unsafe {
            if RegGetValueW(HKEY_CURRENT_USER, list.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) != ERROR_SUCCESS {
                return false;
            }
            let mut mark = [0u8; 64];
            let mut size = mark.len() as u32;
            let found = RegGetValueW(HKEY_CURRENT_USER, switched.as_ptr(), name.as_ptr(), RRF_RT_REG_BINARY, null_mut(), mark.as_mut_ptr().cast(), &mut size) == ERROR_SUCCESS;
            !(found && mark[0] % 2 == 1)
        }
    }

    pub fn add(line: &str) -> Result<(), String> {
        let (name, list, line) = (wide(NAME), wide(LIST), wide(line));
        // Asked for here, so no longer switched off there.
        forget(SWITCHED)?;
        // SAFETY: the names and the line end in a zero; the size is the line's in bytes.
        done(unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, list.as_ptr(), name.as_ptr(), REG_SZ, line.as_ptr().cast(), (line.len() * 2) as u32) })
    }

    pub fn remove() -> Result<(), String> {
        forget(LIST)
    }

    fn forget(key: &str) -> Result<(), String> {
        let (key, name) = (wide(key), wide(NAME));
        // SAFETY: both names end in a zero.
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
            ERROR_FILE_NOT_FOUND => Ok(()),
            code => done(code),
        }
    }
}

#[cfg(not(windows))]
mod os {
    const NOT_HERE: &str = "Starting by itself works on Windows only";

    pub fn is_on() -> bool {
        false
    }

    pub fn add(_: &str) -> Result<(), String> {
        Err(NOT_HERE.into())
    }

    pub fn remove() -> Result<(), String> {
        Err(NOT_HERE.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_with_spaces_stays_one_name() {
        assert_eq!(line(r"C:\Users\Example Person\marketmonitor.exe"), r#""C:\Users\Example Person\marketmonitor.exe" --tray"#);
    }
}
