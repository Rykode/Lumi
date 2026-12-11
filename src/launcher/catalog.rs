//! The list of installed apps: Start menu shortcuts plus what is registered as installed.

use std::path::{Path, PathBuf};

use windows::{
    Win32::{Foundation::*, System::Registry::*},
    core::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    App,
    File,
    /// An answer, a timer or a command from `instant`; what it does is in its target.
    Instant,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    pub name: String,
    pub target: String,
    pub kind: Kind,
}

fn is_shortcut(target: &str) -> bool {
    target.to_lowercase().ends_with(".lnk")
}

/// One entry per name (case-insensitive); a Start menu shortcut wins over a registry entry, otherwise the first.
pub fn dedupe(mut entries: Vec<Entry>) -> Vec<Entry> {
    entries.sort_by_key(|e| !is_shortcut(&e.target));
    let mut seen = std::collections::HashSet::new();
    entries.retain(|e| seen.insert(e.name.to_lowercase()));
    entries
}

fn shortcuts_in(dir: &Path, out: &mut Vec<Entry>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for item in read.flatten() {
        let path = item.path();
        if path.is_dir() {
            shortcuts_in(&path, out);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
            && let Some(name) = path.file_stem().and_then(|s| s.to_str())
            && !name.to_lowercase().contains("uninstall")
        {
            out.push(Entry { name: name.to_string(), target: path.to_string_lossy().into_owned(), kind: Kind::App });
        }
    }
}

fn start_menus() -> Vec<PathBuf> {
    ["ProgramData", "APPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|base| Path::new(&base).join("Microsoft").join("Windows").join("Start Menu").join("Programs"))
        .collect()
}

fn reg_string(key: HKEY, name: &str) -> Option<String> {
    let name = HSTRING::from(name);
    let mut size = 0u32;
    unsafe {
        if RegGetValueW(key, None, &name, RRF_RT_REG_SZ, None, None, Some(&mut size)) != ERROR_SUCCESS || size < 2 {
            return None;
        }
        let mut buffer = vec![0u16; size as usize / 2 + 1];
        if RegGetValueW(key, None, &name, RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr() as *mut _), Some(&mut size)) != ERROR_SUCCESS {
            return None;
        }
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..end]))
    }
}

fn reg_dword(key: HKEY, name: &str) -> Option<u32> {
    let name = HSTRING::from(name);
    let (mut value, mut size) = (0u32, 4u32);
    let result = unsafe { RegGetValueW(key, None, &name, RRF_RT_REG_DWORD, None, Some(&mut value as *mut u32 as *mut _), Some(&mut size)) };
    (result == ERROR_SUCCESS).then_some(value)
}

/// The program file named by a `DisplayIcon` value, which may be quoted and end in `,index`.
fn icon_exe(value: &str) -> Option<String> {
    let value = value.trim();
    let path = match value.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => value.rsplit_once(',').map_or(value, |(p, _)| p),
    };
    (path.to_lowercase().ends_with(".exe") && Path::new(path).is_file()).then(|| path.to_string())
}

