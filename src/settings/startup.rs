//! "Start with Windows": a value under the user's Run key, so no admin rights are needed.

use windows::{
    Win32::{Foundation::*, System::Registry::*},
    core::*,
};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("Lumi");

pub fn enabled() -> bool {
    enabled_at(RUN_KEY)
}

pub fn set(on: bool) -> bool {
    set_at(RUN_KEY, on)
}

fn enabled_at(key_path: PCWSTR) -> bool {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, key_path, None, KEY_QUERY_VALUE, &mut key) != ERROR_SUCCESS {
            return false;
        }
        let found = RegQueryValueExW(key, NAME, None, None, None, None) == ERROR_SUCCESS;
        let _ = RegCloseKey(key);
        found
    }
}

fn set_at(key_path: PCWSTR, on: bool) -> bool {
    let exe = if on { std::env::current_exe().ok() } else { None };
    if on && exe.is_none() {
        return false;
    }
    set_exe_at(key_path, exe.as_deref())
}

/// Makes Windows start `exe` at sign-in.
pub fn set_exe(exe: &std::path::Path) -> bool {
    set_exe_at(RUN_KEY, Some(exe))
}

/// If the value is there, makes it start `exe` (the installer moves the program).
pub fn repoint(exe: &std::path::Path) -> bool {
    !enabled() || set_exe_at(RUN_KEY, Some(exe))
}

/// Writes the value for `exe`, or removes it for `None`.
fn set_exe_at(key_path: PCWSTR, exe: Option<&std::path::Path>) -> bool {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, key_path, None, KEY_SET_VALUE, &mut key) != ERROR_SUCCESS {
            return false;
        }
        let done = if let Some(exe) = exe {
            let command = format!("\"{}\"", exe.display());
            let units: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = std::slice::from_raw_parts(units.as_ptr() as *const u8, units.len() * 2);
            RegSetValueExW(key, NAME, None, REG_SZ, Some(bytes)) == ERROR_SUCCESS
        } else {
            // Removing a value that is not there is fine.
            let result = RegDeleteValueW(key, NAME);
            result == ERROR_SUCCESS || result == ERROR_FILE_NOT_FOUND
        };
        let _ = RegCloseKey(key);
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_is_added_and_removed() {
        // A scratch key, so the real Run key is never touched.
        let path = HSTRING::from(format!("Software\\LumiTest{}", std::process::id()));
        let mut key = HKEY::default();
        unsafe {
            let created = RegCreateKeyW(HKEY_CURRENT_USER, &path, &mut key);
            assert_eq!(created, ERROR_SUCCESS);
            let _ = RegCloseKey(key);
        }
        let at = PCWSTR(path.as_ptr());
        assert!(!enabled_at(at));
        assert!(set_at(at, true));
        assert!(enabled_at(at));
        assert!(set_at(at, false));
        assert!(!enabled_at(at));
        assert!(set_at(at, false), "removing twice is fine");
        unsafe {
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &path);
        }
    }
}
