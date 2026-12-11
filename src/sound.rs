//! The sound Lumi may play for a notification: nothing (the default), one of Windows' own notification sounds
//! or a .wav or .mp3 file of the user's.

use std::cell::RefCell;
use std::path::PathBuf;

use windows::Win32::Foundation::HWND;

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

thread_local! {
    static CURRENT: RefCell<Option<Sound>> = const { RefCell::new(None) };
}

fn file() -> Option<PathBuf> {
    Some(std::path::Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("notice_sound.txt"))
}

/// The sound chosen in Settings, kept in `%APPDATA%` (off until one is chosen). Tests keep it in memory.
pub fn current() -> Sound {
    CURRENT.with(|c| {
        c.borrow_mut()
            .get_or_insert_with(|| {
                if cfg!(test) {
                    return Sound::Off;
                }
                file().and_then(|f| std::fs::read_to_string(f).ok()).map_or(Sound::Off, |t| Sound::parse(t.trim_start_matches('\u{feff}')))
            })
            .clone()
    })
}

pub fn set(sound: Sound) {
    if !cfg!(test)
        && let Some(path) = file()
    {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, sound.to_text());
    }
    CURRENT.with(|c| *c.borrow_mut() = Some(sound));
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Sound(Sound),
    Browse,
}

pub struct PickerRow {
    pub label: String,
    pub checked: bool,
    /// What a click does; none for a note or a rule.
    pub choice: Option<Pick>,
}

/// The rows of the list that opens from Settings: the Do Not Disturb note, then the choices.
pub fn picker_rows(now: &Sound) -> Vec<PickerRow> {
    let row = |label: &str, checked: bool, choice: Option<Pick>| PickerRow { label: label.to_string(), checked, choice };
    let mut rows = vec![row("Windows plays its own sound too.", false, None), row("To hear only Lumi's, turn on Do Not Disturb.", false, None), row("", false, None)];
    rows.push(row("Off", *now == Sound::Off, Some(Pick::Sound(Sound::Off))));
    for (label, alias) in WINDOWS {
        rows.push(row(label, *now == Sound::Windows(alias), Some(Pick::Sound(Sound::Windows(alias)))));
    }
    rows.push(row("", false, None));
    let own = matches!(now, Sound::File(_));
    rows.push(row(&if own { format!("Choose another file… ({})", now.label()) } else { "Choose a file…".to_string() }, own, Some(Pick::Browse)));
    rows
}

/// Opens the list of sounds; a pick is kept and played once so it can be heard. Whether something changed.
pub fn choose(owner: HWND) -> bool {
    use crate::picker::{self, Item, Mark};
    let now = current();
    let rows = picker_rows(&now);
    let items: Vec<Item> = rows
        .iter()
        .map(|r| match (&r.choice, r.label.is_empty()) {
            (_, true) => Item::rule(),
            (None, false) => Item::new(r.label.clone(), Mark::None, false),
            (Some(Pick::Browse), _) => Item::new(r.label.clone(), if r.checked { Mark::Check } else { Mark::Plus }, true),
            (Some(_), _) => Item::new(r.label.clone(), if r.checked { Mark::Check } else { Mark::None }, true),
        })
        .collect();
    let Some(at) = picker::choose("Notification sound", items) else {
        return false;
    };
    let sound = match rows.get(at).and_then(|r| r.choice.clone()) {
        Some(Pick::Sound(sound)) => sound,
        Some(Pick::Browse) => match browse(owner) {
            Some(path) => Sound::File(path),
            None => return false,
        },
        None => return false,
    };
    set(sound.clone());
    play(&sound);
    true
}

/// Asks for a .wav or .mp3 file.
fn browse(owner: HWND) -> Option<PathBuf> {
    use windows::{
        Win32::{
            System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
            UI::Shell::{Common::COMDLG_FILTERSPEC, FOS_FILEMUSTEXIST, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH},
        },
        core::w,
    };
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Sound files (.wav, .mp3)"), pszSpec: w!("*.wav;*.mp3") }]).ok()?;
        dialog.SetOptions(dialog.GetOptions().ok()? | FOS_FILEMUSTEXIST).ok()?;
        dialog.Show(Some(owner)).ok()?;
        let name = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(name.0 as *const _));
        path
    }
}

