//! The sound Lumi may play for a notification: nothing (the default), one of Windows' own notification sounds
//! or a .wav file of the user's.

use std::path::PathBuf;

pub const WINDOWS: [(&str, &str); 5] = [
    ("Default", "Notification.Default"),
    ("Mail", "Notification.Mail"),
    ("Message", "Notification.SMS"),
    ("Reminder", "Notification.Reminder"),
    ("Chat", "Notification.IM"),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Sound {
    Off,
    Windows(&'static str),
    File(PathBuf),
}

impl Sound {
    /// The saved text: `off`, `win:<alias>` or `file:<path>`. Anything else reads as off.
    pub fn parse(text: &str) -> Sound {
        let text = text.trim();
        if let Some(alias) = text.strip_prefix("win:") {
            return WINDOWS.iter().find(|(_, a)| *a == alias).map_or(Sound::Off, |(_, a)| Sound::Windows(a));
        }
        match text.strip_prefix("file:") {
            Some(path) if !path.is_empty() => Sound::File(PathBuf::from(path)),
            _ => Sound::Off,
        }
    }

    pub fn to_text(&self) -> String {
        match self {
            Sound::Off => "off".to_string(),
            Sound::Windows(alias) => format!("win:{alias}"),
            Sound::File(path) => format!("file:{}", path.display()),
        }
    }

    /// What the settings button says.
    pub fn label(&self) -> String {
        match self {
            Sound::Off => "Off".to_string(),
            Sound::Windows(alias) => WINDOWS.iter().find(|(_, a)| a == alias).map_or("Windows", |(l, _)| l).to_string(),
            Sound::File(path) => path.file_name().map_or_else(|| "File".to_string(), |n| n.to_string_lossy().into_owned()),
        }
    }
}

/// Plays it without waiting. A missing or unreadable file makes no sound at all (not the system beep).
pub fn play(sound: &Sound) {
    use windows::{
        Win32::{
            Foundation::HMODULE,
            Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_FILENAME, SND_NODEFAULT},
        },
        core::HSTRING,
    };
    let (name, flags) = match sound {
        Sound::Off => return,
        Sound::Windows(alias) => (HSTRING::from(*alias), SND_ALIAS | SND_ASYNC | SND_NODEFAULT),
        Sound::File(path) if path.is_file() => (HSTRING::from(path.as_os_str()), SND_FILENAME | SND_ASYNC | SND_NODEFAULT),
        Sound::File(_) => return,
    };
    unsafe {
        let _ = PlaySoundW(&name, None::<HMODULE>, flags);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_survives_a_save() {
        let file = PathBuf::from("C:\\Users\\a\\Sounds\\ping.wav");
        for sound in [Sound::Off, Sound::Windows("Notification.Mail"), Sound::File(file)] {
            assert_eq!(Sound::parse(&sound.to_text()), sound);
        }
    }

    #[test]
    fn what_cannot_be_read_is_off() {
        for text in ["", "nonsense", "win:Notification.Nope", "file:", "win:", "off "] {
            assert_eq!(Sound::parse(text), Sound::Off, "{text:?}");
        }
        assert_eq!(Sound::parse("  off  "), Sound::Off);
    }

    #[test]
    fn a_path_with_a_colon_is_kept_whole() {
        let sound = Sound::parse("file:C:\\Sounds\\a:b.wav");
        assert_eq!(sound, Sound::File(PathBuf::from("C:\\Sounds\\a:b.wav")));
    }

    #[test]
    fn labels_read_like_the_choices() {
        assert_eq!(Sound::Off.label(), "Off");
        assert_eq!(Sound::Windows("Notification.Reminder").label(), "Reminder");
        assert_eq!(Sound::File(PathBuf::from("C:\\Sounds\\ping.wav")).label(), "ping.wav");
    }

    #[test]
    fn playing_nothing_or_a_missing_file_is_silent_and_safe() {
        play(&Sound::Off);
        play(&Sound::File(PathBuf::from("C:\\no\\such\\ping.wav")));
        play(&Sound::File(PathBuf::new()));
    }
}
