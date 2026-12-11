//! The window of the installer, the updater and the uninstaller: one small window of its own design that
//! asks what to do (when there is a choice), then shows the work as it goes. What it does is in `setup.rs`
//! and `update.rs`; this file is the screens, the buttons and the thread that does the work.

use std::cell::{Cell, RefCell};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::*,
};

use crate::gfx::Gfx;
use crate::settings::ui::Rect;
use crate::setup::{self, Mode, Situation, Target};
use crate::update;

/// The window's size in DIPs, without the margin that holds its shadow.
pub const W: f32 = 560.0;
pub const H: f32 = 340.0;
pub const SHADOW: f32 = 32.0;
const TIMER: usize = 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Btn {
    Install,
    Update,
    Repair,
    Uninstall,
    ConfirmUninstall,
    Back,
    Close,
    Open,
    ToggleStartup,
    ToggleData,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Choose,
    ConfirmRemove,
    Working,
    Done,
    Failed,
}

/// What the work in progress is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Install,
    Repair,
    Update,
    Remove,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    Primary,
    Quiet,
    Danger,
}

pub struct Model {
    pub screen: Screen,
    pub situation: Situation,
    pub job: Job,
    pub mine: String,
    pub start_with_windows: bool,
    pub delete_data: bool,
    pub progress: f32,
    pub label: String,
    pub message: String,
}

pub const CONTENT_X: f32 = 236.0;
pub const CONTENT_W: f32 = 304.0;

fn button(x: f32, w: f32) -> Rect {
    Rect { x, y: H - 68.0, w, h: 36.0 }
}

impl Model {
    pub fn new(situation: Situation, mine: &str) -> Self {
        Self { screen: Screen::Choose, situation, job: Job::Install, mine: mine.to_string(), start_with_windows: true, delete_data: false, progress: 0.0, label: String::new(), message: String::new() }
    }

    /// The big words and the smaller lines under them.
    pub fn words(&self) -> (String, Vec<String>) {
        let lines = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        match self.screen {
            Screen::Choose => match &self.situation {
                Situation::Fresh => ("Install Lumi".into(), lines(&["A Dynamic Island for your desktop.", "It installs just for you, and needs no", "administrator rights."])),
                Situation::Same(v) => (format!("Lumi {v} is installed"), lines(&["Repair puts its files back as they", "were. Uninstall removes it."])),
                Situation::Older(v) => (format!("Update to {}", self.mine), lines(&[&format!("Lumi {v} is installed."), "Your settings, notes and pins stay as", "they are."])),
                Situation::Newer(v) => (format!("Lumi {v} is installed"), lines(&["That is newer than this installer", &format!("({}), so there is nothing to update.", self.mine)])),
            },
            Screen::ConfirmRemove => ("Remove Lumi?".into(), lines(&["The program, its shortcut and its entry", "in Windows' app list are removed."])),
            Screen::Working => {
                let title = match self.job {
                    Job::Install => "Installing Lumi",
                    Job::Repair => "Repairing Lumi",
                    Job::Update => "Updating Lumi",
                    Job::Remove => "Removing Lumi",
                };
                (title.into(), vec![self.label.clone()])
            }
            Screen::Done => match self.job {
                Job::Install => ("Lumi is ready".into(), lines(&["It is in your Start menu too."])),
                Job::Repair => ("Lumi is repaired".into(), vec![]),
                Job::Update => ("Lumi is up to date".into(), vec![self.message.clone()]),
                Job::Remove => ("Lumi is removed".into(), lines(&["Thanks for trying it."])),
            },
            Screen::Failed => {
                let mut lines: Vec<String> = self.message.split('\n').map(str::to_string).collect();
                if let Some(first) = lines.first_mut() {
                    let mut chars = first.chars();
                    *first = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default();
                }
                ("That did not work".into(), lines)
            }
        }
    }

    /// A switch under the words, when the screen has one: what it is for, and whether it is on.
    pub fn toggle(&self) -> Option<(Btn, &'static str, bool)> {
        match (self.screen, &self.situation) {
            (Screen::Choose, Situation::Fresh) => Some((Btn::ToggleStartup, "Start with Windows", self.start_with_windows)),
            (Screen::ConfirmRemove, _) => Some((Btn::ToggleData, "Delete my settings, notes and pins", self.delete_data)),
            _ => None,
        }
    }

