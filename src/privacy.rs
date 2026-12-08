//! Which apps are using the microphone, the camera or the location right now. Windows records
//! this under the capability access manager: each app has a start and a stop time, and an app
//! whose last start is newer than its last stop is in use.

use windows::{
    Win32::{Foundation::*, System::Registry::*},
    core::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sensor {
    Microphone,
    Camera,
    Location,
}

impl Sensor {
    pub const ALL: [Sensor; 3] = [Sensor::Microphone, Sensor::Camera, Sensor::Location];

    fn key(self) -> &'static str {
        match self {
            Sensor::Microphone => "microphone",
            Sensor::Camera => "webcam",
            Sensor::Location => "location",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Sensor::Microphone => "Microphone",
            Sensor::Camera => "Camera",
            Sensor::Location => "Location",
        }
    }
}

/// The app using each sensor, if any.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Usage {
    pub apps: [Option<String>; 3],
}

impl Usage {
    pub fn app(&self, sensor: Sensor) -> Option<&str> {
        self.apps[sensor as usize].as_deref()
    }

    /// The sensors in use, in a fixed order.
    pub fn active(&self) -> Vec<Sensor> {
        Sensor::ALL.into_iter().filter(|&s| self.app(s).is_some()).collect()
    }
}

const STORE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore";

/// Reads all three sensors.
pub fn read() -> Usage {
    read_at(HKEY_CURRENT_USER, STORE)
}

fn read_at(root: HKEY, store: &str) -> Usage {
    let mut usage = Usage::default();
    for sensor in Sensor::ALL {
        usage.apps[sensor as usize] = scan(root, &format!("{store}\\{}", sensor.key()));
    }
    usage
}

/// An app is in use when it started after it last stopped (a running app has a stop time of 0).
fn in_use(start: u64, stop: u64) -> bool {
    start > stop
}

/// "chrome" for `C:#Program Files#Google#Chrome#Application#chrome.exe`, "WindowsCamera" for
/// `Microsoft.WindowsCamera_8wekyb3d8bbwe`.
fn app_name(key: &str) -> String {
    if key.contains('#') {
        let file = key.rsplit('#').next().unwrap_or(key);
        return file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file).to_string();
    }
    let package = key.split('_').next().unwrap_or(key);
    package.rsplit('.').next().unwrap_or(package).to_string()
}

fn open(root: HKEY, path: &str) -> Option<HKEY> {
    let mut key = HKEY::default();
    let path = HSTRING::from(path);
    (unsafe { RegOpenKeyExW(root, &path, None, KEY_READ, &mut key) } == ERROR_SUCCESS).then_some(key)
}

fn subkeys(key: HKEY) -> Vec<String> {
    let mut names = Vec::new();
    for index in 0.. {
        let mut buffer = [0u16; 512];
        let mut len = buffer.len() as u32;
        let result = unsafe { RegEnumKeyExW(key, index, Some(PWSTR(buffer.as_mut_ptr())), &mut len, None, None, None, None) };
        if result != ERROR_SUCCESS {
            break;
        }
        names.push(String::from_utf16_lossy(&buffer[..len as usize]));
    }
    names
}

fn qword(key: HKEY, name: PCWSTR) -> Option<u64> {
    let mut value = 0u64;
    let mut len = size_of::<u64>() as u32;
    let result = unsafe { RegQueryValueExW(key, name, None, None, Some(&mut value as *mut u64 as *mut u8), Some(&mut len)) };
    (result == ERROR_SUCCESS).then_some(value)
}

/// The app in use under `path`: its packaged apps, and the plain programs under `NonPackaged`.
fn scan(root: HKEY, path: &str) -> Option<String> {
    let key = open(root, path)?;
    let mut found = None;
    for name in subkeys(key) {
        let child = format!("{path}\\{name}");
        if name == "NonPackaged" {
            found = found.or_else(|| scan(root, &child));
        } else if let Some(app) = open(root, &child) {
            let start = qword(app, w!("LastUsedTimeStart")).unwrap_or(0);
            let stop = qword(app, w!("LastUsedTimeStop")).unwrap_or(0);
            unsafe {
                let _ = RegCloseKey(app);
            }
            if in_use(start, stop) {
                found = found.or_else(|| Some(app_name(&name)));
            }
        }
    }
    unsafe {
        let _ = RegCloseKey(key);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_in_use_from_its_start_until_its_stop() {
        assert!(in_use(100, 0), "running: no stop time yet");
        assert!(in_use(200, 100), "started again after stopping");
        assert!(!in_use(100, 200));
        assert!(!in_use(0, 0), "never used");
    }

    #[test]
    fn apps_are_named_from_their_registry_keys() {
        assert_eq!(app_name("C:#Program Files#Google#Chrome#Application#chrome.exe"), "chrome");
        assert_eq!(app_name("Microsoft.WindowsCamera_8wekyb3d8bbwe"), "WindowsCamera");
        assert_eq!(app_name("5319275A.WhatsAppDesktop_cv1g1gvanyjgm"), "WhatsAppDesktop");
        assert_eq!(app_name("Zoom"), "Zoom");
    }

    fn set_qword(key: HKEY, name: PCWSTR, value: u64) {
        let bytes = value.to_le_bytes();
        unsafe {
            assert_eq!(RegSetValueExW(key, name, None, REG_QWORD, Some(&bytes)), ERROR_SUCCESS);
        }
    }

    fn make_app(root: &str, name: &str, start: u64, stop: u64) {
        let path = HSTRING::from(format!("{root}\\{name}"));
        let mut key = HKEY::default();
        unsafe {
            assert_eq!(RegCreateKeyW(HKEY_CURRENT_USER, &path, &mut key), ERROR_SUCCESS);
        }
        set_qword(key, w!("LastUsedTimeStart"), start);
        set_qword(key, w!("LastUsedTimeStop"), stop);
        unsafe {
            let _ = RegCloseKey(key);
        }
    }

    /// Builds a copy of the store under a scratch key, so the real one is never touched.
    #[test]
    fn the_store_is_read_for_every_sensor_and_for_plain_programs() {
        let root = format!("Software\\LumiPrivacyTest{}", std::process::id());
        let mic = format!("{root}\\microphone");
        make_app(&mic, "Microsoft.WindowsCamera_8wekyb3d8bbwe", 50, 60);
        make_app(&format!("{mic}\\NonPackaged"), "C:#Tools#recorder.exe", 300, 0);
        make_app(&format!("{root}\\webcam"), "Contoso.Meet_abc", 10, 20);
        make_app(&format!("{root}\\location"), "Contoso.Maps_abc", 400, 0);

        let usage = read_at(HKEY_CURRENT_USER, &root);
        assert_eq!(usage.app(Sensor::Microphone), Some("recorder"), "a plain program under NonPackaged");
        assert_eq!(usage.app(Sensor::Camera), None, "stopped");
        assert_eq!(usage.app(Sensor::Location), Some("Maps"));
        assert_eq!(usage.active(), [Sensor::Microphone, Sensor::Location]);

        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(root));
        }
    }

    /// What this PC reports right now: `cargo test live_privacy -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_privacy() {
        println!("{:?}", read());
    }
}
