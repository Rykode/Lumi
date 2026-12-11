//! The settings window: a borderless window drawn by Direct2D in the island's own look, with its
//! own title bar (drag, minimise, close) and no maximise or resizing. Changes apply as you click.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

use super::edit::TextEdit;
use super::ui::{Control, Layout, Motion, Tab, View};
use super::startup;
use crate::gfx::{Gfx, SettingsScene};
use crate::island::Style;

const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER: usize = 1;
/// How long the caret stays on, then off, while the city is typed.
const BLINK_MS: u128 = 530;

struct Ui {
    gfx: Gfx,
    layout: Layout,
    view: View,
    motion: Motion,
    scale: f32,
    last: Instant,
    tracking: bool,
    /// When the last key was typed, so the caret shows solid right after it.
    typed: Instant,
    /// A high surrogate waiting for its pair (WM_CHAR delivers UTF-16 units).
    high: Option<u16>,
    /// The slider being dragged, with the mouse captured.
    drag: Option<Control>,
    /// The closed island shown under every page, and what it shows.
    preview: Preview,
    born: Instant,
}

struct Preview {
    island: crate::island::Island,
    motion: crate::motion::Motion,
    clock: crate::clock::Clock,
    report: crate::weather::Report,
    media: crate::media::Media,
    stats: crate::system::Stats,
}

thread_local! {
    static WINDOW: Cell<HWND> = Cell::new(HWND::default());
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

fn with_ui<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|ui| ui.try_borrow_mut().ok().and_then(|mut ui| ui.as_mut().map(f)))
}

/// Shows the window, or brings it forward (and back from the taskbar) if it is already open.
pub fn open() {
    let existing = WINDOW.get();
    unsafe {
        if !existing.0.is_null() && IsWindow(Some(existing)).as_bool() {
            if IsIconic(existing).as_bool() {
                let _ = ShowWindow(existing, SW_RESTORE);
            }
            let _ = SetForegroundWindow(existing);
            return;
        }
        let _ = create();
    }
}

fn dpi_scale() -> Result<(f32, RECT)> {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(monitor, &mut info).ok()?;
        let (mut dpi, mut _y) = (96u32, 96u32);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut _y)?;
        Ok((dpi as f32 / 96.0, info.rcWork))
    }
}

fn pixels(layout: &Layout, scale: f32) -> (i32, i32) {
    let (w, h) = super::ui::frame(layout, scale);
    (w as i32, h as i32)
}

/// A client pixel position as DIPs inside the window proper, past the shadow's margin.
fn inner(x: i32, y: i32, scale: f32) -> (f32, f32) {
    (x as f32 / scale - super::ui::SHADOW, y as f32 / scale - super::ui::SHADOW)
}

unsafe fn create() -> Result<()> {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class_name = w!("LumiSettingsWindow");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: hinstance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: crate::tray::app_icon(32).unwrap_or_default(),
            hIconSm: crate::tray::app_icon(16).unwrap_or_default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        // Fails harmlessly with "already exists" on later opens.
        RegisterClassExW(&class);

        let (scale, work) = dpi_scale()?;
        let layout = Layout::new();
        let (w, h) = pixels(&layout, scale);
        let x = work.left + ((work.right - work.left) - w) / 2;
        let y = work.top + ((work.bottom - work.top) - h).max(0) / 2;

        // Drawn through DirectComposition, so it has no bitmap of its own; the corners are transparent.
        let window = CreateWindowExW(
            WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP,
            class_name,
            w!("Lumi settings"),
            WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinstance),
            None,
        )?;
        let view = View {
            tab: Tab::Look,
            // The window edits what is saved: a theme plugin's look is never copied into it.
            settings: super::raw(),
            saved: super::raw(),
            startup: startup::enabled(),
            city: crate::weather::city(),
            hover: None,
            pressed: None,
            edit: None,
            caret_on: true,
        };
        let gfx = match Gfx::new(Some(window), w as u32, h as u32, scale) {
            Ok(gfx) => gfx,
            Err(e) => {
                let _ = DestroyWindow(window);
                return Err(e);
            }
        };
        let motion = Motion::new(&view);
        let preview = {
            let settings = super::get();
            let mut island = crate::island::Island::preview(settings.style, settings.appearance());
            island.retarget();
            island.w.snap();
            island.h.snap();
            let mut motion = crate::motion::Motion::new();
            motion.on_time(&crate::clock::Clock::now().time);
            Preview { island, motion, clock: crate::clock::Clock::now(), report: crate::weather::current(), media: crate::media::current(), stats: crate::system::Stats::default() }
        };
        UI.with(|ui| *ui.borrow_mut() = Some(Ui { gfx, layout, view, motion, scale, last: Instant::now(), tracking: false, typed: Instant::now(), high: None, drag: None, preview, born: Instant::now() }));
        WINDOW.set(window);
        draw(window);
        // Tests build the window without showing it, so they never steal focus.
        #[cfg(not(test))]
        {
            let _ = ShowWindow(window, SW_SHOW);
            let _ = SetForegroundWindow(window);
        }
        Ok(())
    }
}