fn registered_apps(root: HKEY, path: &str, out: &mut Vec<Entry>) {
    let mut key = HKEY::default();
    let path = HSTRING::from(path);
    unsafe {
        if RegOpenKeyExW(root, &path, None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return;
        }
        for index in 0.. {
            let mut buffer = [0u16; 256];
            let mut len = buffer.len() as u32;
            if RegEnumKeyExW(key, index, Some(PWSTR(buffer.as_mut_ptr())), &mut len, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            let child = HSTRING::from(String::from_utf16_lossy(&buffer[..len as usize]));
            let mut app = HKEY::default();
            if RegOpenKeyExW(key, &child, None, KEY_READ, &mut app) != ERROR_SUCCESS {
                continue;
            }
            let hidden = reg_dword(app, "SystemComponent") == Some(1);
            if let (false, Some(name), Some(exe)) = (hidden, reg_string(app, "DisplayName"), reg_string(app, "DisplayIcon").and_then(|v| icon_exe(&v)))
                && !name.to_lowercase().contains("uninstall")
            {
                out.push(Entry { name, target: exe, kind: Kind::App });
            }
            let _ = RegCloseKey(app);
        }
        let _ = RegCloseKey(key);
    }
}

/// The Store (packaged) apps, which have no Start menu shortcut file and no uninstall entry: the shell lists
/// them in its Apps folder, each with an app id such as `Microsoft.WindowsCalculator_8wekyb3d8bbwe!App`.
fn packaged_apps(out: &mut Vec<Entry>) {
    use windows::Win32::{
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::Shell::{BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT, SHGetKnownFolderItem, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING},
    };
    unsafe {
        let started = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let text = |item: &IShellItem, form| {
            let name = item.GetDisplayName(form).ok()?;
            let value = name.to_string().ok();
            CoTaskMemFree(Some(name.0 as *const _));
            value
        };
        if let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)
            && let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems)
        {
            loop {
                let mut got = [None];
                let mut fetched = 0u32;
                if items.Next(&mut got, Some(&mut fetched)).is_err() || fetched == 0 {
                    break;
                }
                let Some(item) = got[0].take() else {
                    break;
                };
                if let (Some(name), Some(id)) = (text(&item, SIGDN_NORMALDISPLAY), text(&item, SIGDN_PARENTRELATIVEPARSING))
                    && id.contains('!')
                    && !id.contains(['\\', '/', ':'])
                {
                    out.push(Entry { name, target: id, kind: Kind::App });
                }
            }
        }
        if started {
            CoUninitialize();
        }
    }
}

pub fn scan_apps() -> Vec<Entry> {
    let mut found = Vec::new();
    for menu in start_menus() {
        shortcuts_in(&menu, &mut found);
    }
    const UNINSTALL: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    registered_apps(HKEY_LOCAL_MACHINE, UNINSTALL, &mut found);
    registered_apps(HKEY_CURRENT_USER, UNINSTALL, &mut found);
    packaged_apps(&mut found);
    dedupe(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, target: &str) -> Entry {
        Entry { name: name.into(), target: target.into(), kind: Kind::App }
    }

    #[test]
    fn dedupe_keeps_first_case_insensitive() {
        let out = dedupe(vec![app("Notepad", "a.lnk"), app("notepad", "b.lnk")]);
        assert_eq!(out, vec![app("Notepad", "a.lnk")]);
    }

    #[test]
    fn dedupe_prefers_lnk_over_registry() {
        let out = dedupe(vec![app("Tool", "C:\\Tool\\tool.exe"), app("Tool", "C:\\Menu\\Tool.lnk")]);
        assert_eq!(out, vec![app("Tool", "C:\\Menu\\Tool.lnk")]);
    }

    #[test]
    fn icon_exe_reads_quotes_and_index() {
        assert_eq!(icon_exe("\"C:\\Windows\\explorer.exe\",0"), Some("C:\\Windows\\explorer.exe".to_string()));
        assert_eq!(icon_exe("C:\\Windows\\explorer.exe,0"), Some("C:\\Windows\\explorer.exe".to_string()));
        assert_eq!(icon_exe("C:\\no\\such.exe"), None);
        assert_eq!(icon_exe("C:\\Windows\\notepad.ico"), None);
    }

    /// `cargo test scan_report -- --ignored --nocapture` shows what this machine's list holds.
    #[test]
    #[ignore]
    fn scan_report() {
        let apps = scan_apps();
        println!("{} apps", apps.len());
        for want in ["calculator", "notepad", "terminal", "settings", "photos", "edge", "store"] {
            let hit: Vec<&str> = apps.iter().filter(|a| a.name.to_lowercase().contains(want)).map(|a| a.name.as_str()).collect();
            println!("{want}: {hit:?}");
        }
    }

    #[test]
    fn scan_apps_lists_store_apps_on_this_machine() {
        let apps = scan_apps();
        let packaged: Vec<&Entry> = apps.iter().filter(|a| a.target.contains('!') && !a.target.contains(['\\', '/', ':'])).collect();
        assert!(!packaged.is_empty(), "packaged apps are listed by their app id");
        assert!(apps.iter().any(|a| a.name.to_lowercase().contains("calculator")), "Calculator is a packaged app");
    }

    #[test]
    fn scan_apps_finds_something_on_this_machine() {
        let apps = scan_apps();
        assert!(!apps.is_empty());
        assert!(apps.iter().all(|a| !a.target.is_empty() && !a.name.is_empty()));
    }
}