    pub fn toggle_rect(&self) -> Rect {
        Rect { x: CONTENT_X, y: 188.0, w: CONTENT_W, h: 40.0 }
    }

    /// The buttons of this screen, left to right, each with its label and look.
    pub fn buttons(&self) -> Vec<(Btn, &'static str, Look, Rect)> {
        let row = |items: &[(Btn, &'static str, Look)]| {
            let mut x = CONTENT_X;
            items
                .iter()
                .map(|&(btn, label, look)| {
                    let w = 32.0 + label.len() as f32 * 7.0;
                    let rect = button(x, w.max(88.0));
                    x += rect.w + 8.0;
                    (btn, label, look, rect)
                })
                .collect()
        };
        match self.screen {
            Screen::Choose => match &self.situation {
                Situation::Fresh => row(&[(Btn::Install, "Install", Look::Primary), (Btn::Close, "Cancel", Look::Quiet)]),
                Situation::Same(_) => row(&[(Btn::Repair, "Repair", Look::Primary), (Btn::Uninstall, "Uninstall", Look::Quiet), (Btn::Close, "Close", Look::Quiet)]),
                Situation::Older(_) => row(&[(Btn::Update, "Update", Look::Primary), (Btn::Uninstall, "Uninstall", Look::Quiet), (Btn::Close, "Close", Look::Quiet)]),
                Situation::Newer(_) => row(&[(Btn::Uninstall, "Uninstall", Look::Quiet), (Btn::Close, "Close", Look::Primary)]),
            },
            Screen::ConfirmRemove => row(&[(Btn::ConfirmUninstall, "Uninstall", Look::Danger), (Btn::Back, "Back", Look::Quiet)]),
            Screen::Working => vec![],
            Screen::Done if self.job != Job::Remove => row(&[(Btn::Open, "Open Lumi", Look::Primary), (Btn::Close, "Close", Look::Quiet)]),
            Screen::Done => row(&[(Btn::Close, "Close", Look::Primary)]),
            Screen::Failed => row(&[(Btn::Close, "Close", Look::Primary)]),
        }
    }

    /// The close button in the corner (there is none while work is going on).
    pub fn corner_rect(&self) -> Option<Rect> {
        (self.screen != Screen::Working).then_some(Rect { x: W - 48.0, y: 16.0, w: 32.0, h: 32.0 })
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Btn> {
        if let Some((btn, ..)) = self.buttons().into_iter().find(|(.., r)| r.contains(x, y)) {
            return Some(btn);
        }
        if let Some((btn, ..)) = self.toggle()
            && self.toggle_rect().contains(x, y)
        {
            return Some(btn);
        }
        self.corner_rect().filter(|r| r.contains(x, y)).map(|_| Btn::Close)
    }
}

/// What the work thread tells the window.
#[derive(Default)]
struct Shared {
    progress: f32,
    label: String,
    finished: Option<std::result::Result<String, String>>,
    /// Lumi was updated, so it is started again.
    relaunch: bool,
}

struct Ui {
    gfx: Gfx,
    model: Model,
    scale: f32,
    target: Target,
    shared: Arc<Mutex<Shared>>,
    hover: Option<Btn>,
    pressed: Option<Btn>,
    born: Instant,
    /// The island is opened again once an update from it is in.
    reopen: bool,
    close_level: f32,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    static QUIT: Cell<bool> = const { Cell::new(false) };
}

fn with_ui<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|ui| ui.try_borrow_mut().ok().and_then(|mut ui| ui.as_mut().map(f)))
}

fn inner(lparam: LPARAM, scale: f32) -> (f32, f32) {
    ((lparam.0 as i16 as i32) as f32 / scale - SHADOW, ((lparam.0 >> 16) as i16 as i32) as f32 / scale - SHADOW)
}

fn redraw() {
    with_ui(|ui| {
        pull(ui);
        // The close button's hover eases in and out over a few frames.
        let target = if ui.hover == Some(Btn::Close) { 1.0 } else { 0.0 };
        ui.close_level += (target - ui.close_level) * 0.3;
        if (target - ui.close_level).abs() < 0.01 {
            ui.close_level = target;
        }
        let scene = crate::gfx::SetupScene { model: &ui.model, hover: ui.hover, pressed: ui.pressed, time: ui.born.elapsed().as_secs_f32(), close_level: ui.close_level };
        let _ = ui.gfx.draw_setup(&scene, ui.scale);
    });
}