/// Draws a frame, and runs the animation timer for as long as something is moving.
fn draw(hwnd: HWND) {
    let moving = with_ui(|ui| {
        ui.view.saved = super::get();
        ui.gfx.set_look(crate::theme::look(ui.view.settings.theme, ui.view.settings.hue));
        ui.motion.aim(&ui.view);
        let now = Instant::now();
        let dt = (now - ui.last).as_secs_f32().min(0.05);
        ui.last = now;
        if ui.motion.animating() {
            ui.motion.step(dt);
        }
        ui.view.caret_on = (ui.typed.elapsed().as_millis() / BLINK_MS).is_multiple_of(2);
        // The island under the page follows the settings as they change, moving between sizes like the real one.
        let settings = ui.view.settings;
        let pv = &mut ui.preview;
        pv.island.set_style(settings.style);
        pv.island.set_look(settings.appearance());
        pv.clock = crate::clock::Clock::now();
        pv.report = match crate::weather::current() {
            ready @ crate::weather::Report::Ready(_) => ready,
            _ => sample_weather(),
        };
        pv.media = crate::media::Media { active: true, playing: true, title: "Preview".into(), ..Default::default() };
        pv.island.player = true;
        pv.motion.set_music(settings.music);
        pv.motion.set_playing(true);
        pv.motion.set_working(settings.agent_glow);
        pv.island.agent_color = crate::agents::Provider::ClaudeCode.color();
        pv.island.agent_room = settings.agent_glow || pv.motion.working.value > 0.005;
        pv.island.retarget();
        let moving_island = pv.island.animating() || pv.motion.animating();
        if moving_island {
            pv.island.step(dt);
            pv.motion.step(dt);
            if !pv.island.animating() {
                pv.island.w.snap();
                pv.island.h.snap();
            }
        }
        let shown = crate::gfx::Preview { island: &pv.island, clock: &pv.clock, report: &pv.report, media: &pv.media, motion: &pv.motion, stats: &pv.stats, time: ui.born.elapsed().as_secs_f32() };
        let scene = SettingsScene { layout: &ui.layout, view: &ui.view, motion: &ui.motion, preview: Some(shown) };
        let _ = super::with_draft(settings, || ui.gfx.draw_settings(&scene, ui.scale));
        (ui.motion.animating() || moving_island, ui.view.edit.is_some())
    });
    unsafe {
        match moving {
            Some((true, _)) => {
                SetTimer(Some(hwnd), TIMER, 16, None);
            }
            // Only the caret blinks.
            Some((false, true)) => {
                SetTimer(Some(hwnd), TIMER, (BLINK_MS / 2) as u32, None);
            }
            _ => {
                let _ = KillTimer(Some(hwnd), TIMER);
            }
        }
    }
}

