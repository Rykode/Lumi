//! Putting Lumi on the computer and taking it off again, and the command line that picks what the program
//! does. The installer is Lumi itself: `Lumi-Setup.exe` is a copy of `lumi.exe` that copies itself into
//! `%LOCALAPPDATA%\Programs\Lumi`, so there is only one program to build and nothing to unpack.
//! Everything is per user: no administrator rights, only the user's own registry and folders.

use std::path::{Path, PathBuf};

use windows::{
    Win32::{
        Foundation::*,
        System::{
            Com::*,
            Diagnostics::ToolHelp::*,
            Registry::*,
            Threading::*,
        },
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, PWSTR, w},
};

use crate::update;

pub const EXE_NAME: &str = "lumi.exe";
const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Lumi";

/// What this run of the program is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// The island itself.
    Island,
    /// The installer window: install, repair, update or uninstall, as what is installed allows.
    Setup,
    /// Fetch the newest release and install it, from the island's Update button.
    Update,
    /// Remove Lumi (the installed copy hands this to a copy in the temp folder first).
    Uninstall,
}

/// `args` are the command line after the program name; `stem` is the program's file name without `.exe`.
pub fn mode_of(args: &[String], stem: &str) -> Mode {
    let has = |flag: &str| args.iter().any(|a| a.eq_ignore_ascii_case(flag));
    if has("--update") {
        Mode::Update
    } else if has("--uninstall") {
        Mode::Uninstall
    } else if has("--setup") || stem.to_ascii_lowercase().starts_with("lumi-setup") {
        // A browser may add " (1)" to the name, so the start of it is what counts.
        Mode::Setup
    } else {
        Mode::Island
    }
}

pub fn mode_from_env() -> Mode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stem = std::env::current_exe().ok().and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_default();
    mode_of(&args, &stem)
}

/// Where Lumi goes, and which registry key and shortcut belong to it. Tests point it at scratch places.
#[derive(Clone, Debug)]
pub struct Target {
    pub dir: PathBuf,
    pub key: String,
    pub shortcut: PathBuf,
    /// Whether to close running copies and move the "start with Windows" entry (not wanted in tests).
    pub live: bool,
}

impl Target {
    pub fn real() -> Self {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let roaming = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        Self { dir: local.join("Programs").join("Lumi"), key: UNINSTALL_KEY.into(), shortcut: roaming.join("Microsoft\\Windows\\Start Menu\\Programs\\Lumi.lnk"), live: true }
    }

    pub fn exe(&self) -> PathBuf {
        self.dir.join(EXE_NAME)
    }
}

/// What the installer finds already there.
#[derive(Clone, Debug, PartialEq)]
pub enum Situation {
    Fresh,
    /// The same version is installed.
    Same(String),
    /// An older version is installed: this one can update it.
    Older(String),
    /// A newer one is installed than this installer carries.
    Newer(String),
}

pub fn situation(installed: Option<&str>, mine: &str) -> Situation {
    let Some(have) = installed else { return Situation::Fresh };
    match (update::parse_version(have), update::parse_version(mine)) {
        (Some(a), Some(b)) if a < b => Situation::Older(have.to_string()),
        (Some(a), Some(b)) if a > b => Situation::Newer(have.to_string()),
        _ => Situation::Same(have.to_string()),
    }
}

/// The installed version, when the registry entry and the program both are there.
pub fn installed_version(target: &Target) -> Option<String> {
    let version = read_string(&target.key, "DisplayVersion")?;
    target.exe().is_file().then_some(version)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_string(key_path: &str, name: &str) -> Option<String> {
    unsafe {
        let path = HSTRING::from(key_path);
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &path, None, KEY_QUERY_VALUE, &mut key) != ERROR_SUCCESS {
            return None;
        }
        let name = HSTRING::from(name);
        let mut size = 0u32;
        let mut kind = REG_VALUE_TYPE(0);
        let found = RegQueryValueExW(key, &name, None, Some(&mut kind), None, Some(&mut size)) == ERROR_SUCCESS && kind == REG_SZ && size >= 2;
        let value = found
            .then(|| {
                let mut buffer = vec![0u8; size as usize];
                (RegQueryValueExW(key, &name, None, None, Some(buffer.as_mut_ptr()), Some(&mut size)) == ERROR_SUCCESS).then(|| {
                    let units: Vec<u16> = buffer[..size as usize].chunks(2).map(|c| u16::from_le_bytes([c[0], c.get(1).copied().unwrap_or(0)])).collect();
                    String::from_utf16_lossy(&units).trim_end_matches('\0').to_string()
                })
            })
            .flatten();
        let _ = RegCloseKey(key);
        value
    }
}

