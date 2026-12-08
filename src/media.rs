use std::ffi::c_void;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::{
    Foundation::TypedEventHandler,
    Media::{Control::*, MediaPlaybackAutoRepeatMode},
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::Imaging::*,
        Media::Audio::{Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender},
        System::{
            Com::{CLSCTX_ALL, CLSCTX_INPROC_SERVER, CoCreateInstance},
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
        },
        UI::WindowsAndMessaging::{PostMessageW, WM_APP},
    },
    core::*,
};

/// Posted to the window when what is playing changes.
pub const WM_MEDIA: u32 = WM_APP + 2;

const ART_SIZE: u32 = 96;

/// Cover art as premultiplied BGRA, `ART_SIZE` pixels square. `id` changes with the picture.
#[derive(Debug)]
pub struct Art {
    pub id: u64,
    pub size: u32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Debug, Default)]
pub struct Media {
    /// False when no app is publishing a media session.
    pub active: bool,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// Where the track was `read_at`, and how long it is.
    pub position_ms: u64,
    pub duration_ms: u64,
    pub can_previous: bool,
    pub can_next: bool,
    pub can_toggle: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub can_shuffle: bool,
    pub can_repeat: bool,
    pub can_seek: bool,
    /// The system volume (0.0 to 1.0) and whether it is muted; read even when nothing is playing.
    pub volume: f32,
    pub muted: bool,
    pub art: Option<Arc<Art>>,
    pub read_at: Option<Instant>,
}

impl Media {
    /// The playback position now, moving on from the last reading while playing.
    pub fn position_now(&self) -> u64 {
        let ahead = match (self.playing, self.read_at) {
            (true, Some(at)) => at.elapsed().as_millis() as u64,
            _ => 0,
        };
        let now = self.position_ms + ahead;
        if self.duration_ms > 0 { now.min(self.duration_ms) } else { now }
    }

