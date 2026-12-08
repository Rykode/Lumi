//! Per-app volume: the audio sessions Windows keeps for the default output device.

use windows::{
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{
            AudioSessionStateExpired, Endpoints::IAudioEndpointVolume, IAudioSessionControl2, IAudioSessionManager2,
            IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender,
        },
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance},
            Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        },
    },
    core::*,
};

/// One thing that makes sound: the system as a whole, or an app (all of its streams together).
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub name: String,
    /// 0.0 to 1.0
    pub volume: f32,
    pub muted: bool,
    /// Playing sound right now.
    pub active: bool,
    /// The overall system volume rather than an app.
    pub master: bool,
}

pub const SYSTEM_NAME: &str = "System";

fn device() -> Option<windows::Win32::Media::Audio::IMMDevice> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        devices.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()
    }
}

fn master() -> Option<IAudioEndpointVolume> {
    unsafe { device()?.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok() }
}

/// "chrome" for `C:\Program Files\Google\Chrome\Application\chrome.exe`.
fn exe_name(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(process);
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let file = path.rsplit(['\\', '/']).next()?;
        ok.then(|| file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file).to_string())
    }
}

/// Calls `f` with each live audio session's name and volume control.
fn each_session(mut f: impl FnMut(String, &ISimpleAudioVolume, bool)) {
    unsafe {
        let Some(manager) = device().and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).ok()) else {
            return;
        };
        let Ok(sessions) = manager.GetSessionEnumerator() else {
            return;
        };
        for i in 0..sessions.GetCount().unwrap_or(0) {
            let Ok(control) = sessions.GetSession(i) else {
                continue;
            };
            let Ok(state) = control.GetState() else {
                continue;
            };
            let (Ok(details), Ok(volume)) = (control.cast::<IAudioSessionControl2>(), control.cast::<ISimpleAudioVolume>()) else {
                continue;
            };
            if state == AudioSessionStateExpired {
                continue;
            }
            // S_OK means yes; S_FALSE (1) means no, and `is_ok` would count that as success too.
            let name = if details.IsSystemSoundsSession().0 == 0 {
                "System sounds".to_string()
            } else {
                match details.GetProcessId().ok().and_then(exe_name) {
                    Some(name) => name,
                    None => continue,
                }
            };
            f(name, &volume, state.0 == 1);
        }
    }
}

/// The system volume first, then each app that has an audio session, loudest stream per app.
pub fn read_sources() -> Vec<Source> {
    let mut out = Vec::new();
    if let Some(m) = master() {
        let (volume, muted) = unsafe { (m.GetMasterVolumeLevelScalar().unwrap_or(0.0), m.GetMute().is_ok_and(|b| b.as_bool())) };
        out.push(Source { name: SYSTEM_NAME.into(), volume, muted, active: true, master: true });
    }
    each_session(|name, volume, active| {
        let (level, muted) = unsafe { (volume.GetMasterVolume().unwrap_or(0.0), volume.GetMute().is_ok_and(|b| b.as_bool())) };
        match out.iter_mut().find(|s| !s.master && s.name.eq_ignore_ascii_case(&name)) {
            Some(existing) => {
                existing.volume = existing.volume.max(level);
                existing.muted &= muted;
                existing.active |= active;
            }
            None => out.push(Source { name, volume: level, muted, active, master: false }),
        }
    });
    out
}

/// Sets the volume of the system or of every stream of the app called `name`.
pub fn set_volume(name: &str, master_volume: bool, level: f32) {
    let level = level.clamp(0.0, 1.0);
    if master_volume {
        if let Some(m) = master() {
            unsafe {
                let _ = m.SetMasterVolumeLevelScalar(level, std::ptr::null());
                if level > 0.0 {
                    let _ = m.SetMute(false, std::ptr::null());
                }
            }
        }
        return;
    }
    each_session(|session, volume, _| {
        if session.eq_ignore_ascii_case(name) {
            unsafe {
                let _ = volume.SetMasterVolume(level, std::ptr::null());
                // Raising a muted app by hand means it should be heard.
                if level > 0.0 {
                    let _ = volume.SetMute(false, std::ptr::null());
                }
            }
        }
    });
}

/// Which source is the music app, given the media session's app id ("BitChord.exe",
/// "Chrome", "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"). Falls back to the only app making sound.
pub fn app_index(sources: &[Source], app_id: &str) -> Option<usize> {
    let id = app_id.to_ascii_lowercase();
    let id = id.split('!').next().unwrap_or("");
    let id = id.strip_suffix(".exe").unwrap_or(id);
    let pieces: Vec<&str> = id.split(['.', '_', ' ']).filter(|p| p.len() >= 4).collect();
    let by_name = sources.iter().position(|s| {
        let exe = s.name.to_ascii_lowercase();
        !s.master
            && exe.len() >= 3
            && (id == exe || pieces.iter().any(|p| *p == exe || (exe.len() >= 4 && (p.contains(&exe) || exe.contains(p)))))
    });
    by_name.or_else(|| {
        let mut loud = sources.iter().enumerate().filter(|(_, s)| !s.master && s.active);
        match (loud.next(), loud.next()) {
            (Some((i, _)), None) => Some(i),
            _ => None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(name: &str, active: bool) -> Source {
        Source { name: name.into(), volume: 0.5, muted: false, active, master: name == SYSTEM_NAME }
    }

    #[test]
    fn the_music_app_is_found_by_its_app_id() {
        let list = [source(SYSTEM_NAME, true), source("chrome", true), source("BitChord", true), source("Discord", false)];
        assert_eq!(app_index(&list, "BitChord.exe"), Some(2));
        assert_eq!(app_index(&list, "Chrome"), Some(1));
        assert_eq!(app_index(&list, "bitchord"), Some(2));
        let apple = [source(SYSTEM_NAME, true), source("AppleMusic", true), source("chrome", false)];
        assert_eq!(app_index(&apple, "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"), Some(1));
    }

    #[test]
    fn an_unknown_app_falls_back_to_the_only_one_making_sound() {
        let list = [source(SYSTEM_NAME, true), source("quiet", false), source("loud", true)];
        assert_eq!(app_index(&list, "Something.Else_abc!App"), Some(2));
        let two = [source(SYSTEM_NAME, true), source("a", true), source("b", true)];
        assert_eq!(app_index(&two, "Something.Else_abc!App"), None);
        assert_eq!(app_index(&[source(SYSTEM_NAME, true)], ""), None);
    }

    #[test]
    fn short_names_do_not_match_by_accident() {
        // "io" must not match an app id just because the letters appear in it.
        let list = [source(SYSTEM_NAME, true), source("io", false)];
        assert_eq!(app_index(&list, "Audio.Studio_1234!App"), None);
    }

    /// Lists the audio sources on this PC (read only): `cargo test list_sources -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn list_sources() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED).ok() };
        for s in read_sources() {
            println!("{:<16} {:>3.0}% muted={} active={} master={}", s.name, s.volume * 100.0, s.muted, s.active, s.master);
        }
    }
}