fn write_entries(key_path: &str, strings: &[(&str, String)], numbers: &[(&str, u32)]) -> Result<(), String> {
    unsafe {
        let path = HSTRING::from(key_path);
        let mut key = HKEY::default();
        let created = RegCreateKeyW(HKEY_CURRENT_USER, &path, &mut key);
        if created != ERROR_SUCCESS {
            return Err("could not write the registry".into());
        }
        let mut ok = true;
        for (name, value) in strings {
            let units = wide(value);
            let bytes = std::slice::from_raw_parts(units.as_ptr() as *const u8, units.len() * 2);
            ok &= RegSetValueExW(key, &HSTRING::from(*name), None, REG_SZ, Some(bytes)) == ERROR_SUCCESS;
        }
        for (name, value) in numbers {
            ok &= RegSetValueExW(key, &HSTRING::from(*name), None, REG_DWORD, Some(&value.to_le_bytes())) == ERROR_SUCCESS;
        }
        let _ = RegCloseKey(key);
        if ok { Ok(()) } else { Err("could not write the registry".into()) }
    }
}

fn delete_key(key_path: &str) {
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key_path));
    }
}

fn make_shortcut(link: &Path, exe: &Path) -> Result<(), String> {
    unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = (|| -> windows::core::Result<()> {
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            shell.SetPath(&HSTRING::from(exe.as_os_str()))?;
            if let Some(dir) = exe.parent() {
                shell.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
            }
            shell.SetDescription(w!("Lumi, a Dynamic Island for Windows"))?;
            let file: IPersistFile = windows::core::Interface::cast(&shell)?;
            if let Some(dir) = link.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            file.Save(&HSTRING::from(link.as_os_str()), true)
        })();
        if started.is_ok() {
            CoUninitialize();
        }
        result.map_err(|e| format!("could not make the shortcut: {}", e.message()))
    }
}

/// Where the program of process `pid` is, if that can be told.
fn image_path(pid: u32) -> Option<PathBuf> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(process);
        ok.then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..len as usize])))
    }
}

fn is_in(path: &Path, dir: &Path) -> bool {
    path.parent().is_some_and(|p| same_folder(p, dir))
}