/// Takes what the work thread has reported into the model.
fn pull(ui: &mut Ui) {
    let Ok(mut shared) = ui.shared.lock() else { return };
    if ui.model.screen != Screen::Working {
        return;
    }
    ui.model.progress = ui.model.progress.max(shared.progress);
    ui.model.label = shared.label.clone();
    if let Some(result) = shared.finished.take() {
        match result {
            Ok(message) => {
                ui.model.screen = Screen::Done;
                ui.model.message = message;
                ui.model.progress = 1.0;
                // An update that was started from the island opens it again without being asked.
                if ui.model.job == Job::Update && ui.reopen && shared.relaunch {
                    setup::launch(&ui.target);
                }
            }
            Err(message) => {
                ui.model.screen = Screen::Failed;
                ui.model.message = message;
                // The old version is still there, and was closed to make room for the new one.
                if matches!(ui.model.job, Job::Update | Job::Repair) && ui.target.exe().is_file() {
                    setup::launch(&ui.target);
                }
            }
        }
    }
}

fn start_job(ui: &mut Ui, job: Job) {
    ui.model.job = job;
    ui.model.screen = Screen::Working;
    ui.model.progress = 0.0;
    ui.model.label = "Starting".into();
    let shared = Arc::new(Mutex::new(Shared::default()));
    ui.shared = shared.clone();
    let (target, mine) = (ui.target.clone(), ui.model.mine.clone());
    let (startup, delete_data) = (ui.model.start_with_windows, ui.model.delete_data);
    let fresh = matches!(ui.model.situation, Situation::Fresh);
    std::thread::spawn(move || {
        let mut say = |f: f32, l: &str| report(&shared, f, l);
        let result: std::result::Result<String, String> = match job {
            Job::Install | Job::Repair => std::env::current_exe().map_err(|e| e.to_string()).and_then(|me| setup::install(&target, &me, &mine, (job == Job::Install && fresh).then_some(startup), &mut say).map(|()| String::new())),
            Job::Remove => setup::uninstall(&target, delete_data, &mut say).map(|()| String::new()),
            Job::Update => run_update(&target, &mut say).map(|installed| {
                if let Ok(mut s) = shared.lock() {
                    s.relaunch = installed.is_some();
                }
                installed.unwrap_or_else(|| "You already have the newest version.".into())
            }),
        };
        if let Ok(mut s) = shared.lock() {
            s.finished = Some(result);
        }
    });
}

fn report(shared: &Arc<Mutex<Shared>>, fraction: f32, label: &str) {
    if let Ok(mut s) = shared.lock() {
        s.progress = fraction;
        s.label = label.to_string();
    }
}

/// Finds the newest release, downloads it and installs it over the old one.
/// The message when a new version went in, `None` when there was nothing newer.
fn run_update(target: &Target, say: &mut dyn FnMut(f32, &str)) -> std::result::Result<Option<String>, String> {
    say(0.02, "Looking for the newest version");
    let Some(release) = update::check()? else {
        return Ok(None);
    };
    let version = release.version.clone();
    let label = format!("Downloading Lumi {version}");
    say(0.05, &label);
    let path = update::download(&release, &mut |got, total| say(0.05 + 0.6 * (got as f32 / total.max(1) as f32), &label), &|| true)?;
    setup::install(target, &path, &version, None, &mut |f, l| say(0.65 + 0.35 * f, l))?;
    let _ = std::fs::remove_file(&path);
    Ok(Some(format!("Lumi {version} is installed and open again.")))
}