    /// 0.0 to 1.0, or None when the length is unknown.
    pub fn progress(&self) -> Option<f32> {
        (self.duration_ms > 0).then(|| (self.position_now() as f32 / self.duration_ms as f32).clamp(0.0, 1.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Previous,
    PlayPause,
    Next,
    Shuffle,
    /// Cycles off, all, one.
    Repeat,
    SeekMs(u64),
    /// Moves the position by this many milliseconds.
    SkipMs(i64),
    /// The system volume, 0.0 to 1.0.
    Volume(f32),
    Mute,
}

/// "3:07", or "1:02:03" for long tracks.
pub fn clock_text(ms: u64) -> String {
    let secs = ms / 1000;
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

static LATEST: Mutex<Option<Media>> = Mutex::new(None);
static TX: OnceLock<Sender<Msg>> = OnceLock::new();

pub fn current() -> Media {
    LATEST.lock().ok().and_then(|m| m.clone()).unwrap_or_default()
}

/// Which buttons the playing app accepts: previous, play/pause, next.
static ENABLED: AtomicU16 = AtomicU16::new(0);

fn publish_controls(media: &Media) {
    let on = |allowed: bool| u16::from(media.active && allowed);
    let bits = on(media.can_previous)
        | on(media.can_toggle) << 1
        | on(media.can_next) << 2
        | on(media.can_shuffle) << 3
        | on(media.can_repeat) << 4
        | on(media.can_seek) << 5;
    ENABLED.store(bits, Ordering::Relaxed);
}

pub fn enabled(command: Command) -> bool {
    let bit = match command {
        Command::Previous => 0,
        Command::PlayPause => 1,
        Command::Next => 2,
        Command::Shuffle => 3,
        Command::Repeat => 4,
        Command::SeekMs(_) | Command::SkipMs(_) => 5,
        // The system volume does not need a player.
        Command::Volume(_) | Command::Mute => return true,
    };
    ENABLED.load(Ordering::Relaxed) >> bit & 1 == 1
}

/// Asks the worker to read again, for things that change without an event (the volume).
pub fn poll() {
    if let Some(tx) = TX.get() {
        let _ = tx.send(Msg::Changed);
    }
}

/// Sends a button press to the app that is playing.
pub fn send(command: Command) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(Msg::Command(command));
    }
}

enum Msg {
    Changed,
    Command(Command),
}

/// The picture decoded for the last track (title, artist, album). A missing picture is never
/// remembered: many players send the cover a moment after the title.
type ArtCache = Option<((String, String, String), Arc<Art>)>;

struct Attached {
    session: GlobalSystemMediaTransportControlsSession,
    tokens: [i64; 3],
}

impl Attached {
    fn detach(&self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
    }
}

fn text(h: HSTRING) -> String {
    String::from_utf16_lossy(&h)
}

pub fn start(hwnd: HWND) {
    let target = hwnd.0 as isize;
    let (tx, rx) = mpsc::channel();
    let _ = TX.set(tx.clone());
    let notify = move || unsafe {
        let _ = PostMessageW(Some(HWND(target as *mut c_void)), WM_MEDIA, WPARAM(0), LPARAM(0));
    };

    // Every WinRT object stays on this thread; event handlers only send into the channel.
    std::thread::spawn(move || {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let Ok(manager) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|op| op.join()) else {
            return;
        };
        let changed = |tx: &Sender<Msg>| {
            let tx = tx.clone();
            move || {
                let _ = tx.send(Msg::Changed);
            }
        };
        let ping = changed(&tx);
        let _ = manager.CurrentSessionChanged(&TypedEventHandler::<_, CurrentSessionChangedEventArgs>::new({
            let ping = ping.clone();
            move |_, _| {
                ping();
                Ok(())
            }
        }));
        let _ = manager.SessionsChanged(&TypedEventHandler::<_, SessionsChangedEventArgs>::new(move |_, _| {
            ping();
            Ok(())
        }));

        let mut attached: Option<Attached> = None;
        let mut art_cache: ArtCache = None;
        let mut art_id = 0u64;
        let mut misses = 0u32;
        loop {
            let session = manager.GetCurrentSession().ok();
            // The same app can hand over to another session (a second tab, a restart), so compare sessions.
            if attached.as_ref().map(|a| &a.session) != session.as_ref() {
                if let Some(old) = attached.take() {
                    old.detach();
                }
                attached = session.and_then(|session| attach(session, &tx));
            }

            let mut media = match &attached {
                Some(a) => read(&a.session, &mut art_cache, &mut art_id).unwrap_or_default(),
                None => Media::default(),
            };
            (media.volume, media.muted) = read_volume();
            // A cover that has not arrived yet is looked for again for a few seconds.
            misses = if media.active && media.art.is_none() { misses + 1 } else { 0 };
            publish_controls(&media);
            if let Ok(mut latest) = LATEST.lock() {
                *latest = Some(media);
            }
            notify();

            let next = if misses > 0 && misses <= 6 {
                rx.recv_timeout(Duration::from_millis(1500))
            } else {
                rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
            };
            match next {
                Ok(Msg::Command(command)) => perform(attached.as_ref(), command),
                Ok(Msg::Changed) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            // Players fire several events at once; handle them in one pass.
            std::thread::sleep(Duration::from_millis(40));
            while let Ok(msg) = rx.try_recv() {
                if let Msg::Command(command) = msg {
                    perform(attached.as_ref(), command);
                }
            }
        }
    });
}

fn attach(session: GlobalSystemMediaTransportControlsSession, tx: &Sender<Msg>) -> Option<Attached> {
    let ping = |tx: &Sender<Msg>| {
        let tx = tx.clone();
        move || {
            let _ = tx.send(Msg::Changed);
        }
    };
    let (a, b, c) = (ping(tx), ping(tx), ping(tx));
    let tokens = [
        session
            .MediaPropertiesChanged(&TypedEventHandler::<_, MediaPropertiesChangedEventArgs>::new(move |_, _| {
                a();
                Ok(())
            }))
            .ok()?,
        session
            .PlaybackInfoChanged(&TypedEventHandler::<_, PlaybackInfoChangedEventArgs>::new(move |_, _| {
                b();
                Ok(())
            }))
            .ok()?,
        session
            .TimelinePropertiesChanged(&TypedEventHandler::<_, TimelinePropertiesChangedEventArgs>::new(move |_, _| {
                c();
                Ok(())
            }))
            .ok()?,
    ];
    Some(Attached { session, tokens })
}

fn perform(attached: Option<&Attached>, command: Command) {
    match command {
        Command::Volume(level) => set_volume(level),
        Command::Mute => toggle_mute(),
        other => {
            if let Some(a) = attached {
                let _ = run(&a.session, other);
            }
        }
    }
}

fn run(session: &GlobalSystemMediaTransportControlsSession, command: Command) -> Result<bool> {
    match command {
        Command::Previous => session.TrySkipPreviousAsync()?.join(),
        Command::PlayPause => session.TryTogglePlayPauseAsync()?.join(),
        Command::Next => session.TrySkipNextAsync()?.join(),
        Command::Shuffle => {
            let on = session.GetPlaybackInfo()?.IsShuffleActive().and_then(|r| r.Value()).unwrap_or(false);
            session.TryChangeShuffleActiveAsync(!on)?.join()
        }
        Command::Repeat => {
            let now = session.GetPlaybackInfo()?.AutoRepeatMode().and_then(|r| r.Value()).unwrap_or(MediaPlaybackAutoRepeatMode::None);
            let next = if now == MediaPlaybackAutoRepeatMode::None {
                MediaPlaybackAutoRepeatMode::List
            } else if now == MediaPlaybackAutoRepeatMode::List {
                MediaPlaybackAutoRepeatMode::Track
            } else {
                MediaPlaybackAutoRepeatMode::None
            };
            session.TryChangeAutoRepeatModeAsync(next)?.join()
        }
        Command::SeekMs(ms) => seek(session, ms),
        Command::SkipMs(delta) => {
            let now = current();
            seek(session, now.position_now().saturating_add_signed(delta).min(now.duration_ms))
        }
        Command::Volume(_) | Command::Mute => Ok(false),
    }
}

fn seek(session: &GlobalSystemMediaTransportControlsSession, ms: u64) -> Result<bool> {
    let start = session.GetTimelineProperties()?.StartTime()?.duration;
    session.TryChangePlaybackPositionAsync(start + ms as i64 * 10_000)?.join()
}

fn endpoint() -> Option<IAudioEndpointVolume> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        devices.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

fn read_volume() -> (f32, bool) {
    let Some(volume) = endpoint() else {
        return (0.0, false);
    };
    unsafe { (volume.GetMasterVolumeLevelScalar().unwrap_or(0.0), volume.GetMute().is_ok_and(|m| m.as_bool())) }
}

fn set_volume(level: f32) {
    if let Some(volume) = endpoint() {
        unsafe {
            let _ = volume.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null());
            // Dragging the slider up from a muted state means the user wants to hear it.
            if level > 0.0 {
                let _ = volume.SetMute(false, std::ptr::null());
            }
        }
    }
}

fn toggle_mute() {
    if let Some(volume) = endpoint() {
        unsafe {
            let muted = volume.GetMute().is_ok_and(|m| m.as_bool());
            let _ = volume.SetMute(!muted, std::ptr::null());
        }
    }
}

/// 100 ns ticks between 1601 and 1970, which is where Windows media timestamps start.
const EPOCH_GAP_TICKS: i64 = 116_444_736_000_000_000;

/// How far to move a reported position on. A gap longer than the track means the player's
/// timestamp is wrong (or zero), so it is ignored.
fn catch_up_ms(gap_ms: u64, duration_ms: u64) -> u64 {
    if duration_ms > 0 && gap_ms <= duration_ms + 5_000 { gap_ms } else { 0 }
}

fn read(
    session: &GlobalSystemMediaTransportControlsSession,
    art_cache: &mut ArtCache,
    art_id: &mut u64,
) -> Option<Media> {
    let props = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let title = text(props.Title().ok()?);
    let artist = text(props.Artist().ok()?);

    let info = session.GetPlaybackInfo().ok()?;
    let playing = info.PlaybackStatus().ok()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let shuffle = info.IsShuffleActive().and_then(|r| r.Value()).unwrap_or(false);
    let repeat = match info.AutoRepeatMode().and_then(|r| r.Value()) {
        Ok(m) if m == MediaPlaybackAutoRepeatMode::List => RepeatMode::All,
        Ok(m) if m == MediaPlaybackAutoRepeatMode::Track => RepeatMode::One,
        _ => RepeatMode::Off,
    };
    let controls = info.Controls().ok();
    let enabled = |f: fn(&GlobalSystemMediaTransportControlsSessionPlaybackControls) -> Result<bool>| {
        controls.as_ref().is_some_and(|c| f(c).unwrap_or(false))
    };

    let (mut position_ms, mut duration_ms) = (0u64, 0u64);
    if let Ok(timeline) = session.GetTimelineProperties() {
        let ms = |ticks: i64| (ticks.max(0) / 10_000) as u64;
        let start = timeline.StartTime().map_or(0, |t| t.duration);
        let end = timeline.EndTime().map_or(0, |t| t.duration);
        duration_ms = ms(end - start);
        position_ms = ms(timeline.Position().map_or(0, |t| t.duration) - start);
        // The position was true when the player last reported it; catch up to now.
        if let (true, Ok(updated)) = (playing, timeline.LastUpdatedTime()) {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| (d.as_nanos() / 100) as i64);
            position_ms += catch_up_ms(ms(now + EPOCH_GAP_TICKS - updated.universal_time), duration_ms);
        }
    }

