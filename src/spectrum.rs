//! What the music sounds like right now, for the waves on the notch: the output the PC is playing is
//! listened to (loopback, nothing is recorded or kept), split into eight bands from bass to treble,
//! with a pulse on every beat and a phase that runs faster the louder it is. The listening thread only
//! runs while the waves are on screen.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::{
    Win32::{
        Media::Audio::{
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
            WAVEFORMATEX, eMultimedia, eRender,
        },
        System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree},
    },
};

pub const BANDS: usize = 8;
const FFT: usize = 2048;

/// One look at the sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spectrum {
    /// Bass first, treble last, each 0 to 1.
    pub bands: [f32; BANDS],
    /// 1 on a beat, dying away after it.
    pub pulse: f32,
    /// Grows with time, faster when it is louder (radians, wrapped at a full turn).
    pub phase: f32,
    /// Overall loudness, 0 to 1.
    pub loud: f32,
}

impl Spectrum {
    /// No sound: the waves just drift.
    pub const QUIET: Spectrum = Spectrum { bands: [0.0; BANDS], pulse: 0.0, phase: 0.0, loud: 0.0 };

    /// The level at `u` along the bottom edge (0 left, 1 right): bass in the middle, treble at the ends.
    pub fn level_at(&self, u: f32) -> f32 {
        let at = ((2.0 * u - 1.0).abs() * (BANDS - 1) as f32).clamp(0.0, (BANDS - 1) as f32);
        let (i, f) = (at.floor() as usize, at.fract());
        let next = (i + 1).min(BANDS - 1);
        self.bands[i] * (1.0 - f) + self.bands[next] * f
    }
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
// The latest values, as f32 bits: the bands, then the pulse, the phase and the loudness.
static SHARED: [AtomicU32; BANDS + 3] = [const { AtomicU32::new(0) }; BANDS + 3];

/// Starts or stops listening.
pub fn set_active(on: bool) {
    ACTIVE.store(on, Ordering::Relaxed);
}

pub fn snapshot() -> Spectrum {
    let get = |i: usize| f32::from_bits(SHARED[i].load(Ordering::Relaxed));
    Spectrum { bands: std::array::from_fn(get), pulse: get(BANDS), phase: get(BANDS + 1), loud: get(BANDS + 2) }
}

fn publish(s: &Spectrum) {
    for (i, v) in s.bands.iter().chain([&s.pulse, &s.phase, &s.loud]).enumerate() {
        SHARED[i].store(v.to_bits(), Ordering::Relaxed);
    }
}

/// Sets what `snapshot` returns, for previews and tests.
#[cfg(test)]
pub fn set_for_preview(s: Spectrum) {
    publish(&s);
}

/// The size of each part of the sound, from an in-place radix-2 transform of `FFT` samples.
fn magnitudes(samples: &[f32]) -> Vec<f32> {
    let n = samples.len();
    // A window keeps a loud bass note from smearing over every band.
    let mut re: Vec<f32> = samples.iter().enumerate().map(|(i, s)| s * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos())).collect();
    let mut im = vec![0.0f32; n];
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -std::f32::consts::TAU / len as f32;
        let (wr, wi) = (angle.cos(), angle.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                (re[a], im[a]) = (re[a] + tr, im[a] + ti);
                (cr, ci) = (cr * wr - ci * wi, cr * wi + ci * wr);
            }
        }
        len <<= 1;
    }
    (0..n / 2).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt() / n as f32).collect()
}

/// Edges of the bands in Hz, spaced like hearing is.
const EDGES: [f32; BANDS + 1] = [30.0, 90.0, 180.0, 350.0, 700.0, 1400.0, 2800.0, 5600.0, 12000.0];

/// The strength of each band from the `magnitudes` of a signal sampled at `rate`.
fn bands(mags: &[f32], rate: f32) -> [f32; BANDS] {
    let per_bin = rate / (2.0 * mags.len() as f32);
    std::array::from_fn(|b| {
        let lo = ((EDGES[b] / per_bin).ceil() as usize).min(mags.len() - 1);
        let hi = ((EDGES[b + 1] / per_bin).ceil() as usize).clamp(lo + 1, mags.len());
        let peak = mags[lo..hi].iter().fold(0.0f32, |m, v| m.max(*v));
        // Treble is quieter in music; lean on it a little.
        peak * (1.0 + b as f32 * 0.35)
    })
}