/// Stands in for the weather while there is none, so the temperature can still be switched on and off.
fn sample_weather() -> crate::weather::Report {
    crate::weather::Report::Ready(crate::weather::Weather {
        temp: 21,
        code: 1,
        is_day: true,
        city: String::new(),
        high: 24,
        low: 14,
        hours: Vec::new(),
        now_index: 0,
        minute: 0,
        hour: 12,
        sunrise: None,
        sunset: None,
        feels: 21,
        humidity: None,
        wind_kmh: None,
        wind_from: None,
        pressure: None,
        uv: None,
        rain_chance: None,
        fetched: Instant::now(),
    })
}

fn dip(lparam: LPARAM) -> (f32, f32) {
    let scale = with_ui(|ui| ui.scale).unwrap_or(1.0);
    inner(lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32, scale)
}

fn control_at(lparam: LPARAM) -> Option<Control> {
    let (x, y) = dip(lparam);
    with_ui(|ui| ui.layout.hit(x, y, ui.view.edit.is_some())).flatten()
}

/// Turns the city row into a text field holding the current city.
fn start_city_edit() {
    let city = crate::weather::city().unwrap_or_default();
    with_ui(|ui| {
        // The city is on the Widgets page.
        ui.view.tab = Tab::Widgets;
        ui.layout = Layout::for_tab(Tab::Widgets);
        ui.view.edit = Some(TextEdit::new(&city));
        ui.typed = Instant::now();
    });
}

/// Opens the settings window with the city ready to be typed, for the weather card.
/// Draws the window again, for when something it shows has changed (the answer of an update check).
pub fn redraw() {
    let window = WINDOW.get();
    unsafe {
        if !window.0.is_null() && IsWindow(Some(window)).as_bool() {
            draw(window);
        }
    }
}

pub fn open_city() {
    open();
    start_city_edit();
    let window = WINDOW.get();
    if !window.0.is_null() {
        draw(window);
    }
}

/// Runs `change` on the text being typed, if any, and shows the result.
fn edit_text(hwnd: HWND, change: impl FnOnce(&mut TextEdit)) {
    let done = with_ui(|ui| {
        let Some(edit) = ui.view.edit.as_mut() else {
            return false;
        };
        change(edit);
        ui.typed = Instant::now();
        true
    });
    if done == Some(true) {
        draw(hwnd);
    }
}

fn editing() -> bool {
    with_ui(|ui| ui.view.edit.is_some()).unwrap_or(false)
}

/// Changes the settings being edited; they are kept when Save is pressed.
fn change(edit: impl FnOnce(&mut super::Settings)) {
    with_ui(|ui| edit(&mut ui.view.settings));
}

/// Applies the value a slider has for a pointer at `lparam`.
fn drag_slider(control: Control, lparam: LPARAM) {
    let (x, _) = dip(lparam);
    let Some(value) = with_ui(|ui| ui.layout.slider_value(control, x)).flatten() else {
        return;
    };
    change(|s| match control {
        Control::NotchW => s.notch_w = value,
        Control::OpenW => s.open_w = value,
        Control::NotchH => s.notch_h = value,
        Control::PillW => s.pill_w = value,
        Control::PillH => s.pill_h = value,
        Control::Margin => s.pill_margin = value,
        Control::Corner => s.corner = value,
        Control::Bounce => s.bounce = value,
        Control::Wave => s.wave = value,
        Control::Speed => s.speed = value,
        Control::NoticeSecs => s.notice_secs = value,
        Control::NoticeStack => s.notice_stack = value,
        Control::NoticePulse => s.notice_pulse = value,
        Control::ClearPrivate => s.clear_private = value,
        Control::QuietFrom => s.quiet_from = value,
        Control::QuietUntil => s.quiet_until = value,
        // Moving the hue picks the custom colour.
        Control::Hue => {
            s.hue = value;
            s.theme = 8;
        }
        Control::MascotSize => edit_mascot(s, |c| c.size = value.clamp(70, 140) as u8),
        // Moving the hue picks a colour of its own for the eyes.
        Control::MascotHue => edit_mascot(s, |c| c.hue = Some(value.min(359))),
        _ => {}
    });
}

