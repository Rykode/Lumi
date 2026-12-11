//! A list of choices at the pointer, drawn in the app's own look instead of the system menu.
//! `choose` runs until a row is picked or the list is dismissed (a click elsewhere, Esc).

use std::cell::RefCell;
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

use crate::gfx::Gfx;

/// Width of the list and the room around it that holds its shadow, in DIPs.
pub const W: f32 = 300.0;
pub const SHADOW: f32 = 24.0;
pub const PAD: f32 = 8.0;
pub const TITLE_H: f32 = 32.0;
pub const ROW_H: f32 = 36.0;
pub const RULE_H: f32 = 8.0;
const OPEN_MS: f32 = 160.0;
const TIMER: usize = 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    None,
    Check,
    Plus,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub label: String,
    pub mark: Mark,
    pub enabled: bool,
    /// A thin line instead of a choice.
    pub rule: bool,
}

impl Item {
    pub fn new(label: impl Into<String>, mark: Mark, enabled: bool) -> Self {
        Self { label: label.into(), mark, enabled, rule: false }
    }

    pub fn rule() -> Self {
        Self { label: String::new(), mark: Mark::None, enabled: false, rule: true }
    }
}

/// Where each row sits (top, height) inside the list, and the list's height.
pub fn rows(items: &[Item]) -> (Vec<(f32, f32)>, f32) {
    let mut y = PAD + TITLE_H;
    let spots = items
        .iter()
        .map(|item| {
            let h = if item.rule { RULE_H } else { ROW_H };
            let spot = (y, h);
            y += h;
            spot
        })
        .collect();
    (spots, y + PAD)
}

/// The row at `(x, y)` DIPs inside the list, if it is one that can be picked.
pub fn row_at(items: &[Item], x: f32, y: f32) -> Option<usize> {
    if !(PAD..=W - PAD).contains(&x) {
        return None;
    }
    let (spots, _) = rows(items);
    items.iter().zip(spots).position(|(item, (top, h))| item.enabled && (top..top + h).contains(&y))
}

/// The row at `(x, y)` in a window `visible` DIPs tall whose rows are scrolled up by `scroll`.
pub fn pick(items: &[Item], visible: f32, scroll: f32, x: f32, y: f32) -> Option<usize> {
    if y < PAD + TITLE_H || y > visible - PAD {
        return None;
    }
    row_at(items, x, y + scroll)
}

/// Everything one frame of the list shows.
pub struct Scene<'a> {
    pub title: &'a str,
    pub items: &'a [Item],
    pub hover: Option<usize>,
    /// How tall the window is (the list may be taller than the screen) and how far the rows are scrolled up.
    pub visible: f32,
    pub scroll: f32,
    /// 0 as it starts to open, 1 once open.
    pub open: f32,
}

struct State {
    gfx: Gfx,
    title: String,
    items: Vec<Item>,
    hover: Option<usize>,
    scale: f32,
    started: Instant,
    done: Option<Option<usize>>,
    keys: [bool; 4],
    /// The height of the window in DIPs, and how far the rows have been scrolled up.
    visible: f32,
    scroll: f32,
}

impl State {
    fn max_scroll(&self) -> f32 {
        (rows(&self.items).1 - self.visible).max(0.0)
    }

    /// The row under a point in the window (x, y in DIPs), if it can be picked: the rows slide under the title and
    /// stop at the bottom edge.
    fn pick_at(&self, x: f32, y: f32) -> Option<usize> {
        pick(&self.items, self.visible, self.scroll, x, y)
    }