/// Smooths the bands (quick to rise, slow to fall), scales them to the loudest recently, and finds beats.
struct Analyzer {
    smooth: [f32; BANDS],
    ceiling: f32,
    bass_avg: f32,
    pulse: f32,
    phase: f32,
}

impl Analyzer {
    fn new() -> Self {
        Self { smooth: [0.0; BANDS], ceiling: 0.02, bass_avg: 0.0, pulse: 0.0, phase: 0.0 }
    }

    fn step(&mut self, raw: &[f32; BANDS], dt: f32) -> Spectrum {
        // The scale follows the loudest band, creeping down when things get quieter.
        let top = raw.iter().filter(|v| v.is_finite()).fold(0.0f32, |m, v| m.max(*v));
        self.ceiling = if top > self.ceiling { top } else { (self.ceiling - dt * 0.05 * self.ceiling).max(0.004) };
        for (s, r) in self.smooth.iter_mut().zip(raw) {
            // One bad sample (NaN or infinite) must not poison the smoothing for good.
            let target = if r.is_finite() { (r / self.ceiling).clamp(0.0, 1.0).sqrt() } else { 0.0 };
            let rate = if target > *s { 28.0 } else { 6.0 };
            *s += (target - *s) * (1.0 - (-rate * dt).exp());
        }
        // A beat: the bass jumps above its own recent average.
        let bass = (self.smooth[0] + self.smooth[1]) / 2.0;
        self.bass_avg += (bass - self.bass_avg) * (1.0 - (-2.5 * dt).exp());
        if bass - self.bass_avg > 0.16 && self.pulse < 0.5 {
            self.pulse = 1.0;
        }
        self.pulse = (self.pulse - dt * 4.0).max(0.0);
        let loud = self.smooth.iter().sum::<f32>() / BANDS as f32;
        self.phase = (self.phase + dt * (1.4 + 5.0 * loud)).rem_euclid(std::f32::consts::TAU);
        Spectrum { bands: self.smooth, pulse: self.pulse, phase: self.phase, loud }
    }
}

struct Listener {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    channels: usize,
    float: bool,
    rate: f32,
}

fn listen() -> Option<Listener> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;
        let format = client.GetMixFormat().ok()?;
        let WAVEFORMATEX { nChannels, nSamplesPerSec, wBitsPerSample, .. } = *format;
        let started = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, format, None);
        CoTaskMemFree(Some(format as *const _));
        started.ok()?;
        let capture: IAudioCaptureClient = client.GetService().ok()?;
        client.Start().ok()?;
        Some(Listener { client, capture, channels: nChannels.max(1) as usize, float: wBitsPerSample == 32, rate: nSamplesPerSec as f32 })
    }
}