fn click(hwnd: HWND, btn: Btn) {
    let mut quit = false;
    with_ui(|ui| match btn {
        Btn::Install => start_job(ui, Job::Install),
        Btn::Repair => start_job(ui, Job::Repair),
        Btn::Update => start_job(ui, Job::Update),
        Btn::Uninstall => ui.model.screen = Screen::ConfirmRemove,
        Btn::ConfirmUninstall => start_job(ui, Job::Remove),
        Btn::Back => ui.model.screen = Screen::Choose,
        Btn::ToggleStartup => ui.model.start_with_windows = !ui.model.start_with_windows,
        Btn::ToggleData => ui.model.delete_data = !ui.model.delete_data,
        Btn::Open => {
            setup::launch(&ui.target);
            quit = true;
        }
        Btn::Close => quit = true,
    });
    if quit {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => {
                let mut p = POINT { x: lparam.0 as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 };
                let _ = ScreenToClient(hwnd, &mut p);
                let over = with_ui(|ui| {
                    let (x, y) = inner(LPARAM(((p.y as isize) << 16) | (p.x as isize & 0xffff)), ui.scale);
                    let in_window = (0.0..=W).contains(&x) && (0.0..=H).contains(&y);
                    (in_window, ui.model.hit(x, y).is_some())
                })
                .unwrap_or((false, false));
                LRESULT(if over.0 && !over.1 { HTCAPTION as isize } else { HTCLIENT as isize })
            }
            WM_MOUSEMOVE => {
                let changed = with_ui(|ui| {
                    let (x, y) = inner(lparam, ui.scale);
                    let hover = ui.model.hit(x, y);
                    std::mem::replace(&mut ui.hover, hover) != hover
                });
                let _ = changed;
                // Told when the pointer leaves, so a button does not stay lit.
                let mut tme = windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT { cbSize: size_of::<windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT>() as u32, dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::TrackMouseEvent(&mut tme);
                LRESULT(0)
            }
            // The window's own background is its caption (to drag it), so moving onto it is not a client move.
            WM_NCMOUSEMOVE | 0x02A3 => {
                with_ui(|ui| {
                    ui.hover = None;
                    if msg == 0x02A3 {
                        ui.pressed = None;
                    }
                });
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_SETCURSOR if (lparam.0 & 0xffff) as u32 == HTCLIENT => {
                let hand = with_ui(|ui| ui.hover.is_some()).unwrap_or(false);
                if let Ok(cursor) = LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }) {
                    SetCursor(Some(cursor));
                }
                LRESULT(1)
            }
            WM_LBUTTONDOWN => {
                with_ui(|ui| {
                    let (x, y) = inner(lparam, ui.scale);
                    ui.pressed = ui.model.hit(x, y);
                });
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let hit = with_ui(|ui| {
                    let (x, y) = inner(lparam, ui.scale);
                    let pressed = ui.pressed.take();
                    ui.model.hit(x, y).filter(|h| Some(*h) == pressed)
                })
                .flatten();
                if let Some(btn) = hit {
                    click(hwnd, btn);
                }
                LRESULT(0)
            }
            WM_KEYDOWN if wparam.0 == 0x1b => {
                // Esc closes it, except in the middle of the work.
                if with_ui(|ui| ui.model.screen != Screen::Working).unwrap_or(false) {
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_TIMER => {
                redraw();
                LRESULT(0)
            }
            WM_CLOSE => {
                if with_ui(|ui| ui.model.screen != Screen::Working).unwrap_or(true) {
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = KillTimer(Some(hwnd), TIMER);
                let ui = UI.with(|ui| ui.try_borrow_mut().ok().and_then(|mut ui| ui.take()));
                drop(ui);
                QUIT.set(true);
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Runs the window for `mode` until it is closed.
pub fn run(mode: Mode) -> Result<()> {
    let target = Target::real();
    let mine = update::current();
    let (situation, job) = match mode {
        Mode::Update => (Situation::Older(String::new()), Some(Job::Update)),
        _ => (setup::situation(setup::installed_version(&target).as_deref(), mine), None),
    };
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class_name = w!("LumiSetupWindow");
        let class = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: hinstance, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: crate::tray::app_icon(32).unwrap_or_default(), hIconSm: crate::tray::app_icon(16).unwrap_or_default(), lpszClassName: class_name, ..Default::default() };
        RegisterClassExW(&class);

        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(monitor, &mut info).ok()?;
        let (mut dpi, mut _y) = (96u32, 96u32);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut _y)?;
        let scale = dpi as f32 / 96.0;
        let (w, h) = (((W + 2.0 * SHADOW) * scale).round() as i32, ((H + 2.0 * SHADOW) * scale).round() as i32);
        let work = info.rcWork;
        let (x, y) = (work.left + ((work.right - work.left) - w) / 2, work.top + ((work.bottom - work.top) - h) / 2);
        let hwnd = CreateWindowExW(WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP, class_name, w!("Lumi setup"), WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU, x, y, w, h, None, None, Some(hinstance), None)?;
        let gfx = match Gfx::new(Some(hwnd), w as u32, h as u32, scale) {
            Ok(mut gfx) => {
                gfx.set_look(crate::theme::look(crate::settings::get().theme, crate::settings::get().hue));
                gfx
            }
            Err(e) => {
                let _ = DestroyWindow(hwnd);
                return Err(e);
            }
        };
        let mut model = Model::new(situation, mine);
        if mode == Mode::Uninstall {
            model.screen = Screen::ConfirmRemove;
        }
        UI.with(|ui| *ui.borrow_mut() = Some(Ui { gfx, model, scale, target, shared: Arc::new(Mutex::new(Shared::default())), hover: None, pressed: None, born: Instant::now(), reopen: false, close_level: 0.0 }));
        if let Some(job) = job {
            with_ui(|ui| {
                ui.reopen = true;
                start_job(ui, job);
            });
        }
        redraw();
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        SetTimer(Some(hwnd), TIMER, 16, None);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(situation: Situation) -> Model {
        Model::new(situation, "1.0.0")
    }

    fn labels(m: &Model) -> Vec<&'static str> {
        m.buttons().into_iter().map(|(_, l, ..)| l).collect()
    }

    #[test]
    fn each_situation_offers_what_the_spec_says() {
        assert_eq!(labels(&model(Situation::Fresh)), ["Install", "Cancel"]);
        assert_eq!(labels(&model(Situation::Same("1.0.0".into()))), ["Repair", "Uninstall", "Close"]);
        assert_eq!(labels(&model(Situation::Older("0.9.0".into()))), ["Update", "Uninstall", "Close"]);
        assert_eq!(labels(&model(Situation::Newer("1.1.0".into()))), ["Uninstall", "Close"], "an old installer offers no downgrade");
    }

    #[test]
    fn buttons_stay_inside_the_window_and_apart() {
        for situation in [Situation::Fresh, Situation::Same("1.0.0".into()), Situation::Older("0.9.0".into()), Situation::Newer("2.0.0".into())] {
            let mut m = model(situation);
            for screen in [Screen::Choose, Screen::ConfirmRemove, Screen::Done, Screen::Failed] {
                m.screen = screen;
                let rects: Vec<Rect> = m.buttons().into_iter().map(|(.., r)| r).collect();
                for (i, r) in rects.iter().enumerate() {
                    assert!(r.x >= CONTENT_X && r.x + r.w <= W - 16.0, "{screen:?} button {i} fits");
                    if let Some(next) = rects.get(i + 1) {
                        assert!(r.x + r.w < next.x, "{screen:?} buttons do not touch");
                    }
                }
            }
        }
    }

    #[test]
    fn the_toggles_belong_to_the_screens_that_need_them() {
        let mut m = model(Situation::Fresh);
        assert_eq!(m.toggle().map(|t| t.0), Some(Btn::ToggleStartup));
        m.situation = Situation::Same("1.0.0".into());
        assert!(m.toggle().is_none());
        m.screen = Screen::ConfirmRemove;
        assert_eq!(m.toggle().map(|t| (t.0, t.2)), Some((Btn::ToggleData, false)), "your data is kept unless you say so");
    }

    #[test]
    fn a_click_lands_on_the_button_under_it_and_not_while_working() {
        let mut m = model(Situation::Fresh);
        let (btn, _, _, r) = m.buttons()[0];
        assert_eq!(m.hit(r.x + 5.0, r.y + 5.0), Some(btn));
        assert_eq!(m.hit(2.0, 2.0), None);
        let corner = m.corner_rect().unwrap();
        assert_eq!(m.hit(corner.x + 4.0, corner.y + 4.0), Some(Btn::Close));
        m.screen = Screen::Working;
        assert!(m.buttons().is_empty() && m.corner_rect().is_none(), "nothing to press while it works");
    }

    #[test]
    fn the_words_say_what_is_going_on() {
        let mut m = model(Situation::Older("0.9.0".into()));
        assert_eq!(m.words().0, "Update to 1.0.0");
        m.screen = Screen::Working;
        m.job = Job::Remove;
        m.label = "Removing the shortcut".into();
        assert_eq!(m.words(), ("Removing Lumi".into(), vec!["Removing the shortcut".into()]));
    }
}