/// Asks the copy of Lumi that is installed in `dir` to close, and ends it if it does not. Any other
/// `lumi.exe` (a build being developed, another program of that name) is left alone. `own` is this process.
pub fn stop_running(dir: &Path, own: u32) {
    unsafe {
        for _ in 0..30 {
            // Every island window there is, not only the first: a copy being developed may come before the
            // installed one in the list.
            let mut asked = false;
            let mut after = None;
            while let Ok(window) = FindWindowExW(None, after, w!("LumiIsland"), PCWSTR::null()) {
                after = Some(window);
                let mut pid = 0u32;
                GetWindowThreadProcessId(window, Some(&mut pid));
                if pid != own && image_path(pid).is_some_and(|p| is_in(&p, dir)) {
                    let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
                    asked = true;
                }
            }
            if !asked {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = Process32FirstW(snapshot, &mut entry).is_ok();
        while found {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            if name.eq_ignore_ascii_case(EXE_NAME)
                && entry.th32ProcessID != own
                && image_path(entry.th32ProcessID).is_some_and(|p| is_in(&p, dir))
                && let Ok(process) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, entry.th32ProcessID)
            {
                if WaitForSingleObject(process, 1500) != WAIT_OBJECT_0 {
                    let _ = TerminateProcess(process, 0);
                    let _ = WaitForSingleObject(process, 1500);
                }
                let _ = CloseHandle(process);
            }
            found = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
}

/// Copies a file over `to`, trying again for a few seconds while the old program is still letting go of it.
fn copy_over(from: &Path, to: &Path) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..40 {
        match std::fs::copy(from, to) {
            Ok(_) => return Ok(()),
            Err(e) => last = e.to_string(),
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    Err(format!("could not copy the program: {last}"))
}

/// Installs `payload` (the program to install: this very file, or a downloaded newer one) as `version`.
/// `report` gets how far along it is (0 to 1) and what it is doing.
pub fn install(target: &Target, payload: &Path, version: &str, start_with_windows: Option<bool>, report: &mut dyn FnMut(f32, &str)) -> Result<(), String> {
    report(0.05, "Closing Lumi");
    if target.live {
        stop_running(&target.dir, std::process::id());
    }
    report(0.25, "Copying the program");
    std::fs::create_dir_all(&target.dir).map_err(|e| format!("could not make the folder: {e}"))?;
    // Repairing from the installed copy itself has nothing to copy.
    if !same_file(payload, &target.exe()) {
        copy_over(payload, &target.exe())?;
    }
    report(0.7, "Registering it with Windows");
    let exe = target.exe();
    let size_kb = std::fs::metadata(&exe).map(|m| (m.len() / 1024) as u32).unwrap_or(0);
    write_entries(
        &target.key,
        &[
            ("DisplayName", "Lumi".into()),
            ("DisplayVersion", version.into()),
            ("Publisher", "Rykode".into()),
            ("InstallLocation", target.dir.display().to_string()),
            ("DisplayIcon", exe.display().to_string()),
            ("UninstallString", format!("\"{}\" --uninstall", exe.display())),
        ],
        &[("NoModify", 1), ("NoRepair", 1), ("EstimatedSize", size_kb)],
    )?;
    report(0.85, "Adding it to the Start menu");
    make_shortcut(&target.shortcut, &exe)?;
    if target.live {
        match start_with_windows {
            Some(true) => {
                crate::settings::startup::set_exe(&exe);
            }
            Some(false) => {
                crate::settings::startup::set(false);
            }
            None => {
                crate::settings::startup::repoint(&exe);
            }
        }
    }
    report(1.0, "Done");
    Ok(())
}

/// Removes the program, its shortcut, its registry entries and its folder. `delete_data` also removes what
/// Lumi keeps for the user (`%APPDATA%\Lumi`: settings, notes, pins).
pub fn uninstall(target: &Target, delete_data: bool, report: &mut dyn FnMut(f32, &str)) -> Result<(), String> {
    report(0.1, "Closing Lumi");
    if target.live {
        stop_running(&target.dir, std::process::id());
    }
    report(0.4, "Removing the program");
    let mut last = String::new();
    for _ in 0..40 {
        match std::fs::remove_dir_all(&target.dir) {
            Ok(()) => {
                last.clear();
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                last.clear();
                break;
            }
            Err(e) => last = e.to_string(),
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    if !last.is_empty() {
        // The entry in the app list stays, so that uninstalling can be tried again.
        return Err(format!("could not remove the folder: {last}"));
    }
    report(0.75, "Removing the shortcut");
    if target.live {
        crate::settings::startup::set(false);
    }
    let _ = std::fs::remove_file(&target.shortcut);
    delete_key(&target.key);
    if delete_data && target.live {
        report(0.9, "Removing your settings");
        if let Some(roaming) = std::env::var_os("APPDATA") {
            let _ = std::fs::remove_dir_all(PathBuf::from(roaming).join("Lumi"));
        }
    }
    report(1.0, "Done");
    Ok(())
}

/// Starts the installed program.
pub fn launch(target: &Target) {
    let _ = std::process::Command::new(target.exe()).current_dir(&target.dir).spawn();
}

/// Whether this program is the one in the install folder.
pub fn running_from(target: &Target) -> bool {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).is_some_and(|dir| same_folder(&dir, &target.dir))
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

fn same_folder(a: &Path, b: &Path) -> bool {
    let (a, b) = (std::fs::canonicalize(a), std::fs::canonicalize(b));
    matches!((a, b), (Ok(a), Ok(b)) if a == b)
}

/// Runs `flag` from a copy in the temp folder, so this program can be replaced or deleted meanwhile.
pub fn run_from_temp(name: &str, flag: &str) -> bool {
    match update::temp_copy_of_self(name) {
        Ok(copy) => std::process::Command::new(copy).arg(flag).spawn().is_ok(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_command_line_and_the_file_name_pick_the_mode() {
        assert_eq!(mode_of(&[], "lumi"), Mode::Island);
        assert_eq!(mode_of(&args(&["--pill"]), "lumi"), Mode::Island);
        assert_eq!(mode_of(&[], "Lumi-Setup"), Mode::Setup);
        assert_eq!(mode_of(&[], "lumi-setup (1)"), Mode::Setup);
        assert_eq!(mode_of(&args(&["--setup"]), "lumi"), Mode::Setup);
        assert_eq!(mode_of(&args(&["--update"]), "lumi-updater"), Mode::Update);
        assert_eq!(mode_of(&args(&["--UNINSTALL"]), "lumi-uninstall"), Mode::Uninstall);
    }

    #[test]
    fn what_is_installed_decides_what_the_installer_offers() {
        assert_eq!(situation(None, "1.0.0"), Situation::Fresh);
        assert_eq!(situation(Some("1.0.0"), "1.0.0"), Situation::Same("1.0.0".into()));
        assert_eq!(situation(Some("0.9.0"), "1.0.0"), Situation::Older("0.9.0".into()));
        assert_eq!(situation(Some("1.1.0"), "1.0.0"), Situation::Newer("1.1.0".into()));
        assert_eq!(situation(Some("1.10.0"), "1.9.0"), Situation::Newer("1.10.0".into()));
    }

    fn scratch(name: &str) -> Target {
        let base = std::env::temp_dir().join(format!("lumi-setup-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        Target { dir: base.join("app"), key: format!("Software\\LumiTest-{name}-{}", std::process::id()), shortcut: base.join("menu").join("Lumi.lnk"), live: false }
    }

    #[test]
    fn installing_then_repairing_then_updating_then_removing() {
        let target = scratch("cycle");
        let payload = target.dir.parent().unwrap().join("payload.exe");
        std::fs::create_dir_all(payload.parent().unwrap()).unwrap();
        std::fs::write(&payload, b"version one").unwrap();
        let mut steps = Vec::new();

        assert_eq!(installed_version(&target), None);
        install(&target, &payload, "1.0.0", None, &mut |f, _| steps.push(f)).unwrap();
        assert_eq!(installed_version(&target).as_deref(), Some("1.0.0"));
        assert_eq!(std::fs::read(target.exe()).unwrap(), b"version one");
        assert!(target.shortcut.is_file(), "the Start menu shortcut is made");
        assert!(steps.windows(2).all(|w| w[0] <= w[1]) && steps.last() == Some(&1.0), "progress only goes forward");
        assert_eq!(read_string(&target.key, "UninstallString").unwrap(), format!("\"{}\" --uninstall", target.exe().display()));

        // Repair puts the file back.
        std::fs::write(target.exe(), b"broken").unwrap();
        install(&target, &payload, "1.0.0", None, &mut |_, _| {}).unwrap();
        assert_eq!(std::fs::read(target.exe()).unwrap(), b"version one");

        std::fs::write(&payload, b"version two").unwrap();
        install(&target, &payload, "1.1.0", None, &mut |_, _| {}).unwrap();
        assert_eq!(installed_version(&target).as_deref(), Some("1.1.0"));
        assert_eq!(std::fs::read(target.exe()).unwrap(), b"version two");

        uninstall(&target, false, &mut |_, _| {}).unwrap();
        assert_eq!(installed_version(&target), None);
        assert!(!target.dir.exists() && !target.shortcut.exists());
        assert!(read_string(&target.key, "DisplayVersion").is_none());
        uninstall(&target, false, &mut |_, _| {}).unwrap();
        let _ = std::fs::remove_dir_all(target.dir.parent().unwrap());
    }

    #[test]
    fn a_registry_entry_without_the_program_is_not_an_install() {
        let target = scratch("ghost");
        write_entries(&target.key, &[("DisplayVersion", "1.0.0".into())], &[]).unwrap();
        assert_eq!(installed_version(&target), None);
        delete_key(&target.key);
    }
}
