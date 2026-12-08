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
pub const SYSTEM_SOUNDS: &str = "System sounds";

fn device() -> Option<windows::Win32::Media::Audio::IMMDevice> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        devices.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()
    }
}

pub fn master() -> Option<IAudioEndpointVolume> {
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
                SYSTEM_SOUNDS.to_string()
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
/// The overall volume (0 to 1) and whether it is muted.
pub fn master_state(m: &IAudioEndpointVolume) -> Option<(f32, bool)> {
    unsafe { Some((m.GetMasterVolumeLevelScalar().ok()?, m.GetMute().ok()?.as_bool())) }
}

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

/// A stable id for a source, so a drag keeps its app even if the list changes order.
pub fn key(source: &Source) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in source.name.to_ascii_lowercase().bytes().chain([u8::from(source.master)]) {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Puts the system first, then the music app, then the other apps by name with the system
/// sounds last, so the rows that matter survive the cap. `app` follows its source.
pub fn arrange(sources: &mut [Source], app: &mut Option<usize>) {
    let music = app.and_then(|i| sources.get(i)).map(key);
    sources.sort_by_key(|s| (!s.master, music != Some(key(s)), s.name == SYSTEM_SOUNDS, s.name.to_ascii_lowercase()));
    *app = music.and_then(|k| sources.iter().position(|s| key(s) == k));
}

/// Which source is the music app, given the media session's app id ("BitChord.exe",
/// "Chrome", "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"). Falls back to the only app making sound.
pub fn app_index(sources: &[Source], app_id: &str, playing: bool) -> Option<usize> {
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
    // The fallback only makes sense while the media session itself is playing, and never picks
    // the system sounds.
    by_name.or_else(|| {
        if !playing {
            return None;
        }
        let mut loud = sources.iter().enumerate().filter(|(_, s)| !s.master && s.active && s.name != SYSTEM_SOUNDS);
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
        assert_eq!(app_index(&list, "BitChord.exe", true), Some(2));
        assert_eq!(app_index(&list, "Chrome", false), Some(1));
        assert_eq!(app_index(&list, "bitchord", true), Some(2));
        let apple = [source(SYSTEM_NAME, true), source("AppleMusic", true), source("chrome", false)];
        assert_eq!(app_index(&apple, "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App", true), Some(1));
    }

    #[test]
    fn an_unknown_app_falls_back_to_the_only_one_making_sound() {
        let list = [source(SYSTEM_NAME, true), source("quiet", false), source("loud", true)];
        assert_eq!(app_index(&list, "Something.Else_abc!App", true), Some(2));
        // A paused media session must not be given to whatever else is making sound.
        assert_eq!(app_index(&list, "Something.Else_abc!App", false), None);
        let two = [source(SYSTEM_NAME, true), source("a", true), source("b", true)];
        assert_eq!(app_index(&two, "Something.Else_abc!App", true), None);
        assert_eq!(app_index(&[source(SYSTEM_NAME, true)], "", true), None);
        // The system sounds are never the music app.
        assert_eq!(app_index(&[source(SYSTEM_NAME, true), source(SYSTEM_SOUNDS, true)], "X.Y_abc", true), None);
    }

    #[test]
    fn short_names_do_not_match_by_accident() {
        // "io" must not match an app id just because the letters appear in it.
        let list = [source(SYSTEM_NAME, true), source("io", false)];
        assert_eq!(app_index(&list, "Audio.Studio_1234!App", false), None);
    }

    #[test]
    fn arranging_puts_the_music_app_second_and_keeps_track_of_it() {
        let mut list = vec![source("zeta", true), source(SYSTEM_SOUNDS, true), source("BitChord", true), source(SYSTEM_NAME, true), source("alpha", true)];
        let mut app = Some(2);
        arrange(&mut list, &mut app);
        let names: Vec<&str> = list.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, [SYSTEM_NAME, "BitChord", "alpha", "zeta", SYSTEM_SOUNDS]);
        assert_eq!(app, Some(1));
        let mut none = None;
        arrange(&mut list, &mut none);
        assert_eq!(none, None);
    }

    #[test]
    fn keys_follow_the_source_not_its_position() {
        let (a, b) = (source("Chrome", true), source("chrome", false));
        assert_eq!(key(&a), key(&b));
        assert_ne!(key(&a), key(&source("firefox", true)));
        assert_ne!(key(&source(SYSTEM_NAME, true)), key(&source("system", true)));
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