/// Moves what has been played since the last look into `samples` as one channel.
fn drain(l: &Listener, samples: &mut VecDeque<f32>) -> bool {
    unsafe {
        loop {
            let Ok(frames) = l.capture.GetNextPacketSize() else {
                return false;
            };
            if frames == 0 {
                return true;
            }
            let (mut data, mut got, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
            if l.capture.GetBuffer(&mut data, &mut got, &mut flags, None, None).is_err() {
                return false;
            }
            for f in 0..got as usize {
                let mut sum = 0.0f32;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 && !data.is_null() {
                    for c in 0..l.channels {
                        let i = f * l.channels + c;
                        sum += if l.float { (data as *const f32).add(i).read_unaligned() } else { f32::from((data as *const i16).add(i).read_unaligned()) / 32768.0 };
                    }
                }
                samples.push_back(sum / l.channels as f32);
            }
            while samples.len() > FFT {
                samples.pop_front();
            }
            let _ = l.capture.ReleaseBuffer(got);
        }
    }
}

/// Starts the listening thread. It does nothing until `set_active(true)`.
pub fn start() {
    std::thread::spawn(|| {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut analyzer = Analyzer::new();
        loop {
            if !ACTIVE.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(150));
                continue;
            }
            let Some(listener) = listen() else {
                // No output to listen to (yet): the waves drift on their own.
                publish(&Spectrum::QUIET);
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            };
            let mut samples: VecDeque<f32> = VecDeque::with_capacity(FFT + 512);
            let mut last = Instant::now();
            while ACTIVE.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(16));
                if !drain(&listener, &mut samples) {
                    break;
                }
                let dt = last.elapsed().as_secs_f32().min(0.1);
                last = Instant::now();
                let raw = if samples.len() >= FFT {
                    let window: Vec<f32> = samples.iter().copied().collect();
                    bands(&magnitudes(&window), listener.rate)
                } else {
                    [0.0; BANDS]
                };
                // Without new sound the buffer would repeat itself: let it run dry.
                if samples.len() >= FFT && dt > 0.0 {
                    let drop = ((listener.rate * dt) as usize).min(samples.len());
                    samples.drain(..drop.min(samples.len() / 2));
                }
                publish(&analyzer.step(&raw, dt));
            }
            unsafe {
                let _ = listener.client.Stop();
            }
            publish(&Spectrum::QUIET);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, rate: f32) -> Vec<f32> {
        (0..FFT).map(|i| (std::f32::consts::TAU * hz * i as f32 / rate).sin() * 0.5).collect()
    }

    fn loudest(b: &[f32; BANDS]) -> usize {
        (0..BANDS).max_by(|&x, &y| b[x].total_cmp(&b[y])).unwrap()
    }

    #[test]
    fn a_tone_lights_the_band_it_belongs_to() {
        let rate = 48_000.0;
        for (hz, band) in [(60.0, 0), (130.0, 1), (500.0, 4 - 1), (1000.0, 4), (2000.0, 5), (4000.0, 6), (8000.0, 7)] {
            let b = bands(&magnitudes(&tone(hz, rate)), rate);
            assert_eq!(loudest(&b), band, "{hz} Hz: {b:?}");
        }
    }

    #[test]
    fn silence_is_silent() {
        let b = bands(&magnitudes(&vec![0.0; FFT]), 48_000.0);
        assert!(b.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn the_analyzer_rises_fast_falls_slowly_and_finds_beats() {
        let mut a = Analyzer::new();
        let quiet = [0.0; BANDS];
        let mut kick = [0.0; BANDS];
        kick[0] = 0.2;
        kick[1] = 0.15;
        // Steady quiet, then a kick.
        for _ in 0..60 {
            a.step(&quiet, 1.0 / 60.0);
        }
        let hit = a.step(&kick, 1.0 / 60.0);
        assert!(hit.bands[0] > 0.2 && hit.pulse > 0.9, "{hit:?}");
        let mut later = hit;
        for _ in 0..3 {
            later = a.step(&quiet, 1.0 / 60.0);
        }
        assert!(later.bands[0] > 0.1, "it falls more slowly than it rose");
        for _ in 0..120 {
            later = a.step(&quiet, 1.0 / 60.0);
        }
        assert!(later.bands[0] < 0.02 && later.pulse == 0.0);
        // A held loud note is not a stream of beats.
        let mut pulses = 0;
        let mut high = false;
        for _ in 0..180 {
            let s = a.step(&kick, 1.0 / 60.0);
            if s.pulse > 0.95 && !high {
                pulses += 1;
            }
            high = s.pulse > 0.5;
        }
        assert!(pulses <= 2, "{pulses}");
        assert!(a.step(&kick, 0.016).phase < std::f32::consts::TAU);
    }

    #[test]
    fn the_level_along_the_edge_is_bass_in_the_middle() {
        let s = Spectrum { bands: [1.0, 0.8, 0.6, 0.4, 0.3, 0.2, 0.1, 0.0], ..Spectrum::QUIET };
        assert!((s.level_at(0.5) - 1.0).abs() < 1e-5);
        assert!((s.level_at(0.0)).abs() < 1e-5 && (s.level_at(1.0)).abs() < 1e-5);
        assert!((s.level_at(0.25) - s.level_at(0.75)).abs() < 1e-5, "mirrored");
        assert!(s.level_at(0.4) < s.level_at(0.5));
    }

    #[test]
    fn shared_values_round_trip() {
        let s = Spectrum { bands: [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8], pulse: 0.9, phase: 1.5, loud: 0.45 };
        publish(&s);
        assert_eq!(snapshot(), s);
        publish(&Spectrum::QUIET);
    }

    /// Listens to the real output for a few seconds and prints what it hears: `cargo test live_spectrum -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_spectrum() {
        start();
        set_active(true);
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(300));
            let s = snapshot();
            println!("loud {:.2} pulse {:.2} bands {:?}", s.loud, s.pulse, s.bands.map(|b| (b * 100.0).round() / 100.0));
        }
        set_active(false);
    }
}