    let key = (title.clone(), artist.clone(), props.AlbumTitle().map(text).unwrap_or_default());
    let art = match art_cache {
        Some((k, art)) if *k == key => Some(art.clone()),
        _ => {
            *art_id += 1;
            let found = props.Thumbnail().ok().and_then(|t| decode_art(&t, *art_id)).map(Arc::new);
            *art_cache = found.clone().map(|art| (key, art));
            found
        }
    };

    Some(Media {
        active: true,
        title,
        artist,
        playing,
        position_ms,
        duration_ms,
        can_previous: enabled(|c| c.IsPreviousEnabled()),
        can_next: enabled(|c| c.IsNextEnabled()),
        can_toggle: enabled(|c| c.IsPlayPauseToggleEnabled()),
        volume: 0.0,
        muted: false,
        shuffle,
        repeat,
        can_shuffle: enabled(|c| c.IsShuffleEnabled()),
        can_repeat: enabled(|c| c.IsRepeatEnabled()),
        can_seek: enabled(|c| c.IsPlaybackPositionEnabled()),
        art,
        read_at: Some(Instant::now()),
    })
}

/// Decodes the thumbnail and crops it to a centred square.
fn decode_art(reference: &IRandomAccessStreamReference, id: u64) -> Option<Art> {
    let stream = reference.OpenReadAsync().ok()?.join().ok()?;
    let size = u32::try_from(stream.Size().ok()?).ok().filter(|&s| s > 0 && s < 16 << 20)?;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    reader.LoadAsync(size).ok()?.join().ok()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    decode_square(&bytes, id)
}