/// Changes the mascot's choices, which Settings keeps packed in one number.
fn edit_mascot(s: &mut super::Settings, change: impl FnOnce(&mut crate::mascot::Config)) {
    let mut config = crate::mascot::Config::unpack(s.mascot);
    change(&mut config);
    s.mascot = config.pack();
}

thread_local! {
    /// The look the Try button is on.
    static TRY: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn activate(hwnd: HWND, control: Control) {
    match control {
        Control::MascotOn => change(|s| edit_mascot(s, |c| c.on = !c.on)),
        Control::MascotFollow => change(|s| edit_mascot(s, |c| c.hue = if c.hue.is_some() { None } else { Some(200) })),
        Control::MascotSoft => change(|s| edit_mascot(s, |c| c.shape = 0)),
        Control::MascotSquare => change(|s| edit_mascot(s, |c| c.shape = 1)),
        Control::MascotEnergy => change(|s| edit_mascot(s, |c| c.energy = (c.energy + 1) % crate::mascot::ENERGY.len() as u8)),
        Control::MascotEyes => change(|s| edit_mascot(s, |c| c.eyes = (c.eyes + 1) % crate::mascot::EYES.len() as u8)),
        Control::MascotAccessory => change(|s| edit_mascot(s, |c| c.accessory = (c.accessory + 1) % crate::mascot::ACCESSORIES.len() as u8)),
        Control::MascotTry => {
            // Shows the next look in the preview, whatever is going on; it lets go when the window closes.
            let next = (TRY.get() + 1) % (crate::mascot::Expression::ALL.len() + 1);
            TRY.set(next);
            crate::mascot::force(crate::mascot::Expression::ALL.get(next).copied());
        }
        c if Control::REACTS.contains(&c) => {
            let bit = Control::REACTS.iter().position(|r| *r == c).unwrap_or(0);
            change(|s| edit_mascot(s, |m| m.reactions ^= 1 << bit));
        }
        Control::Notch => change(|s| s.style = Style::Notch),
        Control::Pill => change(|s| s.style = Style::Pill),
        Control::Celsius => change(|s| s.fahrenheit = false),
        Control::Fahrenheit => change(|s| s.fahrenheit = true),
        Control::Flanks => change(|s| s.flanks = !s.flanks),
        Control::Music => change(|s| s.music = !s.music),
        Control::Clipboard => change(|s| s.clipboard = !s.clipboard),
        Control::HideFullscreen => change(|s| s.hide_fullscreen = !s.hide_fullscreen),
        Control::AutoHide => change(|s| s.autohide = !s.autohide),
        Control::Hour24 => change(|s| s.hour24 = !s.hour24),
        Control::ShowDate => change(|s| s.show_date = !s.show_date),
        Control::AccentTime => change(|s| s.accent_time = !s.accent_time),
        Control::ChooseFolders => {
            crate::downloads::choose_folders(hwnd);
        }
        Control::ChooseApps => {
            if crate::apps::choose(hwnd, &[hwnd]) {
                crate::window::FULLSCREEN_TICK.set(true);
            }
        }
        Control::PopVolume => change(|s| s.pop_volume = !s.pop_volume),
        Control::PopCopy => change(|s| s.pop_copy = !s.pop_copy),
        Control::PopCaps => change(|s| s.pop_caps = !s.pop_caps),
        Control::PopPrivacy => change(|s| s.pop_privacy = !s.pop_privacy),
        Control::PopInsert => change(|s| s.pop_insert = !s.pop_insert),
        Control::PopNotify => change(|s| s.pop_notify = !s.pop_notify),
        Control::PopDownload => change(|s| s.pop_download = !s.pop_download),
        Control::WavyBar => change(|s| s.wavy_download = !s.wavy_download),
        Control::PopEvent => change(|s| s.pop_event = !s.pop_event),
        Control::PopRain => change(|s| s.pop_rain = !s.pop_rain),
        Control::PopLimits => change(|s| s.pop_limits = !s.pop_limits),
        Control::AgentGlow => change(|s| s.agent_glow = !s.agent_glow),
        Control::PasteClick => change(|s| s.paste_click = !s.paste_click),
        Control::Hotkey => change(|s| s.hotkey = !s.hotkey),
        Control::EscCloses => change(|s| s.esc_closes = !s.esc_closes),
        Control::HotkeySearch => change(|s| s.hotkey_search = !s.hotkey_search),
        Control::QuietOn => change(|s| s.quiet_on = !s.quiet_on),
        Control::NoticeRules => crate::rules::open_file(),
        Control::NoticeSound => {
            crate::sound::choose(hwnd);
        }
        Control::ChatFolder => crate::chats::choose_folder(hwnd),
        Control::PluginsFolder => crate::plugins::open_folder(),
        Control::LauncherFiles => change(|s| s.launcher_files = !s.launcher_files),
        Control::RebuildIndex => crate::launcher::state::rebuild_files(),
        Control::ClearRecents => {
            crate::launcher::store::clear_recents();
            crate::launcher::state::refresh();
            crate::window::TYPING_TICK.set(true);
        }
        Control::CheckUpdates => change(|s| s.check_updates = !s.check_updates),
        Control::CheckNow => crate::update::start_check(),
        Control::InstallUpdate => crate::update::install_now(),
        Control::Support => unsafe {
            windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), w!("https://www.patreon.com/theryko"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        },
        Control::ReleaseNotes => unsafe {
            windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), &HSTRING::from(format!("https://github.com/{}/releases", crate::update::REPO)), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        },
        Control::AllMonitors => change(|s| s.all_monitors = !s.all_monitors),
        Control::HotkeyCombo => change(|s| s.hotkey_combo = (s.hotkey_combo + 1) % super::HOTKEYS.len() as u8),
        Control::Monitor => {
            let count = crate::window::monitor_count().max(1);
            change(|s| s.monitor = ((usize::from(s.monitor) + 1) % count) as u8);
        }
        Control::CalendarPaste => {
            // The private address is copied from Google Calendar's settings; it is taken from the clipboard.
            crate::calendar::connect_from(crate::clipboard::text(hwnd));
        }
        Control::CalendarClear => crate::calendar::set_link(""),
        Control::ClaudeLimits => change(|s| s.claude_limits = !s.claude_limits),
        Control::AgentClaude => change(|s| s.agent_claude = !s.agent_claude),
        Control::AgentOpenCode => change(|s| s.agent_opencode = !s.agent_opencode),
        Control::AgentCodex => change(|s| s.agent_codex = !s.agent_codex),
        Control::AgentAntigravity => change(|s| s.agent_antigravity = !s.agent_antigravity),
        Control::ClearHistory => {
            crate::clipboard::clear();
            crate::window::CLIP_TICK.set(true);
        }
        Control::City => start_city_edit(),
        Control::CitySave => {
            let text = with_ui(|ui| ui.view.edit.take().map(|e| e.text())).flatten();
            if let Some(text) = text {
                crate::weather::set_city(&text);
                let city = crate::weather::city();
                with_ui(|ui| ui.view.city = city);
            }
        }
        Control::CityCancel => {
            with_ui(|ui| ui.view.edit = None);
        }
        c if c.tab().is_some() => {
            if let Some(tab) = c.tab() {
                // Another page: whatever was being typed is dropped.
                with_ui(|ui| {
                    ui.view.tab = tab;
                    ui.view.edit = None;
                    ui.layout = Layout::for_tab(tab);
                });
            }
        }
        c if c.theme_index().is_some() => {
            let theme = c.theme_index().unwrap_or(0) as u16;
            change(|s| s.theme = theme);
        }
        Control::Startup => {
            // The switch shows what the registry really holds, so a refused write leaves it as it was.
            startup::set(!startup::enabled());
            let on = startup::enabled();
            with_ui(|ui| ui.view.startup = on);
        }
        Control::Save => {
            let draft = with_ui(|ui| ui.view.settings);
            if let Some(draft) = draft {
                super::update(|s| *s = draft);
            }
        }
        Control::Reset => {
            change(|s| *s = super::Settings::default());
            // The sound is kept as soon as it is chosen, so it goes back at once too.
            crate::sound::set(crate::sound::Sound::Off);
        }
        Control::Minimize => unsafe {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        },
        Control::Close => unsafe {
            let _ = DestroyWindow(hwnd);
        },
        Control::Quit => unsafe {
            let _ = DestroyWindow(hwnd);
            PostQuitMessage(0);
        },
        // The sliders act while they are dragged, not when they are clicked.
        _ => {}
    }
    draw(hwnd);
}

extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => {
                let mut p = POINT { x: lparam.0 as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 };
                let _ = ScreenToClient(hwnd, &mut p);
                let scale = with_ui(|ui| ui.scale).unwrap_or(1.0);
                let drags = with_ui(|ui| { let (x, y) = inner(p.x, p.y, scale); ui.layout.drags(x, y) }).unwrap_or(false);
                LRESULT(if drags { HTCAPTION as isize } else { HTCLIENT as isize })
            }
            WM_MOUSEMOVE => {
                if let Some(control) = with_ui(|ui| ui.drag).flatten()
                    && wparam.0 & 1 != 0
                {
                    drag_slider(control, lparam);
                }
                let hover = control_at(lparam);
                let need_leave = with_ui(|ui| {
                    ui.view.hover = hover;
                    !std::mem::replace(&mut ui.tracking, true)
                });
                if need_leave == Some(true) {
                    let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut tme);
                }
                draw(hwnd);
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                with_ui(|ui| {
                    ui.view.hover = None;
                    ui.tracking = false;
                });
                draw(hwnd);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let hit = control_at(lparam);
                with_ui(|ui| {
                    ui.view.pressed = hit;
                    ui.drag = hit.filter(|c| c.slider().is_some());
                });
                if hit.is_some() {
                    SetCapture(hwnd);
                }
                // A slider takes its value from the first press, and then follows the pointer.
                if let Some(control) = hit.filter(|c| c.slider().is_some()) {
                    drag_slider(control, lparam);
                }
                draw(hwnd);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let pressed = with_ui(|ui| ui.view.pressed.take()).flatten();
                let dragged = with_ui(|ui| ui.drag.take()).flatten();
                let _ = ReleaseCapture();
                if let Some(control) = dragged {
                    drag_slider(control, lparam);
                    draw(hwnd);
                    return LRESULT(0);
                }
                // Only a release on the same control counts as a click.
                match pressed {
                    Some(control) if control_at(lparam) == Some(control) => activate(hwnd, control),
                    _ => draw(hwnd),
                }
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                with_ui(|ui| {
                    ui.view.pressed = None;
                    ui.drag = None;
                });
                LRESULT(0)
            }
            WM_SETCURSOR if (lparam.0 & 0xffff) as u32 == HTCLIENT => {
                let mut p = POINT::default();
                if GetCursorPos(&mut p).is_ok() && ScreenToClient(hwnd, &mut p).as_bool() {
                    let (hit, over_field) = with_ui(|ui| {
                        let (x, y) = inner(p.x, p.y, ui.scale);
                        (ui.layout.hit(x, y, ui.view.edit.is_some()), ui.view.edit.is_some() && ui.layout.city_edit().0.contains(x, y))
                    })
                    .unwrap_or((None, false));
                    let cursor = if over_field { Some(IDC_IBEAM) } else if hit.is_some() { Some(IDC_HAND) } else { None };
                    if let Some(cursor) = cursor
                        && let Ok(cursor) = LoadCursorW(None, cursor)
                    {
                        SetCursor(Some(cursor));
                        return LRESULT(1);
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            // Escape backs out of typing a city first, and closes the window otherwise.
            WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
                if editing() {
                    activate(hwnd, Control::CityCancel);
                } else {
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_KEYDOWN if editing() => {
                match VIRTUAL_KEY(wparam.0 as u16) {
                    VK_RETURN => activate(hwnd, Control::CitySave),
                    VK_BACK => edit_text(hwnd, TextEdit::backspace),
                    VK_DELETE => edit_text(hwnd, TextEdit::delete),
                    VK_LEFT => edit_text(hwnd, TextEdit::left),
                    VK_RIGHT => edit_text(hwnd, TextEdit::right),
                    VK_HOME => edit_text(hwnd, TextEdit::home),
                    VK_END => edit_text(hwnd, TextEdit::end),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_CHAR if editing() => {
                let unit = wparam.0 as u16;
                match unit {
                    // Ctrl+A and Ctrl+V.
                    0x01 => edit_text(hwnd, TextEdit::select_all),
                    0x16 => {
                        if let Some(text) = crate::clipboard::text(hwnd) {
                            edit_text(hwnd, |e| e.paste(&text));
                        }
                    }
                    0xD800..=0xDBFF => {
                        with_ui(|ui| ui.high = Some(unit));
                    }
                    _ => {
                        let high = with_ui(|ui| ui.high.take()).flatten();
                        let c = match high {
                            Some(h) => char::decode_utf16([h, unit]).next().and_then(|r| r.ok()),
                            None => char::from_u32(unit as u32),
                        };
                        if let Some(c) = c {
                            edit_text(hwnd, |e| e.insert(c));
                        }
                    }
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER => {
                draw(hwnd);
                LRESULT(0)
            }
            WM_PAINT => {
                let _ = ValidateRect(Some(hwnd), None);
                draw(hwnd);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            // The city may have been changed in its own window, or the start-up entry from outside.
            WM_ACTIVATE if (wparam.0 & 0xffff) != 0 => {
                let (city, startup) = (crate::weather::city(), startup::enabled());
                with_ui(|ui| {
                    ui.view.city = city;
                    ui.view.startup = startup;
                });
                draw(hwnd);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_DPICHANGED => {
                let scale = (wparam.0 & 0xffff) as f32 / 96.0;
                let (w, h) = with_ui(|ui| pixels(&ui.layout, scale)).unwrap_or((0, 0));
                let suggested = *(lparam.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, suggested.left, suggested.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                with_ui(|ui| {
                    ui.scale = scale;
                    let _ = ui.gfx.resize(w as u32, h as u32, scale);
                });
                draw(hwnd);
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                // A look tried with the Try button does not stay.
                crate::mascot::force(None);
                TRY.set(0);
                let _ = KillTimer(Some(hwnd), TIMER);
                // Take the drawing state out first, so nothing re-enters while it is dropped.
                let ui = UI.with(|ui| ui.try_borrow_mut().ok().and_then(|mut ui| ui.take()));
                drop(ui);
                WINDOW.set(HWND::default());
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A left click on the middle of `control`, as the window would receive it.
    fn click(control: Control) {
        let window = WINDOW.get();
        let (x, y, scale) = with_ui(|ui| {
            let (x, y) = ui.layout.rect_of(control).unwrap().centre();
            (x, y, ui.scale)
        })
        .unwrap();
        let shadow = super::super::ui::SHADOW;
        let at = LPARAM(((((y + shadow) * scale) as isize) << 16) | (((x + shadow) * scale) as isize & 0xffff));
        unsafe {
            SendMessageW(window, WM_LBUTTONDOWN, Some(WPARAM(1)), Some(at));
            SendMessageW(window, WM_LBUTTONUP, Some(WPARAM(0)), Some(at));
        }
    }

    /// One test, because it points APPDATA at a scratch folder.
    #[test]
    fn the_window_edits_the_settings_and_can_be_closed() {
        let _guard = crate::appdata_lock();
        let dir = std::env::temp_dir().join(format!("lumi-settings-window-{}", std::process::id()));
        unsafe { std::env::set_var("APPDATA", &dir) };

        open();
        let window = WINDOW.get();
        assert!(!window.0.is_null(), "window was not created");
        unsafe {
            let style = GetWindowLongW(window, GWL_STYLE) as u32;
            assert_ne!(style & WS_MINIMIZEBOX.0, 0);
            assert_eq!(style & WS_MAXIMIZEBOX.0, 0, "no maximise");
            assert_eq!(style & WS_THICKFRAME.0, 0, "no resizing");
        }
        assert!(with_ui(|ui| ui.view.is_on(Control::Notch) && ui.view.is_on(Control::Celsius)).unwrap());

        click(Control::Pill);
        click(Control::TabWidgets);
        click(Control::Fahrenheit);
        click(Control::Clipboard);
        click(Control::TabBehavior);
        click(Control::Flanks);
        assert_eq!(super::super::get().style, Style::Notch, "nothing is kept before Save");
        assert!(with_ui(|ui| ui.view.dirty()).unwrap());
        click(Control::Save);
        assert!(!with_ui(|ui| ui.view.dirty()).unwrap(), "saved");
        let s = super::super::get();
        assert_eq!(s.style, Style::Pill);
        assert!(s.fahrenheit && !s.flanks && !s.clipboard && s.music);
        assert_eq!(super::super::load(), s, "saved to the file");
        click(Control::Flanks);
        assert!(!super::super::get().flanks && with_ui(|ui| ui.view.settings.flanks).unwrap(), "a switch flips back in the draft only");
        click(Control::Save);
        assert!(super::super::get().flanks);

        crate::clipboard::with_history(|h| h.push("keep me", Instant::now()));
        click(Control::TabWidgets);
        click(Control::ClearHistory);
        assert_eq!(crate::clipboard::count(), 0);

        // The look: a swatch picks the theme, and a slider follows a click on its track.
        click(Control::TabLook);
        click(Control::Theme3);
        click(Control::NotchW);
        click(Control::Save);
        assert_eq!(super::super::get().theme, 3);
        let width = super::super::get().notch_w;
        assert!(width > 220 && width < 280, "a click in the middle of the track: {width}");
        assert_eq!(super::super::load().notch_w, width, "saved");

        // Reset puts the defaults in the draft; they are kept only on Save.
        click(Control::Reset);
        assert_eq!(with_ui(|ui| ui.view.settings).unwrap(), super::super::Settings::default());
        assert_eq!(super::super::get().theme, 3, "still the saved ones");
        click(Control::Save);
        assert_eq!(super::super::get(), super::super::Settings::default());
        assert_eq!(super::super::load(), super::super::Settings::default());
        click(Control::TabWidgets);

        // The city is typed in the window itself.
        let key = |vk: VIRTUAL_KEY| unsafe { SendMessageW(window, WM_KEYDOWN, Some(WPARAM(vk.0 as usize)), Some(LPARAM(0))) };
        let typed = |text: &str| {
            for c in text.chars() {
                unsafe { SendMessageW(window, WM_CHAR, Some(WPARAM(c as usize)), Some(LPARAM(0))) };
            }
        };
        let file = dir.join("Lumi").join("city.txt");
        click(Control::City);
        assert!(editing());
        typed("Lisbon");
        key(VK_BACK);
        typed("n");
        click(Control::CitySave);
        assert!(!editing());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "Lisbon
");
        assert_eq!(with_ui(|ui| ui.view.city.clone()).unwrap().as_deref(), Some("Lisbon"));

        // Escape and the cross throw the typing away; Escape again would close the window.
        click(Control::City);
        typed("Elsewhere");
        key(VK_ESCAPE);
        assert!(!editing() && !WINDOW.get().0.is_null());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "Lisbon
");
        click(Control::City);
        typed("Nowhere");
        click(Control::CityCancel);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "Lisbon
");

        // An empty name clears the city.
        click(Control::City);
        key(VK_BACK);
        key(VK_RETURN);
        assert!(!file.exists());

        click(Control::Close);
        assert!(WINDOW.get().0.is_null(), "window should be closed");
        assert!(UI.with(|ui| ui.borrow().is_none()), "its drawing state is gone");
        let _ = std::fs::remove_dir_all(&dir);
    }

}