/// The sound file Windows ships for a notification alias, in its Media folder. Playing the file is certain; an
/// alias plays only if the user's sound scheme has a sound for it.
fn windows_file(alias: &str) -> Option<PathBuf> {
    let name = match alias {
        "Notification.Default" => "Windows Notify System Generic.wav",
        "Notification.Mail" => "Windows Notify Email.wav",
        "Notification.SMS" => "Windows Notify Messaging.wav",
        "Notification.Reminder" => "Windows Notify Calendar.wav",
        "Notification.IM" => "Windows Notify.wav",
        _ => return None,
    };
    Some(std::path::Path::new(&std::env::var_os("SystemRoot")?).join("Media").join(name))
}

/// Plays an .mp3 (or similar) through the system's media control interface, without waiting. A new sound
/// stops the one before it.
fn play_media(path: &std::path::Path) {
    use windows::{Win32::Media::Multimedia::mciSendStringW, core::HSTRING};
    let send = |command: String| unsafe {
        let _ = mciSendStringW(&HSTRING::from(command), None, None);
    };
    send("close lumisound".to_string());
    send(format!("open \"{}\" type mpegvideo alias lumisound", path.display()));
    send("play lumisound".to_string());
}

fn is_wav(path: &std::path::Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav"))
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
        Sound::Windows(alias) => match windows_file(alias).filter(|f| f.is_file()) {
            Some(file) => (HSTRING::from(file.as_os_str()), SND_FILENAME | SND_ASYNC | SND_NODEFAULT),
            None => (HSTRING::from(*alias), SND_ALIAS | SND_ASYNC | SND_NODEFAULT),
        },
        Sound::File(path) if path.is_file() && !is_wav(path) => return play_media(path),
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
    fn each_windows_sound_is_a_different_file_that_is_really_there() {
        let mut seen = Vec::new();
        for (label, alias) in WINDOWS {
            let file = windows_file(alias).unwrap_or_else(|| panic!("{label} has no file"));
            assert!(file.is_file(), "{label}: {}", file.display());
            assert!(!seen.contains(&file), "{label} repeats another sound");
            seen.push(file);
        }
        assert!(windows_file("Notification.Nope").is_none());
    }

    #[test]
    fn a_fresh_install_is_silent_and_a_choice_is_remembered() {
        assert_eq!(current(), Sound::Off, "off by default");
        set(Sound::Windows("Notification.Mail"));
        assert_eq!(current(), Sound::Windows("Notification.Mail"));
        set(Sound::Off);
        assert_eq!(current(), Sound::Off);
    }

    #[test]
    fn the_picker_rows_line_up_with_what_they_choose() {
        let rows = picker_rows(&Sound::Windows("Notification.Mail"));
        assert_eq!(rows.iter().filter(|r| r.checked).count(), 1, "one is ticked");
        let mail = rows.iter().find(|r| r.label == "Mail").unwrap();
        assert!(mail.checked && mail.choice == Some(Pick::Sound(Sound::Windows("Notification.Mail"))));
        assert!(rows.iter().any(|r| r.choice == Some(Pick::Browse)), "there is a way to choose a file");
        assert!(rows.iter().filter(|r| r.choice.is_none() && !r.label.is_empty()).count() >= 2, "the Do Not Disturb note is there, not clickable");
    }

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
    fn only_wav_files_go_through_the_wave_player() {
        assert!(is_wav(std::path::Path::new(r"C:\a\Ping.WAV")));
        assert!(!is_wav(std::path::Path::new(r"C:\a\ping.mp3")));
        assert!(!is_wav(std::path::Path::new(r"C:\a\ping")));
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
        play(&Sound::File(PathBuf::from(r"C:\no\such\ping.mp3")));
    }
}