fn decode_square(bytes: &[u8], id: u64) -> Option<Art> {
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return None;
        }

        // Scale so the shorter side is ART_SIZE, then take the middle square.
        let (sw, sh) = if w < h {
            (ART_SIZE, (h as f32 * ART_SIZE as f32 / w as f32).round() as u32)
        } else {
            ((w as f32 * ART_SIZE as f32 / h as f32).round() as u32, ART_SIZE)
        };
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler.Initialize(&frame, sw, sh, WICBitmapInterpolationModeFant).ok()?;
        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)
            .ok()?;
        let crop = WICRect {
            X: ((sw - ART_SIZE) / 2) as i32,
            Y: ((sh - ART_SIZE) / 2) as i32,
            Width: ART_SIZE as i32,
            Height: ART_SIZE as i32,
        };
        let mut bgra = vec![0u8; (ART_SIZE * ART_SIZE * 4) as usize];
        converter.CopyPixels(&crop, ART_SIZE * 4, &mut bgra).ok()?;
        Some(Art { id, size: ART_SIZE, bgra })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_like_a_player() {
        assert_eq!(clock_text(0), "0:00");
        assert_eq!(clock_text(187_000), "3:07");
        assert_eq!(clock_text(3_723_000), "1:02:03");
    }

    #[test]
    fn a_wrong_timestamp_is_not_caught_up_to() {
        assert_eq!(catch_up_ms(4_000, 200_000), 4_000);
        assert_eq!(catch_up_ms(150_000, 200_000), 150_000);
        // A zero timestamp makes the gap decades long; a live stream has no length to check against.
        assert_eq!(catch_up_ms(1_700_000_000_000, 200_000), 0);
        assert_eq!(catch_up_ms(4_000, 0), 0);
    }

    #[test]
    fn progress_stops_at_the_end_and_needs_a_length() {
        let mut m = Media { duration_ms: 200_000, position_ms: 50_000, ..Default::default() };
        assert_eq!(m.progress(), Some(0.25));
        m.position_ms = 999_999;
        assert_eq!(m.progress(), Some(1.0));
        m.duration_ms = 0;
        assert_eq!(m.progress(), None);
    }

    #[test]
    fn a_playing_track_moves_on_from_its_reading() {
        let m = Media {
            playing: true,
            position_ms: 10_000,
            duration_ms: 100_000,
            read_at: Some(Instant::now() - Duration::from_secs(5)),
            ..Default::default()
        };
        assert!((15_000..16_000).contains(&m.position_now()));
        let paused = Media { playing: false, ..m };
        assert_eq!(paused.position_now(), 10_000);
    }

    /// A 60x30 PNG, red on the left to blue on the right, fully opaque.
    const TEST_PNG: [u8; 325] = [137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 60, 0, 0, 0, 30, 8, 6, 0, 0, 0, 112, 152, 125, 79, 0, 0, 1, 12, 73, 68, 65, 84, 120, 218, 237, 207, 49, 43, 32, 0, 24, 128, 225, 119, 160, 40, 6, 138, 98, 160, 40, 6, 138, 98, 160, 40, 6, 202, 149, 27, 238, 138, 98, 160, 40, 6, 138, 98, 160, 40, 138, 129, 186, 43, 6, 87, 119, 229, 6, 87, 167, 24, 40, 138, 129, 162, 24, 92, 185, 98, 160, 40, 6, 138, 98, 160, 40, 134, 87, 118, 63, 225, 123, 254, 193, 131, 224, 43, 9, 62, 147, 228, 35, 41, 222, 147, 230, 45, 25, 94, 147, 229, 37, 57, 158, 147, 231, 41, 5, 30, 83, 228, 127, 74, 252, 71, 153, 251, 84, 184, 75, 149, 219, 212, 184, 73, 157, 235, 52, 184, 74, 163, 203, 124, 113, 145, 38, 255, 208, 226, 111, 218, 252, 69, 135, 63, 232, 114, 150, 30, 191, 211, 231, 52, 3, 78, 50, 228, 56, 35, 142, 50, 230, 48, 19, 14, 50, 101, 63, 223, 236, 101, 198, 110, 230, 236, 228, 167, 237, 204, 219, 202, 130, 205, 252, 245, 43, 75, 126, 102, 197, 79, 172, 89, 207, 134, 181, 108, 89, 205, 142, 149, 236, 89, 206, 129, 165, 28, 90, 204, 145, 133, 156, 152, 207, 153, 185, 92, 152, 205, 149, 153, 220, 152, 206, 157, 169, 60, 152, 204, 147, 137, 188, 188, 87, 37, 194, 17, 142, 112, 132, 35, 28, 225, 8, 71, 56, 194, 17, 142, 112, 132, 35, 28, 225, 8, 71, 56, 194, 17, 142, 112, 132, 35, 28, 225, 8, 71, 56, 194, 17, 142, 240, 199, 225, 55, 21, 112, 2, 195, 129, 123, 183, 39, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130];

    #[test]
    fn art_is_cropped_to_a_square_and_keeps_its_colours() {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED).ok() };
        let art = decode_square(&TEST_PNG, 7).expect("decode");
        assert_eq!((art.id, art.size, art.bgra.len()), (7, ART_SIZE, (ART_SIZE * ART_SIZE * 4) as usize));
        let pixel = |x: u32, y: u32| {
            let i = ((y * ART_SIZE + x) * 4) as usize;
            (art.bgra[i + 2], art.bgra[i], art.bgra[i + 3]) // red, blue, alpha
        };
        // The crop keeps the middle half of the width, so the edges are purple-ish, not pure red or blue.
        let (left_red, left_blue, alpha) = pixel(2, 48);
        let (right_red, right_blue, _) = pixel(ART_SIZE - 3, 48);
        assert_eq!(alpha, 255);
        assert!(left_red > left_blue && right_blue > right_red, "{left_red}/{left_blue} {right_red}/{right_blue}");
        assert!(left_red < 220 && right_blue < 220, "the crop should have cut the extreme ends off");
    }

    #[test]
    fn garbage_is_not_art() {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED).ok() };
        assert!(decode_square(&[1, 2, 3, 4], 1).is_none());
    }

    /// Step-by-step look at the thumbnail of the current session: `cargo test art_diagnosis -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn art_diagnosis() {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED).ok() };
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().unwrap().join().unwrap();
        let Ok(session) = manager.GetCurrentSession() else {
            println!("no media session right now");
            return;
        };
        println!("app: {:?}", session.SourceAppUserModelId().map(text));
        let props = session.TryGetMediaPropertiesAsync().unwrap().join().unwrap();
        println!("title: {:?} artist: {:?}", props.Title().map(text), props.Artist().map(text));
        let thumb = props.Thumbnail();
        println!("thumbnail: {:?}", thumb.as_ref().map(|_| "present").map_err(|e| e.message()));
        let Ok(reference) = thumb else { return };
        let stream = reference.OpenReadAsync().and_then(|o| o.join());
        println!("open: {:?}", stream.as_ref().map(|_| "ok").map_err(|e| e.message()));
        let Ok(stream) = stream else { return };
        println!("size: {:?} content type: {:?}", stream.Size(), stream.ContentType().map(text));
        let art = decode_art(&reference, 1);
        println!("decoded: {:?}", art.as_ref().map(|a| (a.size, a.bgra.len(), a.bgra.iter().any(|&b| b != 0))));
    }

    /// Runs the real worker thread for a few seconds: `cargo test live_flow -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_flow() {
        start(HWND::default());
        for second in 0..6 {
            std::thread::sleep(Duration::from_millis(1000));
            let m = current();
            println!("t={second}s active={} title={:?} playing={} art={:?}", m.active, m.title, m.playing, m.art.as_ref().map(|a| (a.id, a.size)));
        }
    }

    /// Reads whatever this PC is playing: `cargo test live_media -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_media() {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED).ok() };
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().unwrap().join().unwrap();
        match manager.GetCurrentSession() {
            Ok(session) => {
                let (mut cache, mut id) = (None, 0);
                let media = read(&session, &mut cache, &mut id).expect("read");
                println!("{} - {} playing={} {}/{} ms art={}", media.title, media.artist, media.playing, media.position_ms, media.duration_ms, media.art.is_some());
            }
            Err(_) => println!("no media session right now"),
        }
    }
}