    /// Scrolls just enough to have row `at` in view.
    fn show(&mut self, at: usize) {
        let (spots, _) = rows(&self.items);
        if let Some(&(top, h)) = spots.get(at) {
            if top < self.scroll + PAD + TITLE_H {
                self.scroll = top - PAD - TITLE_H;
            } else if top + h > self.scroll + self.visible - PAD {
                self.scroll = top + h - self.visible + PAD;
            }
            self.scroll = self.scroll.clamp(0.0, self.max_scroll());
        }
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

fn inside(lparam: LPARAM) -> (f32, f32) {
    let scale = with_state(|s| s.scale).unwrap_or(1.0);
    ((lparam.0 as i16 as i32) as f32 / scale - SHADOW, ((lparam.0 >> 16) as i16 as i32) as f32 / scale - SHADOW)
}

fn draw() {
    with_state(|s| {
        let t = (s.started.elapsed().as_secs_f32() * 1000.0 / OPEN_MS).min(1.0);
        let open = 1.0 - (1.0 - t).powi(3);
        let scene = Scene { title: &s.title, items: &s.items, hover: s.hover, visible: s.visible, scroll: s.scroll, open };
        let _ = s.gfx.draw_picker(&scene, s.scale);
        t < 1.0
    });
}

/// Ends the list with `choice`. The first answer stands: letting go of the mouse capture afterwards
/// reports a capture change, which must not turn a pick into "nothing".
fn finish(choice: Option<usize>) {
    with_state(|s| {
        if s.done.is_none() {
            s.done = Some(choice);
        }
    });
}

extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEMOVE => {
                let (x, y) = inside(lparam);
                let changed = with_state(|s| {
                    let hover = s.pick_at(x, y);
                    std::mem::replace(&mut s.hover, hover) != hover
                });
                if changed == Some(true) {
                    draw();
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                let (x, y) = inside(lparam);
                let choice = with_state(|s| s.pick_at(x, y)).flatten();
                let on_list = with_state(|s| (0.0..=W).contains(&x) && (0.0..=s.visible).contains(&y)).unwrap_or(false);
                // A click on the list's own blank parts does nothing; one outside it puts it away.
                if choice.is_some() || !on_list {
                    finish(choice);
                }
                LRESULT(0)
            }
            WM_SETCURSOR => {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let _ = ScreenToClient(hwnd, &mut p);
                let (x, y) = inside(LPARAM(((p.y as isize) << 16) | (p.x as isize & 0xffff)));
                let hand = with_state(|s| s.pick_at(x, y).is_some()).unwrap_or(false);
                if let Ok(cursor) = LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }) {
                    SetCursor(Some(cursor));
                }
                LRESULT(1)
            }
            WM_MOUSEWHEEL => {
                // A list taller than the screen scrolls; the rows under the pointer change with it.
                let notches = f32::from((wparam.0 >> 16) as i16) / 120.0;
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let _ = ScreenToClient(hwnd, &mut p);
                let (x, y) = inside(LPARAM(((p.y as isize) << 16) | (p.x as isize & 0xffff)));
                with_state(|s| {
                    s.scroll = (s.scroll - notches * ROW_H * 1.5).clamp(0.0, s.max_scroll());
                    s.hover = s.pick_at(x, y);
                });
                draw();
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                finish(None);
                LRESULT(0)
            }
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_TIMER => {
                // The window never takes the keyboard, so the keys are read here.
                let down = |vk: VIRTUAL_KEY| GetAsyncKeyState(i32::from(vk.0)) < 0;
                let now = [down(VK_ESCAPE), down(VK_UP), down(VK_DOWN), down(VK_RETURN)];
                let pressed = with_state(|s| {
                    let fresh: Vec<bool> = now.iter().zip(s.keys).map(|(n, was)| *n && !was).collect();
                    s.keys = now;
                    fresh
                })
                .unwrap_or_default();
                if pressed.first() == Some(&true) {
                    finish(None);
                }
                for (i, step) in [(1, -1i32), (2, 1)] {
                    if pressed.get(i) == Some(&true) {
                        with_state(|s| {
                            let n = s.items.len() as i32;
                            let mut at = s.hover.map_or(if step > 0 { -1 } else { n }, |h| h as i32);
                            for _ in 0..n {
                                at = (at + step).rem_euclid(n);
                                if s.items[at as usize].enabled {
                                    s.hover = Some(at as usize);
                                    s.show(at as usize);
                                    break;
                                }
                            }
                        });
                    }
                }
                if pressed.get(3) == Some(&true) {
                    let hover = with_state(|s| s.hover).flatten();
                    finish(hover);
                }
                draw();
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Shows `items` at the pointer and returns the index of the one picked.
pub fn choose(title: &str, items: Vec<Item>) -> Option<usize> {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        let class_name = w!("LumiPicker");
        let class = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: hinstance, lpszClassName: class_name, ..Default::default() };
        // Fails harmlessly once the class exists.
        RegisterClassExW(&class);

        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor).ok()?;
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let (mut dpi, mut _y) = (96u32, 96u32);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut _y).ok()?;
        let scale = dpi as f32 / 96.0;

        // A list taller than the screen shows as much as fits and scrolls.
        let room = ((info.rcWork.bottom - info.rcWork.top) as f32 / scale - 16.0).max(3.0 * ROW_H + PAD + TITLE_H);
        let height = rows(&items).1.min(room);
        let px = |v: f32| (v * scale).round() as i32;
        let (w, h) = (px(W + 2.0 * SHADOW), px(height + 2.0 * SHADOW));
        let work = info.rcWork;
        let mut x = cursor.x - px(SHADOW);
        let mut y = cursor.y - px(SHADOW);
        // Keep the list on the screen: slid left at the right edge, opened upward at the bottom.
        x = x.min(work.right - w + px(SHADOW)).max(work.left - px(SHADOW));
        if y + h - px(SHADOW) > work.bottom {
            y = (cursor.y - h + px(SHADOW)).max(work.top - px(SHADOW));
        }

        let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class_name, w!("Lumi list"), WS_POPUP, x, y, w, h, None, None, Some(hinstance), None).ok()?;
        let Ok(mut gfx) = Gfx::new(Some(hwnd), w as u32, h as u32, scale) else {
            let _ = DestroyWindow(hwnd);
            return None;
        };
        gfx.set_look(crate::theme::look(crate::settings::get().theme, crate::settings::get().hue));
        STATE.with(|s| {
            *s.borrow_mut() = Some(State { gfx, title: title.to_string(), items, hover: None, scale, started: Instant::now(), done: None, keys: [true; 4], visible: height, scroll: 0.0 });
        });
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetCapture(hwnd);
        SetTimer(Some(hwnd), TIMER, 16, None);
        draw();

        let mut msg = MSG::default();
        while with_state(|s| s.done.is_none()).unwrap_or(false) {
            if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                // A quit message belongs to the main loop.
                PostQuitMessage(msg.wParam.0 as i32);
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = ReleaseCapture();
        let _ = KillTimer(Some(hwnd), TIMER);
        let state = STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.take()));
        let _ = DestroyWindow(hwnd);
        state.and_then(|s| s.done.flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Item> {
        vec![Item::new("Chrome", Mark::Check, true), Item::new("Fixed", Mark::Check, false), Item::rule(), Item::new("Add", Mark::Plus, true)]
    }

    #[test]
    fn rows_stack_under_the_title_and_the_rule_is_thin() {
        let (spots, height) = rows(&sample());
        assert_eq!(spots[0], (PAD + TITLE_H, ROW_H));
        assert_eq!(spots[2].1, RULE_H);
        assert_eq!(height, spots[3].0 + ROW_H + PAD);
    }

    /// Picks a row with the mouse the way a user does, from another thread while the list runs.
    #[test]
    fn a_click_on_a_row_picks_it() {
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SendMessageW, WM_LBUTTONDOWN, WM_MOUSEMOVE};
        let items = sample();
        let (spots, _) = rows(&items);
        // The list opens on the screen the pointer is on, at that screen's scale.
        let scale = unsafe {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
            let (mut dx, mut dy) = (96u32, 96u32);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            dx as f32 / 96.0
        };
        let y = ((spots[3].0 + spots[3].1 / 2.0 + SHADOW) * scale) as isize;
        let x = ((100.0 + SHADOW) * scale) as isize;
        // Only a list of this process counts: another test run on the same desktop may have one open too, and a
        // click sent to that one would leave this list waiting for ever.
        let mine = |list: HWND| unsafe {
            let mut pid = 0u32;
            windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(list, Some(&mut pid));
            pid == std::process::id()
        };
        // And a list nobody clicked is closed after a while, so the test fails instead of hanging.
        std::thread::spawn(move || unsafe {
            std::thread::sleep(std::time::Duration::from_secs(20));
            if let Ok(list) = FindWindowW(w!("LumiPicker"), PCWSTR::null())
                && mine(list)
            {
                let _ = PostMessageW(Some(list), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        });
        let clicker = std::thread::spawn(move || unsafe {
            let at = LPARAM(x | (y << 16));
            for _ in 0..300 {
                if let Ok(list) = FindWindowW(w!("LumiPicker"), PCWSTR::null())
                    && mine(list)
                {
                    SendMessageW(list, WM_MOUSEMOVE, Some(WPARAM(0)), Some(at));
                    SendMessageW(list, WM_LBUTTONDOWN, Some(WPARAM(1)), Some(at));
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        });
        let picked = choose("test", items);
        clicker.join().unwrap();
        assert_eq!(picked, Some(3), "the pick survives letting go of the mouse");
    }

    #[test]
    fn a_tall_list_scrolls_and_picks_what_is_under_the_pointer() {
        let items: Vec<Item> = (0..20).map(|i| Item::new(format!("row {i}"), Mark::None, true)).collect();
        let total = rows(&items).1;
        let visible = 200.0;
        let at = |scroll: f32, y: f32| pick(&items, visible, scroll, 100.0, y);
        assert_eq!(at(0.0, PAD + TITLE_H + 5.0), Some(0));
        assert_eq!(at(0.0, 5.0), None, "the title is not a row");
        assert_eq!(at(0.0, visible - 2.0), None, "nor the margin under the last visible row");
        assert_eq!(at(ROW_H * 3.0, PAD + TITLE_H + 5.0), Some(3), "scrolled three rows");
        assert!(total > visible + ROW_H * 5.0);
    }

    #[test]
    fn only_enabled_rows_can_be_picked() {
        let items = sample();
        let (spots, _) = rows(&items);
        let middle = |i: usize| spots[i].0 + spots[i].1 / 2.0;
        assert_eq!(row_at(&items, 100.0, middle(0)), Some(0));
        assert_eq!(row_at(&items, 100.0, middle(1)), None, "a fixed row is not a choice");
        assert_eq!(row_at(&items, 100.0, middle(2)), None, "nor is the line");
        assert_eq!(row_at(&items, 100.0, middle(3)), Some(3));
        assert_eq!(row_at(&items, 2.0, middle(0)), None, "the margin is not a row");
    }
}
