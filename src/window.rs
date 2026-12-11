use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

use crate::clock::ms_until_next_minute;
use crate::island::{CANVAS_H, CANVAS_W, Island, Style};
use crate::dashboard::{self, Button, Glance, Floating, Hit, Shown, Target};
use crate::media::{self, Command, WM_MEDIA};
use crate::weather::{self, Report, WM_WEATHER};

// Not exported by the windows crate's feature set; value from winuser.h.
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_CLIPBOARDUPDATE: u32 = 0x031D;

// Shared by the window procedure and the main loop (same thread, short borrows).
thread_local! {
    pub static ISLAND: RefCell<Island> = RefCell::new(Island::new(Style::Notch));
    pub static RELAYOUT: Cell<bool> = const { Cell::new(false) };
    pub static CLOCK_TICK: Cell<bool> = const { Cell::new(false) };
    /// A look for updates has finished.
    pub static UPDATE_TICK: Cell<bool> = const { Cell::new(false) };
    pub static WEATHER_TICK: Cell<bool> = const { Cell::new(false) };
    pub static STATS_TICK: Cell<bool> = const { Cell::new(false) };
    pub static MEDIA_TICK: Cell<bool> = const { Cell::new(false) };
    pub static WAVE_TICK: Cell<bool> = const { Cell::new(false) };
    pub static CLIP_TICK: Cell<bool> = const { Cell::new(false) };
    /// A pinned app was just opened: its icon swells once.
    pub static PIN_KICK: Cell<Option<usize>> = const { Cell::new(None) };
    /// What the Snooze list picked, for the main loop to apply.
    pub static SNOOZE: Cell<Option<crate::quiet::Snooze>> = const { Cell::new(None) };
    /// A list opened from the island closes on a press; the release that follows is not a click on the island.
    pub static SWALLOW_UP: Cell<bool> = const { Cell::new(false) };
    /// When a move first saw no button down while a release was being waited for.
    static SWALLOW_SEEN: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The same for a right button release.
    pub static SWALLOW_RIGHT_UP: Cell<bool> = const { Cell::new(false) };
    pub static SETTINGS_TICK: Cell<bool> = const { Cell::new(false) };
    pub static LIVE_TICK: Cell<bool> = const { Cell::new(false) };
    pub static AGENTS_TICK: Cell<bool> = const { Cell::new(false) };
    pub static CALENDAR_TICK: Cell<bool> = const { Cell::new(false) };
    pub static NOTES_TICK: Cell<bool> = const { Cell::new(false) };
    /// The arrow of the live chip that was clicked (-1, 1), and the pointer resting on one.
    pub static LIVE_NAV: Cell<i32> = const { Cell::new(0) };
    pub static DL_STEP: Cell<i32> = const { Cell::new(0) };
    /// The chip that can be clicked was clicked.
    pub static LIVE_CLICK: Cell<bool> = const { Cell::new(false) };
    pub static DL_DISMISS: Cell<bool> = const { Cell::new(false) };
    pub static LIVE_HOLD: Cell<bool> = const { Cell::new(false) };
    /// The pointer is on a notification: it stays while the pointer does.
    pub static NOTICE_HOVER: Cell<bool> = const { Cell::new(false) };
    /// The notification a click or a close button was on, by its id (0 for none).
    pub static NOTICE_TARGET: Cell<u32> = const { Cell::new(0) };
    pub static NOTICE_TICK: Cell<bool> = const { Cell::new(false) };
    /// A chat's answer came in, or a second went by (the countdown on the Chats page).
    pub static CHAT_TICK: Cell<bool> = const { Cell::new(false) };
    /// What the Phone page shows: 0 what came from the phone, 1 what is waiting for it, 2 the code to pair.
    static PHONE_VIEW: Cell<u8> = const { Cell::new(0) };
    pub static DOWNLOAD_TICK: Cell<bool> = const { Cell::new(false) };
    pub static SHELF_TICK: Cell<bool> = const { Cell::new(false) };
    /// A parked item the button went down on, and where: dragging it out starts after a few pixels.
    static SHELF_PRESS: Cell<Option<(usize, i32, i32)>> = const { Cell::new(None) };
    /// The caret blinks: the main loop draws again.
    pub static TYPING_TICK: Cell<bool> = const { Cell::new(false) };
    /// The text being typed into one of the island's fields, while one has the keyboard.
    static FIELD: Cell<Field> = const { Cell::new(Field::Note) };
    static TYPING: RefCell<Option<crate::settings::TextEdit>> = const { RefCell::new(None) };
    /// The window that had the focus before, to give it back.
    /// When the wheel last turned the page, so one flick turns it once.
    static WHEEL_PAGE_AT: Cell<Option<Instant>> = const { Cell::new(None) };
    static RETURN_TO: Cell<HWND> = Cell::new(HWND::default());
    pub static FULLSCREEN_TICK: Cell<bool> = const { Cell::new(false) };
    pub static PEEK_TICK: Cell<bool> = const { Cell::new(false) };
    pub static VIS_TICK: Cell<bool> = const { Cell::new(false) };
    /// The notch was hidden from the tray menu.
    pub static MANUAL_HIDDEN: Cell<bool> = const { Cell::new(false) };
    /// A Caps Lock press that changed the state, until the main loop has shown it.
    pub static CAPS_EVENT: Cell<Option<bool>> = const { Cell::new(None) };
    static CAPS: RefCell<Option<crate::live::ToggleTracker>> = const { RefCell::new(None) };
    /// The Insert key flipped between insert and overwrite (true); Windows keeps no global state for it.
    pub static INSERT_EVENT: Cell<Option<bool>> = const { Cell::new(None) };
    static INSERT: RefCell<crate::live::ToggleTracker> = const { RefCell::new(crate::live::ToggleTracker::new(false)) };
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    static TRACKING_LEAVE: Cell<bool> = const { Cell::new(false) };
    /// The slider being dragged (seek or volume), with the mouse captured.
    static DRAG: Cell<Option<Hit>> = const { Cell::new(None) };
    static LAST_VOLUME: Cell<f32> = const { Cell::new(-1.0) };
    /// The audio source being dragged, by key, so a change in the list cannot move the drag to another app.
    static DRAG_SOURCE: Cell<Option<u64>> = const { Cell::new(None) };
    /// Where the pointer is in the window, while it is over it.
    static POINTER: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    /// The part being pressed.
    static PRESSED: Cell<Option<Target>> = const { Cell::new(None) };
}

const CLOCK_TIMER: usize = 1;
const STATS_TIMER: usize = 3;
const WAVE_TIMER: usize = 4;
const LIVE_TIMER: usize = 5;
const FULLSCREEN_TIMER: usize = 6;
const PEEK_TIMER: usize = 7;
const TYPING_TIMER: usize = 8;
const MASCOT_TIMER: usize = 9;
const PBT_APMRESUMESUSPEND: usize = 7;
const PBT_APMRESUMEAUTOMATIC: usize = 18;

/// One-shot timer for the next minute change; the idle loop wakes on it.
pub fn arm_clock_timer(hwnd: HWND) {
    unsafe {
        let now = GetLocalTime();
        let wait = ms_until_next_minute(now.wSecond, now.wMilliseconds) + 30;
        SetTimer(Some(hwnd), CLOCK_TIMER, wait, None);
    }
}

/// Listens for keyboard events even while another window has the focus, to notice Caps Lock.
pub fn watch_keyboard(hwnd: HWND) {
    use windows::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_INPUTSINK, RegisterRawInputDevices};
    let on = unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0;
    CAPS.with(|c| *c.borrow_mut() = Some(crate::live::ToggleTracker::new(on)));
    let device = RAWINPUTDEVICE { usUsagePage: 0x01, usUsage: 0x06, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
    unsafe {
        let _ = RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32);
    }
}

/// Reads a raw keyboard event and notes a Caps Lock or Insert press.
fn raw_key(lparam: LPARAM) {
    use windows::Win32::UI::Input::{GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTHEADER, RID_INPUT};
    const RIM_TYPEKEYBOARD: u32 = 1;
    const RI_KEY_BREAK: u16 = 1;
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let read = unsafe {
        GetRawInputData(HRAWINPUT(lparam.0 as *mut _), RID_INPUT, Some(&mut raw as *mut _ as *mut _), &mut size, size_of::<RAWINPUTHEADER>() as u32)
    };
    if read == u32::MAX || raw.header.dwType != RIM_TYPEKEYBOARD {
        return;
    }
    let key = unsafe { raw.data.keyboard };
    let pressed = key.Flags & RI_KEY_BREAK == 0;
    if key.VKey == VK_CAPITAL.0 {
        if let Some(state) = CAPS.with(|c| c.borrow_mut().as_mut().and_then(|t| t.key(pressed))) {
            CAPS_EVENT.set(Some(state));
            LIVE_TICK.set(true);
        }
    } else if key.VKey == VK_INSERT.0
        && let Some(overwrite) = INSERT.with(|t| t.borrow_mut().key(pressed))
    {
        INSERT_EVENT.set(Some(overwrite));
        LIVE_TICK.set(true);
    }
}

/// The text being typed, for drawing.
pub fn typing_snapshot() -> Option<crate::settings::TextEdit> {
    TYPING.with(|t| t.borrow().clone())
}

/// Which field the keyboard is typing into.
#[derive(Clone, Copy, PartialEq)]
enum Field {
    Note,
    Search,
    Launch,
    Alerts,
    Chat,
    Tasks,
}

#[derive(Clone, Copy, PartialEq)]
enum PhoneDo {
    Open,
    Reveal,
    Copy,
    Delete,
}

/// Ticks row `i` of the Tasks page, or removes it.
fn task_row(i: usize, delete: bool) {
    let list = crate::tasks::ordered();
    if let Some(task) = list.get(crate::tasks::first_row(list.len(), dashboard::CLIP_ROWS) + i) {
        if delete {
            crate::tasks::remove(task.id);
        } else {
            crate::tasks::toggle(task.id);
        }
    }
}

/// Does `what` to row `i` of the Phone page: a file opens or shows in its folder, a text is copied, a row can go.
fn phone_row(hwnd: HWND, i: usize, what: PhoneDo) {
    use crate::phone::Received;
    let count = if PHONE_VIEW.get() == 0 { crate::phone::kept().len() } else { crate::phone::outgoing().len() };
    let at = crate::phone::first_row(count, dashboard::CLIP_ROWS) + i;
    if PHONE_VIEW.get() == 0 {
        let Some(item) = crate::phone::kept().get(at).cloned() else { return };
        match (item, what) {
            (_, PhoneDo::Delete) => crate::phone::remove_kept(at),
            (Received::File(path), PhoneDo::Reveal) => unsafe {
                let args = HSTRING::from(format!("/select,\"{}\"", path.display()));
                windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), w!("explorer.exe"), &args, PCWSTR::null(), SW_SHOWNORMAL);
            },
            (Received::File(path), PhoneDo::Copy) => {
                if crate::clipboard::put_text(hwnd, &path.display().to_string()) {
                    crate::instant::say("Copied", "the file's path", false);
                }
            }
            (Received::File(path), PhoneDo::Open) => unsafe {
                windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), &HSTRING::from(path.as_os_str()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
            },
            (Received::Text(text), _) => {
                if crate::clipboard::put_text(hwnd, &text) {
                    crate::instant::say("Copied", &text.chars().take(40).collect::<String>(), false);
                }
            }
        }
    } else if what == PhoneDo::Delete {
        crate::phone::remove_outgoing(at);
    }
}

/// Whether the Phone page is the one on the main island.
pub fn phone_page_open() -> bool {
    with_island(|i| i.page == dashboard::Page::Phone)
}

/// Whether a drop on `window` is for the phone: only the main island has a Phone page that sends.
pub fn phone_page_open_on(window: isize) -> bool {
    !EXTRA_WINDOWS.with(|w| w.borrow().contains(&window)) && phone_page_open()
}

/// Whether a drop on `window` lands on the Files page.
pub fn files_page_open_on(window: isize) -> bool {
    let extra = EXTRA_WINDOWS.with(|w| w.borrow().iter().position(|&h| h == window));
    match extra {
        Some(k) => with_extra(k, |i, _| i.page == dashboard::Page::Files).unwrap_or(false),
        None => with_island(|i| i.page == dashboard::Page::Files),
    }
}

/// What the Phone page shows: 0 what came from the phone, 1 what is waiting for it, 2 the code to pair.
pub fn phone_view() -> u8 {
    PHONE_VIEW.get()
}

/// Whether the Chats page's height is being dragged.
pub fn resizing() -> bool {
    DRAG.get() == Some(Hit::ChatGrip)
}

thread_local! {
    /// The window whose island has the keyboard (typing is one thing for the whole app, so it needs one owner).
    static TYPING_HWND: Cell<isize> = const { Cell::new(0) };
    /// The main island's window.
    static MAIN_HWND: Cell<isize> = const { Cell::new(0) };
}

/// The window typing belongs to, as a handle value (0 for none).
pub fn typing_owner() -> isize {
    if typing() { TYPING_HWND.get() } else { 0 }
}

/// Whether the keyboard is typing into the Chats page's message field.
pub fn chatting() -> bool {
    typing() && FIELD.get() == Field::Chat
}

/// Gives the keyboard back to the window that had it before the island took it, if the island has it.
pub fn release_keyboard() {
    if typing() {
        end_typing(HWND(TYPING_HWND.get() as *mut _));
    }
}

/// Whether the keyboard is typing into the Tasks page's field.
pub fn tasking() -> bool {
    typing() && FIELD.get() == Field::Tasks
}

/// The window that had the keyboard before the island took it: what a command such as snapping a window works on.
pub fn window_before() -> HWND {
    let back = RETURN_TO.get();
    if !back.0.is_null() && unsafe { IsWindow(Some(back)).as_bool() } { back } else { HWND::default() }
}

/// Whether the keyboard is typing into the Alerts page's search field.
pub fn alerting() -> bool {
    typing() && FIELD.get() == Field::Alerts
}

/// Whether the keyboard is typing into the launcher's search field.
pub fn launching() -> bool {
    typing() && FIELD.get() == Field::Launch
}

/// Whether the keyboard is typing into the clipboard's search field.
pub fn searching() -> bool {
    typing() && FIELD.get() == Field::Search
}

/// Pretends the search field has the keyboard, for previews.
#[cfg(test)]
pub fn preview_search(on: bool) {
    FIELD.set(if on { Field::Search } else { Field::Note });
    TYPING.with(|t| *t.borrow_mut() = on.then(|| crate::settings::TextEdit::new("")));
}

/// Pretends the Chats page's message field has the keyboard, for previews.
#[cfg(test)]
pub fn preview_chat(on: bool) {
    FIELD.set(if on { Field::Chat } else { Field::Note });
    TYPING.with(|t| *t.borrow_mut() = on.then(|| crate::settings::TextEdit::new("")));
}

/// Pretends the launcher's search field has the keyboard, for previews.
#[cfg(test)]
pub fn preview_launch(on: bool) {
    FIELD.set(if on { Field::Launch } else { Field::Note });
    TYPING.with(|t| *t.borrow_mut() = on.then(|| crate::settings::TextEdit::new("")));
}

/// A list that opens at the pointer takes the mouse capture, which the island takes for the pointer having left and
/// folds. Once the list is done the island stays open, as it was.
fn keep_open_after_list() {
    with_island(|i| {
        i.hovered = true;
        i.hover_lock = false;
    });
}

/// Whether the pointer is over the window's own shape (the island), not only inside its canvas.
fn pointer_on(hwnd: HWND) -> bool {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p).is_ok() && WindowFromPoint(p) == hwnd
    }
}

pub fn typing() -> bool {
    TYPING.with(|t| t.borrow().is_some())
}

/// Gives a field of the island the keyboard. The window never takes the focus by itself, so it
/// is allowed to for as long as something is being typed.
fn begin_typing(hwnd: HWND, field: Field) {
    if typing() {
        if FIELD.get() == field {
            return;
        }
        // Another field has the keyboard: it keeps what was typed, then this one takes over.
        end_typing_with(hwnd, false);
    }
    unsafe {
        RETURN_TO.set(GetForegroundWindow());
        FIELD.set(field);
        let start = match field {
            Field::Search => crate::clipboard::query(),
            Field::Launch => crate::launcher::state::query(),
            Field::Alerts => crate::history::query(),
            Field::Chat | Field::Tasks => String::new(),
            Field::Note => crate::notes::get(),
        };
        TYPING.with(|t| *t.borrow_mut() = Some(crate::settings::TextEdit::new(&start)));
        TYPING_HWND.set(hwnd.0 as isize);
        with_island(|i| i.typing = true);
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !(WS_EX_NOACTIVATE.0 as isize));
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        SetTimer(Some(hwnd), TYPING_TIMER, 265, None);
    }
}

/// Ends the typing and gives the keyboard back to the window that had it.
fn end_typing(hwnd: HWND) {
    end_typing_with(hwnd, true);
}

/// Ends the typing. `give_back` says whether the window that had the keyboard before gets it again; after
/// opening something, that something should have it.
fn end_typing_with(hwnd: HWND, give_back: bool) {
    if !typing() {
        return;
    }
    if FIELD.get() == Field::Launch {
        crate::launcher::state::set_query("");
    }
    if FIELD.get() == Field::Note
        && let Some(edit) = typing_snapshot()
    {
        crate::notes::set(&edit.text());
        NOTES_TICK.set(true);
    }
    unsafe {
        TYPING.with(|t| *t.borrow_mut() = None);
        // Every island and every timer, not only this window's: the field may have begun on another screen.
        with_island(|i| i.typing = false);
        for k in 0..EXTRA_WINDOWS.with(|w| w.borrow().len()) {
            with_extra(k, |i, _| i.typing = false);
            if let Some(h) = EXTRA_WINDOWS.with(|w| w.borrow().get(k).copied()) {
                let _ = KillTimer(Some(HWND(h as *mut _)), TYPING_TIMER);
            }
        }
        if MAIN_HWND.get() != 0 {
            let _ = KillTimer(Some(HWND(MAIN_HWND.get() as *mut _)), TYPING_TIMER);
        }
        let _ = KillTimer(Some(hwnd), TYPING_TIMER);
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
        let back = RETURN_TO.get();
        if give_back && !back.0.is_null() && back != hwnd && IsWindow(Some(back)).as_bool() {
            let _ = SetForegroundWindow(back);
        }
    }
    TYPING_TICK.set(true);
}

/// Runs `change` on the text being typed.
fn type_with(change: impl FnOnce(&mut crate::settings::TextEdit)) {
    TYPING.with(|t| {
        if let Some(edit) = t.borrow_mut().as_mut() {
            change(edit);
        }
    });
    let text = typing_snapshot().map(|e| e.text()).unwrap_or_default();
    match FIELD.get() {
        Field::Search => {
            crate::clipboard::set_query(&text);
            CLIP_TICK.set(true);
        }
        Field::Alerts => crate::history::set_query(&text),
        Field::Launch => {
            crate::launcher::state::set_query(&text);
            // The cards and glances give way to the results, so the body must not stay as tall as a glance.
            if !text.trim().is_empty() {
                with_island(|i| i.glance = None);
            }
        }
        Field::Note | Field::Chat | Field::Tasks => {}
    }
    TYPING_TICK.set(true);
}

/// Looks for a full-screen app once a second.
pub fn arm_fullscreen_timer(hwnd: HWND) {
    unsafe {
        SetTimer(Some(hwnd), FULLSCREEN_TIMER, 1000, None);
    }
}

/// Watches the pointer for the top edge, only while a full-screen app has the notch hidden.
pub fn set_peek_timer(hwnd: HWND, on: bool) {
    unsafe {
        if on {
            SetTimer(Some(hwnd), PEEK_TIMER, 100, None);
        } else {
            let _ = KillTimer(Some(hwnd), PEEK_TIMER);
        }
    }
}

/// Shows or hides the window without taking the focus.
pub fn set_visible(hwnd: HWND, on: bool) {
    unsafe {
        if on {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        } else {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

/// What a tray menu choice does.
fn tray_command(hwnd: HWND, command: crate::tray::Command) {
    use crate::tray::Command;
    match command {
        Command::Settings => crate::settings::open(),
        Command::Pin => with_island(|i| i.pinned = !i.pinned),
        Command::Hide => {
            MANUAL_HIDDEN.set(!MANUAL_HIDDEN.get());
            VIS_TICK.set(true);
        }
        Command::Quit => unsafe {
            crate::tray::remove(hwnd);
            PostQuitMessage(0);
        },
    }
}

/// One-shot timer for when the live activity ends.
/// Wakes the loop in `ms` to draw the mascot's next frame (it blinks and eases on its own).
pub fn arm_mascot_timer(hwnd: HWND, ms: u32) {
    unsafe {
        SetTimer(Some(hwnd), MASCOT_TIMER, ms.max(16), None);
    }
}

pub fn arm_live_timer(hwnd: HWND, ms: u32) {
    unsafe {
        SetTimer(Some(hwnd), LIVE_TIMER, ms.max(10), None);
    }
}

/// Sent messages don't wake GetMessage, so post one.
fn wake(hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_APP, WPARAM(0), LPARAM(0));
    }
}

pub fn set_scale(scale: f32) {
    SCALE.set(scale);
}

/// A window pixel's x as DIPs from the notch's centre.
fn point(x: i32) -> f32 {
    x as f32 / SCALE.get() - CANVAS_W / 2.0
}

/// What the pointer is over. Parts only count once the body has grown past them, which is when
/// they are drawn. A control the playing app does not accept counts as the row it sits in.
fn live_hit(x: i32, y: i32) -> Option<Hit> {
    let (dx, dy) = (point(x), y as f32 / SCALE.get());
    // The notifications under the chip are not the dashboard, whichever page it was left on.
    if with_island(|i| i.notice_area_at(dx, dy)) {
        return None;
    }
    let searching = !crate::launcher::state::query().trim().is_empty();
    let (shown, shift) = with_island(|i| {
        // Without a player row the lower part is drawn higher: measure in the layout's own terms.
        let shift = i.shift();
        let height = i.rect().3 - i.rect().1 + shift;
        let past = |c: &dashboard::Card| height >= c.y + c.h + 8.0;
        // The glance itself counts as soon as its first row is inside the body; its list only once it has grown.
        let glance = i.glance.filter(|d| past(&d.card()));
        let list = glance == Some(Glance::Music) && i.sources_open && past(&i.glance_card(Glance::Music));
        let rows = if list { i.source_rows.min(dashboard::MAX_SOURCES).min(media::source_count()) } else { 0 };
        let shown = Shown {
            player: i.player && past(&dashboard::media()) && !searching,
            cards: past(&dashboard::clock()) && !searching,
            glance: glance.filter(|_| !searching),
            sources: rows,
            floating: i.floating() > 0.6,
            update: i.update_ready,
            page: i.page,
            clip_rows: crate::clipboard::visible_rows(),
            note: past(&dashboard::notes()) && !searching,
            search: past(&dashboard::launch_field(0)),
            pinned: crate::launcher::store::pins().len().min(dashboard::MAX_PINNED),
            launch_rows: crate::launcher::state::results().len(),
            alert_rows: if i.page == dashboard::Page::Alerts { crate::history::visible_rows() } else { 0 },
            phone_view: PHONE_VIEW.get(),
            phone_rows: if i.page != dashboard::Page::Phone { 0 } else if PHONE_VIEW.get() == 0 { { let n = crate::phone::kept().len(); n - crate::phone::first_row(n, dashboard::CLIP_ROWS) }.min(dashboard::CLIP_ROWS) } else { let n = crate::phone::outgoing().len(); n - crate::phone::first_row(n, dashboard::CLIP_ROWS) }.min(dashboard::CLIP_ROWS),
            phone_on: crate::phone::running(),
            task_rows: if i.page == dashboard::Page::Tasks { let n = crate::tasks::ordered().len(); (n - crate::tasks::first_row(n, dashboard::CLIP_ROWS)).min(dashboard::CLIP_ROWS) } else { 0 },
            plugin_pages: if i.page == dashboard::Page::Plugin { crate::kit::pages().len() } else { 0 },
            task_done: i.page == dashboard::Page::Tasks && crate::tasks::done_count() > 0,
            chats: if i.page == dashboard::Page::Chats { crate::chats::count() } else { 0 },
            chat_code: i.page == dashboard::Page::Chats && crate::chats::code_on_show().is_some(),
            chat_plugin: i.page == dashboard::Page::Chats && crate::chats::plugin_on_show().is_some(),
            agent_reload: i.page == dashboard::Page::Agents
                && crate::settings::get().claude_limits
                && crate::agents::snapshot().is_some_and(|s| s.visible().get(i.agent).is_some_and(|r| r.provider == crate::agents::Provider::ClaudeCode)),
            shelf_rows: crate::shelf::visible_rows(),
            calendar_grid: {
                let (y, m) = crate::calendar::view();
                Some((crate::calendar::weekday(y, m, 1), crate::calendar::days_in_month(y, m)))
            },
            calendar_connect: matches!(crate::calendar::snapshot().status, crate::calendar::Status::NoLink | crate::calendar::Status::Failed(_)),
        };
        (shown, shift)
    });
    // Below the cards, what is drawn higher is hit as if it were where the layout puts it.
    let dy = if shift > 0.0 && !searching && dy >= dashboard::media().y { dy + shift } else { dy };
    let hit = dashboard::hit(dx, dy, shown)?;
    let live = match hit {
        Hit::Button(button) => media::enabled(command_for(button)),
        Hit::Seek => media::enabled(Command::SeekMs(0)),
        _ => true,
    };
    Some(if live { hit } else { Hit::Player })
}

/// The part under the pointer and the part being pressed, for the bubbly animation.
pub fn pointer_targets() -> (Option<Target>, Option<Target>) {
    let hover = POINTER.get().and_then(|(x, y)| live_hit(x, y)).map(Target::from_hit);
    (hover, PRESSED.get())
}

/// Opens `glance`, or closes it if it is already the open one.
fn toggle_glance(glance: Glance) {
    with_island(|i| i.glance = if i.glance == Some(glance) { None } else { Some(glance) });
}

fn command_for(button: Button) -> Command {
    match button {
        Button::Previous => Command::Previous,
        Button::PlayPause => Command::PlayPause,
        Button::Next => Command::Next,
    }
}

/// Sends the volume of the slider `hit` for a pointer at window pixel `x`, if it moved enough to matter.
fn set_volume_from(hit: Hit, x: i32) {
    let slider = match hit {
        Hit::Source(i) => dashboard::source_slider(i),
        _ => dashboard::volume(),
    };
    let level = slider.value_at(point(x));
    let last = LAST_VOLUME.get();
    // The ends always count, but only once, so dragging past one does not flood the worker.
    if (level - last).abs() >= 0.01 || ((level == 0.0 || level == 1.0) && level != last) {
        LAST_VOLUME.set(level);
        match (hit, DRAG_SOURCE.get()) {
            (Hit::Source(_), Some(key)) => media::send(Command::SourceVolume(key, level)),
            (Hit::Source(_), None) => {}
            _ => media::send(Command::Volume(level)),
        }
    }
}

fn track_leave(hwnd: HWND) {
    let mut tme =
        TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
    if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
        TRACKING_LEAVE.set(true);
    }
}

/// A one-second timer for the dashboard's live numbers, running only while the notch is open.
pub fn set_stats_timer(hwnd: HWND, on: bool) {
    unsafe {
        if on {
            SetTimer(Some(hwnd), STATS_TIMER, 1000, None);
        } else {
            let _ = KillTimer(Some(hwnd), STATS_TIMER);
        }
    }
}

/// About 30 redraws a second for the moving progress wave, only while it is visible.
pub fn set_wave_timer(hwnd: HWND, on: bool) {
    unsafe {
        if on {
            SetTimer(Some(hwnd), WAVE_TIMER, 33, None);
        } else {
            let _ = KillTimer(Some(hwnd), WAVE_TIMER);
        }
    }
}

pub fn with_island<R>(f: impl FnOnce(&mut Island) -> R) -> R {
    ISLAND.with(|i| f(&mut i.borrow_mut()))
}

/// The state that belongs to one window: with an island on every screen, each window has its own.
/// While a window's message is handled its state is swapped into the statics the handler reads
/// (`ISLAND`, `SCALE`, ...), and swapped out again after, so the handler need not know which window it is.
struct Extra {
    island: Island,
    scale: f32,
    tracking: bool,
    pointer: Option<(i32, i32)>,
    pressed: Option<Target>,
}

thread_local! {
    /// The islands on the other screens, in the order of `EXTRA_WINDOWS`.
    static EXTRAS: RefCell<Vec<Extra>> = const { RefCell::new(Vec::new()) };
    static EXTRA_WINDOWS: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    /// Which extra's state is in the statics now (none: the main island's).
    static ACTIVE: Cell<Option<usize>> = const { Cell::new(None) };
    /// The window the pointer last acted on: 0 is the main island, then the extras.
    static LAST_SLOT: Cell<usize> = const { Cell::new(0) };
    /// The window a chip was clicked on, noted at the click: later messages move `LAST_SLOT` on.
    static CLICK_SLOT: Cell<usize> = const { Cell::new(0) };
}

/// Makes the window `hwnd` (made by `create_extra`) an island of its own, with `island` as its state.
pub fn add_extra(hwnd: HWND, island: Island, scale: f32) {
    EXTRAS.with(|e| e.borrow_mut().push(Extra { island, scale, tracking: false, pointer: None, pressed: None }));
    EXTRA_WINDOWS.with(|w| w.borrow_mut().push(hwnd.0 as isize));
}

pub fn remove_extra(hwnd: HWND) {
    let Some(k) = EXTRA_WINDOWS.with(|w| w.borrow().iter().position(|&h| h == hwnd.0 as isize)) else { return };
    EXTRA_WINDOWS.with(|w| w.borrow_mut().remove(k));
    EXTRAS.with(|e| e.borrow_mut().remove(k));
}

/// Closes an extra window and forgets its state. It is destroyed while it is still known as an extra, because
/// the main window's destroy message ends the program and this one's must not.
pub fn close_extra(hwnd: HWND) {
    crate::dragdrop::refuse(hwnd);
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    remove_extra(hwnd);
}

/// The extra island on the screen the pointer is on, if that screen has one (the main island's screen has none).
fn extra_under_pointer() -> Option<usize> {
    let mut at = POINT::default();
    unsafe {
        GetCursorPos(&mut at).ok()?;
        let screen = MonitorFromPoint(at, MONITOR_DEFAULTTONULL);
        if screen.is_invalid() {
            return None;
        }
        EXTRA_WINDOWS.with(|w| w.borrow().iter().position(|&h| MonitorFromWindow(HWND(h as *mut _), MONITOR_DEFAULTTONULL) == screen))
    }
}

/// Reads or changes the state of extra window number `k`.
pub fn with_extra<R>(k: usize, f: impl FnOnce(&mut Island, &mut f32) -> R) -> Option<R> {
    EXTRAS.with(|e| e.borrow_mut().get_mut(k).map(|x| f(&mut x.island, &mut x.scale)))
}

/// What the pointer is over and pressing in extra window `k`.
pub fn extra_targets(k: usize) -> (Option<Target>, Option<Target>) {
    // What is under the pointer is worked out from that window's own island, so its state is brought in for it.
    if !activate(Some(k)) {
        return (None, None);
    }
    let targets = pointer_targets();
    activate(None);
    targets
}

/// Runs `f` on the island whose chip was clicked (the main loop handles the click a little later).
pub fn with_last<R>(f: impl FnOnce(&mut Island) -> R) -> R {
    match CLICK_SLOT.get() {
        0 => with_island(f),
        k => EXTRAS.with(|e| match e.borrow_mut().get_mut(k - 1) {
            Some(x) => f(&mut x.island),
            None => with_island(f),
        }),
    }
}

/// Swaps the state of extra `k` with the statics; false when it cannot be reached just now.
fn swap_extra(k: usize) -> bool {
    EXTRAS.with(|e| {
        let Ok(mut e) = e.try_borrow_mut() else { return false };
        let Some(x) = e.get_mut(k) else { return false };
        ISLAND.with(|i| {
            let Ok(mut i) = i.try_borrow_mut() else { return false };
            std::mem::swap(&mut *i, &mut x.island);
            x.scale = SCALE.replace(x.scale);
            x.tracking = TRACKING_LEAVE.replace(x.tracking);
            x.pointer = POINTER.replace(x.pointer);
            x.pressed = PRESSED.replace(x.pressed);
            true
        })
    })
}

/// Brings `target`'s state into the statics (none: the main island's). False when that was not possible.
fn activate(target: Option<usize>) -> bool {
    let now = ACTIVE.get();
    if now == target {
        return true;
    }
    if let Some(j) = now
        && !swap_extra(j)
    {
        return false;
    }
    ACTIVE.set(None);
    if let Some(k) = target {
        if !swap_extra(k) {
            return false;
        }
        ACTIVE.set(Some(k));
    }
    true
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let slot = EXTRA_WINDOWS.with(|w| w.try_borrow().ok().and_then(|w| w.iter().position(|&h| h == hwnd.0 as isize)));
    let Some(k) = slot else {
        // The main island's window. A message that arrives while an extra's state is in the statics waits for it to be put back.
        let previous = ACTIVE.get();
        if previous.is_some() && !activate(None) {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        LAST_SLOT.set(0);
        let result = wndproc_inner(hwnd, msg, wparam, lparam);
        if previous.is_some() {
            activate(previous);
        }
        return result;
    };
    // An extra window must never end the program.
    if matches!(msg, WM_CLOSE | WM_DESTROY | WM_NCDESTROY | WM_ENDSESSION | WM_QUERYENDSESSION) {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let previous = ACTIVE.get();
    if !activate(Some(k)) {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    LAST_SLOT.set(k + 1);
    // The list of notifications is the main island's: the pointer on another screen does not open it.
    let hovering = NOTICE_HOVER.get();
    let result = wndproc_inner(hwnd, msg, wparam, lparam);
    NOTICE_HOVER.set(hovering);
    activate(previous);
    result
}

pub fn create() -> Result<HWND> {
    let hwnd = create_window(w!("LumiIsland"))?;
    MAIN_HWND.set(hwnd.0 as isize);
    Ok(hwnd)
}

/// A window for the island of another screen. Its own class, so the installer, which looks for the
/// main island's window to close it, never meets it.
pub fn create_extra() -> Result<HWND> {
    create_window(w!("LumiIslandExtra"))
}

fn create_window(class_name: PCWSTR) -> Result<HWND> {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class_name,
            ..Default::default()
        };
        // Already registered (a second window in the same program, as tests make) is fine.
        if RegisterClassExW(&class) == 0 {
            let error = Error::from_thread();
            if error.code().0 != 0x8007_0582_u32 as i32 {
                return Err(error);
            }
        }
        CreateWindowExW(
            // No GDI surface (DirectComposition draws), no taskbar entry, never takes focus.
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!("Lumi"),
            WS_POPUP,
            0,
            0,
            100,
            100,
            None,
            None,
            Some(hinstance),
            None,
        )
    }
}

/// Puts the canvas top-centre on the primary monitor. Returns (width_px, height_px, scale).
/// The screens the island can sit on: the main one first, then the others from left to right.
pub fn monitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, rect: *mut RECT, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<(HMONITOR, i32)>) };
        list.push((monitor, unsafe { (*rect).left }));
        BOOL(1)
    }
    let mut found: Vec<(HMONITOR, i32)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut found as *mut Vec<(HMONITOR, i32)> as isize));
    }
    let main = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    found.sort_by_key(|&(_, left)| left);
    let mut list = vec![main];
    list.extend(found.into_iter().map(|(m, _)| m).filter(|&m| m != main));
    list
}

/// How many screens there are.
pub fn monitor_count() -> usize {
    monitors().len()
}

/// The screen the settings pick, or the main one when that screen is not there.
pub fn chosen_monitor() -> HMONITOR {
    let list = monitors();
    list.get(usize::from(crate::settings::get().monitor)).copied().unwrap_or(list[0])
}

pub fn layout(hwnd: HWND, top_margin: f32) -> Result<(u32, u32, f32)> {
    layout_on(hwnd, chosen_monitor(), top_margin)
}

/// Puts the canvas top-centre on `monitor`. Returns (width_px, height_px, scale).
pub fn layout_on(hwnd: HWND, monitor: HMONITOR, top_margin: f32) -> Result<(u32, u32, f32)> {
    unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(monitor, &mut info).ok()?;
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y)?;
        let scale = dpi_x as f32 / 96.0;

        let w = (CANVAS_W * scale).round() as i32;
        let h = (CANVAS_H * scale).round() as i32;
        let x = info.rcMonitor.left + ((info.rcMonitor.right - info.rcMonitor.left) - w) / 2;
        let y = info.rcMonitor.top + (top_margin * scale).round() as i32;
        SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE)?;
        Ok((w as u32, h as u32, scale))
    }
}

/// Clips the window to the union of `shapes` (the island and the buttons beside it), so clicks
/// outside them reach the apps below.
pub fn apply_region(hwnd: HWND, shapes: &[Vec<(f32, f32)>]) {
    unsafe {
        let mut union = HRGN::default();
        for shape in shapes {
            let points: Vec<POINT> =
                shape.iter().map(|&(x, y)| POINT { x: x.round() as i32, y: y.round() as i32 }).collect();
            let rgn = CreatePolygonRgn(&points, WINDING);
            if rgn.is_invalid() {
                continue;
            }
            if union.is_invalid() {
                union = rgn;
            } else {
                CombineRgn(Some(union), Some(union), Some(rgn), RGN_OR);
                let _ = DeleteObject(rgn.into());
            }
        }
        // A null region would remove the clip, so keep the old one.
        if union.is_invalid() {
            return;
        }
        // The system owns the region after a successful call.
        if SetWindowRgn(hwnd, Some(union), false) == 0 {
            let _ = DeleteObject(union.into());
        }
    }
}

const HOTKEY_TOGGLE: i32 = 1;
const HOTKEY_ESC: i32 = 2;
/// Ctrl+Alt+Shift+Q (not Ctrl+Alt+Q, which is AltGr+Q: it types @ on some keyboards) opens a fresh chat with the message field ready, whenever the open-or-fold hotkey is on.
const HOTKEY_ASK: i32 = 3;

/// A chosen key combination (Ctrl+Alt+Space at first) opens or folds the island from anywhere; Esc folds it, but is only claimed while the
/// island is open so it keeps working everywhere else.
pub fn sync_hotkeys(hwnd: HWND, toggle: Option<u8>, esc: bool) {
    unsafe {
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_TOGGLE);
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ESC);
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ASK);
        if toggle.is_some() {
            let _ = RegisterHotKey(Some(hwnd), HOTKEY_ASK, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'Q'));
        }
        if let Some(combo) = toggle {
            let (mods, key) = match combo {
                1 => (MOD_CONTROL | MOD_SHIFT, VK_SPACE.0 as u32),
                2 => (MOD_CONTROL | MOD_ALT, u32::from(b'L')),
                3 => (MOD_CONTROL | MOD_ALT, u32::from(b'I')),
                _ => (MOD_CONTROL | MOD_ALT, VK_SPACE.0 as u32),
            };
            let _ = RegisterHotKey(Some(hwnd), HOTKEY_TOGGLE, mods | MOD_NOREPEAT, key);
        }
        if esc {
            let _ = RegisterHotKey(Some(hwnd), HOTKEY_ESC, MOD_NOREPEAT, VK_ESCAPE.0 as u32);
        }
    }
}

fn wndproc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_MOUSEMOVE => {
                // A parked item pulled a few pixels leaves the island, with the item.
                if let Some((i, x0, y0)) = SHELF_PRESS.get()
                    && wparam.0 & 1 != 0
                {
                    let (x, y) = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
                    if (x - x0).abs() + (y - y0).abs() > 8 {
                        SHELF_PRESS.set(None);
                        PRESSED.set(None);
                        if let Some(path) = crate::shelf::all().get(i).cloned()
                            && crate::dragdrop::drag_out(&path)
                        {
                            // Taken somewhere else: it is no longer parked.
                            crate::shelf::remove(i);
                            SHELF_TICK.set(true);
                        }
                        return LRESULT(0);
                    }
                }
                if !TRACKING_LEAVE.get() {
                    track_leave(hwnd);
                }
                // A release that went to another window is not coming: what waited for it is dropped. The wait is
                // given half a second after the first move that sees no button down, so a click made at once still counts.
                if wparam.0 & 1 == 0 {
                    SHELF_PRESS.set(None);
                }
                if (wparam.0 & 1 == 0 && SWALLOW_UP.get()) || (wparam.0 & 2 == 0 && SWALLOW_RIGHT_UP.get()) {
                    let since = SWALLOW_SEEN.get().unwrap_or_else(Instant::now);
                    SWALLOW_SEEN.set(Some(since));
                    if since.elapsed() > Duration::from_millis(500) {
                        SWALLOW_SEEN.set(None);
                        if wparam.0 & 1 == 0 {
                            SWALLOW_UP.set(false);
                        }
                        if wparam.0 & 2 == 0 {
                            SWALLOW_RIGHT_UP.set(false);
                        }
                    }
                } else {
                    SWALLOW_SEEN.set(None);
                }
                let (px, py) = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
                // The arrows of the live chip are for clicking: the pointer on one does not open the island.
                let arrow = with_island(|i| i.live_arrow_at(point(px), py as f32 / SCALE.get()));
                with_island(|i| {
                    i.arrow_hot = arrow.unwrap_or(0);
                    if arrow.is_none() {
                        i.pointer_moved(Instant::now());
                    } else {
                        // Reaching a button starts the wait on the notch afresh.
                        i.peek_since = None;
                    }
                });
                NOTICE_HOVER.set(with_island(|i| i.live_notice && !i.expanded()));
                if arrow.is_some() {
                    LIVE_HOLD.set(true);
                }
                POINTER.set(Some((lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32)));
                // The grip at the bottom of the Chats page: the card's bottom edge follows the pointer.
                if DRAG.get() == Some(Hit::ChatGrip) && wparam.0 & 1 != 0 {
                    let card = dashboard::clip_card();
                    dashboard::set_chat_extra(py as f32 / SCALE.get() - 2.0 - (card.y + card.h));
                    with_island(|i| i.retarget());
                    return LRESULT(0);
                }
                // Only while the button is still down, so a lost release cannot keep changing the volume.
                if let Some(drag @ (Hit::Volume | Hit::Source(_))) = DRAG.get()
                    && wparam.0 & 1 != 0 /* MK_LBUTTON */
                {
                    set_volume_from(drag, lparam.0 as i16 as i32);
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                TRACKING_LEAVE.set(false);
                // The pointer may leave the notch while a slider is dragged; it stays open until release.
                if DRAG.get().is_none() {
                    with_island(|i| {
                        i.pointer_left();
                        i.arrow_hot = 0;
                    });
                    NOTICE_HOVER.set(false);
                    POINTER.set(None);
                    // A button pressed here and let go elsewhere is not pressed any more.
                    PRESSED.set(None);
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
                SHELF_PRESS.set(match live_hit(x, y) {
                    Some(Hit::ShelfItem(i)) => Some((crate::shelf::resolve(i), x, y)),
                    _ => None,
                });
                PRESSED.set(live_hit(x, y).map(Target::from_hit));
                if live_hit(x, y) == Some(Hit::ChatGrip) {
                    DRAG.set(Some(Hit::ChatGrip));
                    SetCapture(hwnd);
                    return LRESULT(0);
                }
                if let Some(hit @ (Hit::Seek | Hit::Volume | Hit::Source(_))) = live_hit(x, y) {
                    DRAG.set(Some(hit));
                    SetCapture(hwnd);
                    DRAG_SOURCE.set(if let Hit::Source(i) = hit { media::source_key(i) } else { None });
                    if hit != Hit::Seek {
                        // Forget the last level, so a click at the same spot still counts.
                        LAST_VOLUME.set(-1.0);
                        set_volume_from(hit, x);
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
                PRESSED.set(None);
                if SWALLOW_UP.take() {
                    return LRESULT(0);
                }
                match DRAG.take() {
                    Some(drag) => {
                        let _ = ReleaseCapture();
                        match drag {
                            Hit::Seek => {
                                let length = media::current().duration_ms;
                                if length > 0 {
                                    media::send(Command::SeekMs((dashboard::seek().value_at(point(x)) * length as f32) as u64));
                                }
                            }
                            Hit::ChatGrip => crate::chats::save_height(),
                            other => set_volume_from(other, x),
                        }
                        // If the drag ended outside the notch, let it close now.
                        track_leave(hwnd);
                    }
                    None if with_island(|i| i.live_arrow_at(point(x), y as f32 / SCALE.get())).is_some() => {
                        let dir = with_island(|i| i.live_arrow_at(point(x), y as f32 / SCALE.get())).unwrap_or(1);
                        // The close buttons name the notification they belong to: the chip's, or a row's.
                        let dir = if dir >= 10 {
                            NOTICE_TARGET.set(with_island(|i| i.notice_rows.get((dir - 10) as usize).map_or(0, |r| r.notice.id)));
                            4
                        } else {
                            if dir == 4 {
                                NOTICE_TARGET.set(with_island(|i| i.notice_front));
                            }
                            dir
                        };
                        LIVE_NAV.set(i32::from(dir));
                        LIVE_HOLD.set(true);
                        // The chip that appears (or goes) changes what is under the pointer: it must not open the island.
                        with_island(|i| i.hover_lock = true);
                    }
                    None => match live_hit(x, y) {
                        Some(Hit::Button(button)) => media::send(command_for(button)),
                        Some(Hit::Arrow) => {
                            with_island(|i| i.sources_open = !i.sources_open);
                            media::poll();
                        }
                        Some(Hit::Player) => {
                            toggle_glance(Glance::Music);
                            // The volume may have changed since the last read.
                            media::poll();
                        }
                        Some(Hit::Card(Glance::Weather)) => {
                            // Without a forecast there is nothing to show, so the card asks for a city.
                            let ready = matches!(weather::current(), Report::Ready(_));
                            let on_city = dashboard::city_line().contains(point(x), y as f32 / SCALE.get());
                            if ready && !on_city {
                                toggle_glance(Glance::Weather);
                            } else {
                                crate::settings::open_city();
                            }
                        }
                        Some(Hit::Card(glance)) => toggle_glance(glance),
                        Some(Hit::Floating(Floating::Page(page))) => {
                            end_typing(hwnd);
                            with_island(|i| i.page = page);
                        }
                        Some(Hit::Floating(Floating::Update)) => {
                            crate::update::install_now();
                            with_island(|i| {
                                i.hovered = false;
                                i.pinned = false;
                                i.hover_lock = true;
                            });
                        }
                        Some(Hit::Floating(Floating::Settings)) => {
                            crate::settings::open();
                            // The island folds up as the settings open, and stays shut while the pointer is still on it.
                            with_island(|i| {
                                i.hovered = false;
                                i.pinned = false;
                                i.hover_lock = true;
                            });
                        }
                        Some(Hit::ClipRow(i)) => {
                            if let Some(entry) = crate::clipboard::resolve(i)
                                && crate::clipboard::copy_back(hwnd, entry)
                                && crate::settings::get().paste_click
                            {
                                // Into the window that was in front, and the island folds away so it is seen. The
                                // keyboard goes back there first, or the paste would land in Lumi's own field.
                                end_typing(hwnd);
                                crate::clipboard::paste_soon();
                                with_island(|i| {
                                    i.hovered = false;
                                    i.pinned = false;
                                    i.hover_lock = true;
                                });
                            }
                            CLIP_TICK.set(true);
                        }
                        // The Ask zone of a picture's row has no button: it is the row, which copies it.
                        Some(Hit::ClipAsk(i)) if crate::clipboard::resolve(i).is_some_and(|e| crate::clipboard::text_of(e).is_none()) => {
                            if let Some(entry) = crate::clipboard::resolve(i) {
                                crate::clipboard::copy_back(hwnd, entry);
                            }
                            CLIP_TICK.set(true);
                        }
                        Some(Hit::ClipAsk(i)) => {
                            if let Some(entry) = crate::clipboard::resolve(i)
                                && let Some(text) = crate::clipboard::text_of(entry)
                            {
                                end_typing_with(hwnd, false);
                                let picked = crate::chats::choose_prompt();
                                SWALLOW_UP.set(GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0);
                                keep_open_after_list();
                                if let Some(request) = picked
                                    && crate::chats::ask_about(request, &text)
                                {
                                    with_island(|i| i.page = dashboard::Page::Chats);
                                }
                            }
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::ClipPin(i)) => {
                            if let Some(entry) = crate::clipboard::resolve(i) {
                                crate::clipboard::toggle_pin(entry);
                            }
                            CLIP_TICK.set(true);
                        }
                        Some(Hit::AgentReload) => crate::agents::reload_limits(),
                        Some(Hit::ClipSearch) => begin_typing(hwnd, Field::Search),
                        Some(Hit::ShelfItem(i)) => {
                            // A press that did not turn into a drag opens the item.
                            if SHELF_PRESS.take().is_some()
                                && let Some(path) = crate::shelf::all().get(crate::shelf::resolve(i))
                            {
                                let file = HSTRING::from(path.as_os_str());
                                windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), &file, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                            }
                        }
                        Some(Hit::ShelfDelete(i)) => {
                            crate::shelf::remove(crate::shelf::resolve(i));
                            SHELF_TICK.set(true);
                        }
                        Some(Hit::CalendarOpen) => {
                            let page = w!("https://calendar.google.com/calendar/u/0/r/settings");
                            windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), page, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                        }
                        Some(Hit::CalendarPrev) => {
                            crate::calendar::step_month(-1);
                            CALENDAR_TICK.set(true);
                        }
                        Some(Hit::CalendarNext) => {
                            crate::calendar::step_month(1);
                            CALENDAR_TICK.set(true);
                        }
                        Some(Hit::CalendarToday) => {
                            crate::calendar::go_today();
                            CALENDAR_TICK.set(true);
                        }
                        Some(Hit::CalendarRefresh) => {
                            crate::calendar::refresh();
                            CALENDAR_TICK.set(true);
                        }
                        Some(Hit::CalendarDay(day)) => {
                            crate::calendar::pick(day);
                            CALENDAR_TICK.set(true);
                        }
                        Some(Hit::ShelfReveal(i)) => {
                            if let Some(path) = crate::shelf::all().get(crate::shelf::resolve(i)) {
                                let args = HSTRING::from(format!("/select,\"{}\"", path.display()));
                                windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), w!("explorer.exe"), &args, PCWSTR::null(), SW_SHOWNORMAL);
                            }
                        }
                        Some(Hit::ShelfCopy(i)) => {
                            if let Some(path) = crate::shelf::all().get(crate::shelf::resolve(i)) {
                                crate::clipboard::put_text(hwnd, &path.display().to_string());
                                SHELF_TICK.set(true);
                            }
                        }
                        Some(Hit::ShelfClear) => {
                            crate::shelf::clear();
                            SHELF_TICK.set(true);
                        }
                        Some(Hit::CalendarPaste) => {
                            crate::calendar::connect_from(crate::clipboard::text(hwnd));
                            CALENDAR_TICK.set(true);
                        }
                        Some(Hit::NoteField) => begin_typing(hwnd, Field::Note),
                        Some(Hit::LaunchField) => begin_typing(hwnd, Field::Launch),
                        Some(Hit::AlertSearch) => begin_typing(hwnd, Field::Alerts),
                        Some(Hit::ChatInput) => begin_typing(hwnd, Field::Chat),
                        Some(Hit::PluginPage(i)) => {
                            crate::kit::set_page(i);
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::PluginRemove) => {
                            if let Some(name) = crate::kit::press_remove() {
                                crate::instant::say("Plugin removed", &name, false);
                            }
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::PluginButton(i)) => {
                            crate::kit::press(i, hwnd);
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::TaskField) => begin_typing(hwnd, Field::Tasks),
                        Some(Hit::TaskClear) => {
                            crate::tasks::clear_done();
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::TaskItem(i)) => {
                            task_row(i, false);
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::TaskDelete(i)) => {
                            task_row(i, true);
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::PhoneView(0)) => {
                            end_typing(hwnd);
                            with_island(|i| i.page = dashboard::Page::Files);
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::PhoneView(v)) => {
                            end_typing(hwnd);
                            PHONE_VIEW.set(v - 1);
                            crate::phone::scroll_by(-10_000, 0, 0);
                            with_island(|i| i.page = dashboard::Page::Phone);
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::DashCalendar) => {
                            end_typing(hwnd);
                            with_island(|i| i.page = dashboard::Page::Calendar);
                            CALENDAR_TICK.set(true);
                        }
                        Some(Hit::DashAlerts) => {
                            end_typing(hwnd);
                            with_island(|i| i.page = dashboard::Page::Alerts);
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::PhoneClear) => {
                            crate::phone::clear_kept();
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::PhoneItem(i)) => {
                            phone_row(hwnd, i, PhoneDo::Open);
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::PhoneReveal(i)) => {
                            phone_row(hwnd, i, PhoneDo::Reveal);
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::PhoneCopy(i)) => {
                            phone_row(hwnd, i, PhoneDo::Copy);
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::PhoneDelete(i)) => {
                            phone_row(hwnd, i, PhoneDo::Delete);
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::PhoneToggle) => {
                            crate::phone::set_enabled(!crate::phone::running(), hwnd);
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::PhoneNewCode) => {
                            crate::phone::new_pairing();
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::ChatInstall) => {
                            if let Some(text) = crate::chats::plugin_on_show() {
                                match crate::kit::install(&text) {
                                    Ok(summary) => {
                                        crate::instant::say("Plugin installed", &summary, true);
                                        if !crate::kit::pages().is_empty() {
                                            with_island(|i| i.page = dashboard::Page::Plugin);
                                        }
                                    }
                                    Err(errors) => {
                                        // What is wrong goes back to the assistant, which can send the file again.
                                        let list: Vec<String> = errors.iter().take(8).map(|e| format!("- {e}")).collect();
                                        crate::chats::send(&format!("Lumi could not install that plugin:\n{}\nFix these and send the whole plugin file again in one lumi-plugin block.", list.join("\n")));
                                    }
                                }
                            }
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::ChatCopy) => {
                            if let Some(code) = crate::chats::code_on_show()
                                && crate::clipboard::put_text(hwnd, &code)
                            {
                                crate::chats::note_code_copied();
                            }
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::ChatChip(i)) => {
                            crate::chats::select(i);
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::ChatNew) => {
                            crate::chats::new_chat();
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::ChatPin) => {
                            crate::chats::toggle_pin();
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::ChatDelete) => {
                            crate::chats::delete_selected();
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::AlertRow(i)) => {
                            if let Some(entry) = crate::history::at(i) {
                                crate::notifications::open_app(&entry.notice);
                                end_typing_with(hwnd, false);
                            }
                        }
                        Some(Hit::AlertClear) => {
                            crate::history::clear();
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::AlertSnooze) => {
                            // The list reads the keyboard itself, so a search being typed lets go of it first.
                            end_typing_with(hwnd, false);
                            let picked = crate::quiet::choose_snooze(crate::quiet::snoozed());
                            keep_open_after_list();
                            // Only a press that closed it has a release still to come; a key did not.
                            SWALLOW_UP.set(GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0);
                            if let Some(choice) = picked {
                                SNOOZE.set(Some(choice));
                                TYPING_TICK.set(true);
                            }
                        }
                        Some(Hit::LaunchRow(i)) => {
                            if crate::launcher::state::launch_result(i) {
                                end_typing_with(hwnd, false);
                            }
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::LaunchPin(i)) => {
                            if crate::launcher::state::pin_or_open(i) {
                                end_typing_with(hwnd, false);
                            }
                            TYPING_TICK.set(true);
                        }
                        Some(Hit::Pinned(i)) => {
                            if let Some(target) = crate::launcher::store::pins().get(i) {
                                crate::launcher::launch::open(target);
                                PIN_KICK.set(Some(i));
                                end_typing_with(hwnd, false);
                            }
                        }
                        Some(Hit::AgentNext) => {
                            let tools = crate::agents::snapshot().map_or(0, |s| s.visible().len());
                            with_island(|i| i.agent = if tools > 0 { (i.agent + 1) % tools } else { 0 });
                        }
                        Some(Hit::ClipClear) => {
                            crate::clipboard::clear();
                            CLIP_TICK.set(true);
                        }
                        _ => {
                            let (dx, dy) = (point(x), y as f32 / SCALE.get());
                            let (area, row) = with_island(|i| (i.notice_area_at(dx, dy), i.notice_row_at(dx, dy).and_then(|r| i.notice_rows.get(r).map(|r| r.notice.id))));
                            if area && row.is_none() {
                                // The gaps between rows, and the little island with the count, do nothing.
                            } else if with_island(|i| i.live_click && (!i.expanded() || i.notice_toast_at(dx, dy))) {
                                NOTICE_TARGET.set(row.unwrap_or_else(|| with_island(|i| i.notice_front)));
                                CLICK_SLOT.set(LAST_SLOT.get());
                                LIVE_CLICK.set(true);
                            } else if with_island(|i| i.live_downloads > 0 && !i.expanded()) {
                                with_island(|i| i.hovered = true);
                            }
                        }
                    },
                }
                LRESULT(0)
            }
            WM_SETCURSOR => {
                let mut p = POINT::default();
                if GetCursorPos(&mut p).is_ok()
                    && ScreenToClient(hwnd, &mut p).as_bool()
                    && (live_hit(p.x, p.y).is_some()
                        || with_island(|i| i.live_arrow_at(point(p.x), p.y as f32 / SCALE.get()).is_some() || i.notice_row_at(point(p.x), p.y as f32 / SCALE.get()).is_some()))
                    && let Ok(hand) = LoadCursorW(None, IDC_HAND)
                {
                    SetCursor(Some(hand));
                    return LRESULT(1);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            // Capture can be taken away (another app, the lock screen); end the drag with it.
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                PRESSED.set(None);
                let dragged = DRAG.take();
                if dragged == Some(Hit::ChatGrip) {
                    // The height reached so far is kept even when the drag is cut short.
                    crate::chats::save_height();
                }
                if dragged.is_some() {
                    // CANCELMODE does not release capture by itself when handled here.
                    if msg == WM_CANCELMODE {
                        let _ = ReleaseCapture();
                    }
                    // The pointer may be outside by now; let the notch close if so.
                    track_leave(hwnd);
                }
                LRESULT(0)
            }
            // A right click anywhere on the notch, over a widget or not, pins it open or lets it go.
            // The wheel moves through the AI tools on the Agents page.
            WM_MOUSEWHEEL => {
                let notches = ((wparam.0 >> 16) as i16) as i32;
                let tools = crate::agents::snapshot().map_or(0, |s| s.visible().len());
                // Down is forward. A list scrolls while it can; at its end (or on a page with nothing
                // to scroll) the wheel turns the page, once per flick.
                let step = if notches < 0 { 1 } else { -1 };
                // Over a download chip with several downloads, the wheel scrolls through them.
                if notches != 0 && with_island(|i| !i.expanded() && i.live_downloads > 1) {
                    DL_STEP.set(step);
                    LIVE_HOLD.set(true);
                    return LRESULT(0);
                }
                // Over the live chip while several things are going on, the wheel moves between them.
                if notches != 0 && with_island(|i| !i.expanded() && i.live_count > 1) {
                    LIVE_NAV.set(step);
                    LIVE_HOLD.set(true);
                    return LRESULT(0);
                }
                let turn = with_island(|i| {
                    if !i.expanded() || notches == 0 || (typing() && !matches!(i.page, dashboard::Page::Chats | dashboard::Page::Tasks)) {
                        return false;
                    }
                    let moved = match i.page {
                        dashboard::Page::Agents if tools > 0 => {
                            let next = (i.agent as i32 + step).clamp(0, tools as i32 - 1) as usize;
                            let moved = next != i.agent;
                            i.agent = next;
                            moved
                        }
                        dashboard::Page::Files => {
                            let moved = crate::shelf::scroll_by(step);
                            SHELF_TICK.set(true);
                            moved
                        }
                        dashboard::Page::Plugin => {
                            let pages = crate::kit::pages();
                            let content = pages.get(crate::kit::current().0).map_or(0.0, |p| crate::kit::layout(&p.items).1);
                            let moved = crate::kit::scroll_by(step as f32 * 40.0, content);
                            TYPING_TICK.set(true);
                            moved
                        }
                        dashboard::Page::Tasks => {
                            let count = crate::tasks::ordered().len();
                            let moved = crate::tasks::scroll_by(step, count, dashboard::CLIP_ROWS);
                            TYPING_TICK.set(true);
                            moved
                        }
                        dashboard::Page::Phone => {
                            let count = if PHONE_VIEW.get() == 0 { crate::phone::kept().len() } else { crate::phone::outgoing().len() };
                            let moved = PHONE_VIEW.get() != 2 && crate::phone::scroll_by(step, count, dashboard::CLIP_ROWS);
                            SHELF_TICK.set(true);
                            moved
                        }
                        dashboard::Page::Chats => {
                            let moved = crate::chats::scroll_by(-step);
                            TYPING_TICK.set(true);
                            moved
                        }
                        dashboard::Page::Alerts => {
                            let moved = crate::history::scroll_by(step);
                            TYPING_TICK.set(true);
                            moved
                        }
                        dashboard::Page::Clipboard => {
                            let moved = crate::clipboard::scroll_by(step);
                            CLIP_TICK.set(true);
                            moved
                        }
                        _ => false,
                    };
                    !moved
                });
                let settled = WHEEL_PAGE_AT.get().is_none_or(|t| t.elapsed() > Duration::from_millis(450));
                if turn && settled {
                    let moved = with_island(|i| {
                        // The wheel goes tab to tab: from the calendar it goes on from Home, from the phone from Files.
                        let at = i.page.slot() as i32;
                        let strip = dashboard::Page::strip();
                        // From a page that belongs to a tab (the calendar, the phone), up goes to the tab's own page first.
                        let child = strip.get(at as usize).is_some_and(|p| *p != i.page);
                        let to = if child && step < 0 { at } else { (at + step).clamp(0, strip.len() as i32 - 1) };
                        let was = i.page;
                        i.page = strip[to as usize];
                        i.page != was
                    });
                    if moved {
                        WHEEL_PAGE_AT.set(Some(Instant::now()));
                    }
                }
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                if SWALLOW_RIGHT_UP.take() {
                    return LRESULT(0);
                }
                let (x, y) = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
                if let Some(Hit::Pinned(i)) = live_hit(x, y) {
                    if let Some(target) = crate::launcher::store::pins().get(i) {
                        crate::launcher::store::unpin(target);
                    }
                    TYPING_TICK.set(true);
                    return LRESULT(0);
                }
                if let Some(Hit::AlertRow(i)) = live_hit(x, y) {
                    if let Some(entry) = crate::history::at(i).filter(|e| !e.notice.app.trim().is_empty()) {
                        end_typing_with(hwnd, false);
                        crate::rules::choose_for_app(&entry.notice.app);
                        keep_open_after_list();
                        // The list closes on a press of either button; its release must not click what is under it.
                        SWALLOW_UP.set(GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0);
                        SWALLOW_RIGHT_UP.set(GetAsyncKeyState(i32::from(VK_RBUTTON.0)) < 0);
                        TYPING_TICK.set(true);
                    }
                    return LRESULT(0);
                }
                // On the download chip a right click sends that download away; anywhere else it pins the island.
                if with_island(|i| !i.expanded() && i.live_downloads > 0) {
                    DL_DISMISS.set(true);
                } else {
                    with_island(|i| i.pinned = !i.pinned);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TYPING_TIMER => {
                TYPING_TICK.set(true);
                LRESULT(0)
            }
            WM_KILLFOCUS => {
                // Only the window that has the field loses it by losing the focus: another screen's window being
                // left as a new field begins on a different one must not end that one.
                if !typing() || TYPING_HWND.get() == hwnd.0 as isize {
                    end_typing(hwnd);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_KEYDOWN if typing() => {
                use crate::settings::TextEdit;
                match VIRTUAL_KEY(wparam.0 as u16) {
                    VK_ESCAPE if FIELD.get() == Field::Launch => {
                        // The first Esc clears what was typed, the next one leaves the field.
                        if crate::launcher::state::query().is_empty() {
                            end_typing(hwnd);
                        } else {
                            type_with(|e| *e = TextEdit::new(""));
                        }
                    }
                    VK_UP | VK_DOWN if FIELD.get() == Field::Launch => {
                        crate::launcher::state::move_selection(if VIRTUAL_KEY(wparam.0 as u16) == VK_UP { -1 } else { 1 });
                        TYPING_TICK.set(true);
                    }
                    VK_RETURN if FIELD.get() == Field::Launch => {
                        if !crate::launcher::state::results().is_empty() && crate::launcher::state::launch_selected() {
                            end_typing_with(hwnd, false);
                        }
                    }
                    VK_ESCAPE => {
                        if FIELD.get() == Field::Search {
                            crate::clipboard::set_query("");
                            CLIP_TICK.set(true);
                        } else if FIELD.get() == Field::Alerts {
                            crate::history::set_query("");
                        } else if matches!(FIELD.get(), Field::Chat | Field::Tasks) {
                            // Esc leaves the field; what was typed is dropped with it.
                        } else {
                            // Leaving a note with Esc keeps what was saved; every other way out saves the edit.
                            type_with(|e| *e = TextEdit::new(&crate::notes::get()));
                        }
                        end_typing(hwnd);
                    }
                    VK_RETURN if FIELD.get() == Field::Search && crate::clipboard::visible_count() == 0 && crate::clipboard::add_snippet(&crate::clipboard::query()) => {
                        // Text that matched nothing was kept as a pinned snippet.
                        crate::clipboard::set_query("");
                        CLIP_TICK.set(true);
                        end_typing(hwnd);
                    }
                    VK_RETURN if FIELD.get() == Field::Tasks => {
                        let text = typing_snapshot().map(|e| e.text()).unwrap_or_default();
                        if crate::tasks::add(&text, crate::schedule::now(), crate::instant::local_offset()) {
                            type_with(|e| *e = TextEdit::new(""));
                            crate::tasks::scroll_by(-10_000, 0, 0);
                        }
                        TYPING_TICK.set(true);
                    }
                    VK_RETURN if FIELD.get() == Field::Chat => {
                        let text = typing_snapshot().map(|e| e.text()).unwrap_or_default();
                        if crate::chats::send(&text) {
                            type_with(|e| *e = TextEdit::new(""));
                        }
                        TYPING_TICK.set(true);
                    }
                    VK_RETURN => end_typing(hwnd),
                    VK_BACK => type_with(TextEdit::backspace),
                    VK_DELETE => type_with(TextEdit::delete),
                    VK_LEFT => type_with(TextEdit::left),
                    VK_RIGHT => type_with(TextEdit::right),
                    VK_HOME => type_with(TextEdit::home),
                    VK_END => type_with(TextEdit::end),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_CHAR if typing() => {
                match wparam.0 as u32 {
                    0x01 => type_with(crate::settings::TextEdit::select_all),
                    0x16 => {
                        if let Some(text) = crate::clipboard::text(hwnd) {
                            type_with(|e| e.paste(&text));
                        }
                    }
                    unit => {
                        if let Some(c) = char::from_u32(unit).filter(|c| !c.is_control() && !(0xD800..0xE000).contains(&(*c as u32))) {
                            type_with(|e| e.insert(c));
                        }
                    }
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == FULLSCREEN_TIMER => {
                FULLSCREEN_TICK.set(true);
                CHAT_TICK.set(true);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == PEEK_TIMER => {
                PEEK_TICK.set(true);
                LRESULT(0)
            }
            crate::tray::WM_TRAY => {
                match (lparam.0 & 0xffff) as u32 {
                    WM_LBUTTONUP => crate::settings::open(),
                    WM_RBUTTONUP => {
                        let pinned = with_island(|i| i.pinned);
                        if let Some(command) = crate::tray::menu(hwnd, pinned, MANUAL_HIDDEN.get()) {
                            tray_command(hwnd, command);
                        }
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            m if m == crate::tray::taskbar_created() && ACTIVE.get().is_none() => {
                crate::tray::add(hwnd);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == MASCOT_TIMER => {
                let _ = KillTimer(Some(hwnd), MASCOT_TIMER);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == LIVE_TIMER => {
                let _ = KillTimer(Some(hwnd), LIVE_TIMER);
                LIVE_TICK.set(true);
                LRESULT(0)
            }
            WM_INPUT => {
                raw_key(lparam);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            crate::downloads::WM_DOWNLOAD => {
                DOWNLOAD_TICK.set(true);
                LRESULT(0)
            }
            crate::plugins::WM_PLUGIN => {
                CHAT_TICK.set(true);
                LRESULT(0)
            }
            crate::phone::WM_PHONE => {
                CHAT_TICK.set(true);
                LRESULT(0)
            }
            crate::chats::WM_CHAT => {
                CHAT_TICK.set(true);
                LRESULT(0)
            }
            crate::notifications::WM_NOTICE => {
                NOTICE_TICK.set(true);
                LRESULT(0)
            }
            crate::calendar::WM_CALENDAR => {
                CALENDAR_TICK.set(true);
                LRESULT(0)
            }
            crate::agents::WM_AGENTS => {
                AGENTS_TICK.set(true);
                LRESULT(0)
            }
            crate::live::WM_LIVE => {
                LIVE_TICK.set(true);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == WAVE_TIMER => {
                WAVE_TICK.set(true);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == STATS_TIMER => {
                STATS_TICK.set(true);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == CLOCK_TIMER => {
                CLOCK_TICK.set(true);
                arm_clock_timer(hwnd);
                LRESULT(0)
            }
            WM_CLIPBOARDUPDATE => {
                crate::clipboard::on_update(hwnd);
                CLIP_TICK.set(true);
                LRESULT(0)
            }
            WM_MEDIA => {
                MEDIA_TICK.set(true);
                LRESULT(0)
            }
            WM_WEATHER => {
                WEATHER_TICK.set(true);
                LRESULT(0)
            }
            crate::update::WM_UPDATE => {
                UPDATE_TICK.set(true);
                LRESULT(0)
            }
            WM_TIMECHANGE if ACTIVE.get().is_none() => {
                CLOCK_TICK.set(true);
                arm_clock_timer(hwnd);
                wake(hwnd);
                crate::weather::refresh();
                LRESULT(0)
            }
            WM_POWERBROADCAST if ACTIVE.get().is_none() && (wparam.0 == PBT_APMRESUMEAUTOMATIC || wparam.0 == PBT_APMRESUMESUSPEND) => {
                CLOCK_TICK.set(true);
                arm_clock_timer(hwnd);
                wake(hwnd);
                crate::weather::refresh();
                LRESULT(1)
            }
            WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                RELAYOUT.set(true);
                CLOCK_TICK.set(true);
                wake(hwnd);
                // We position the window ourselves, so ignore the suggested rect.
                if msg == WM_DPICHANGED { LRESULT(0) } else { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_HOTKEY if wparam.0 as i32 == HOTKEY_ASK => {
                // A fresh chat on the Chats page, ready to type in.
                crate::chats::fresh_for_asking();
                with_island(|i| {
                    i.page = dashboard::Page::Chats;
                    i.hovered = true;
                    i.hover_lock = false;
                });
                begin_typing(hwnd, Field::Chat);
                wake(hwnd);
                TYPING_TICK.set(true);
                LRESULT(0)
            }
            WM_HOTKEY => {
                // With an island on every screen, the hotkey works the one on the screen the pointer is on.
                if wparam.0 as i32 == HOTKEY_TOGGLE
                    && let Some(k) = extra_under_pointer()
                {
                    with_extra(k, |i, _| {
                        if i.expanded() {
                            (i.hovered, i.pinned, i.hover_lock) = (false, false, true);
                        } else {
                            (i.hovered, i.hover_lock) = (true, false);
                        }
                    });
                    wake(hwnd);
                    return LRESULT(0);
                }
                let open = with_island(|i| i.expanded());
                if wparam.0 as i32 == HOTKEY_TOGGLE && !open {
                    with_island(|i| {
                        i.hovered = true;
                        i.hover_lock = false;
                    });
                    if crate::settings::get().hotkey_search && with_island(|i| i.page == dashboard::Page::Dashboard) {
                        begin_typing(hwnd, Field::Launch);
                    }
                } else {
                    end_typing(hwnd);
                    // The lock keeps the island shut while the pointer is still on it; with the pointer elsewhere there
                    // would be no leave to lift it, and the next hover would not open.
                    let over = pointer_on(hwnd);
                    with_island(|i| {
                        i.hovered = false;
                        i.pinned = false;
                        i.hover_lock = over;
                    });
                }
                wake(hwnd);
                LRESULT(0)
            }
            WM_APP => LRESULT(0),
            crate::launcher::state::WM_LAUNCHER => {
                TYPING_TICK.set(true);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::{BUBBLE_ROOM, Floating};

    extern "system" fn caps_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe {
            if msg == WM_INPUT {
                raw_key(lparam);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }

    /// Presses Caps Lock twice through SendInput, so it flips and comes back:
    /// `cargo test live_caps -- --ignored`.
    #[test]
    #[ignore]
    fn live_caps() {
        unsafe {
            let hinstance: HINSTANCE = GetModuleHandleW(None).unwrap().into();
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(caps_proc),
                hInstance: hinstance,
                lpszClassName: w!("LumiCapsTest"),
                ..Default::default()
            };
            RegisterClassExW(&class);
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("LumiCapsTest"), w!("caps"), WS_POPUP, 0, 0, 1, 1, None, None, Some(hinstance), None).unwrap();
            watch_keyboard(hwnd);
            let before = GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0;

            let press = |down: bool| {
                let flags = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
                let input = INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_CAPITAL, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
                };
                SendInput(&[input], size_of::<INPUT>() as i32);
            };
            let pump = || {
                let mut msg = MSG::default();
                let until = std::time::Instant::now() + std::time::Duration::from_millis(400);
                while std::time::Instant::now() < until {
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            };

            CAPS_EVENT.set(None);
            press(true);
            press(false);
            pump();
            let first = CAPS_EVENT.take();
            press(true);
            press(false);
            pump();
            let second = CAPS_EVENT.take();
            println!("caps before={before} first={first:?} second={second:?}");
            let _ = DestroyWindow(hwnd);
            assert_eq!(first, Some(!before));
            assert_eq!(second, Some(before));
        }
    }

    /// Clicks the real island window the way a mouse does: move, press, release at `(dx, dy)` DIPs from the
    /// notch's middle and top.
    fn click(hwnd: HWND, dx: f32, dy: f32) {
        let scale = SCALE.get();
        let (x, y) = (((CANVAS_W / 2.0 + dx) * scale) as i32, (dy * scale) as i32);
        let at = LPARAM((x as isize & 0xffff) | ((y as isize & 0xffff) << 16));
        unsafe {
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(0)), Some(at));
            SendMessageW(hwnd, WM_LBUTTONDOWN, Some(WPARAM(1)), Some(at));
            SendMessageW(hwnd, WM_LBUTTONUP, Some(WPARAM(0)), Some(at));
        }
    }

    #[test]
    fn opening_the_settings_folds_the_open_island() {
        let hwnd = create().unwrap();
        set_scale(1.0);
        with_island(|i| {
            *i = Island::new(Style::Notch);
            i.hovered = true;
            i.pinned = true;
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let (x, y, _) = crate::dashboard::Floating::Settings.spot();
        click(hwnd, x, y);
        assert!(with_island(|i| !i.expanded()), "the island is shut");
        // The pointer is still on the island, which must not open it again until it has left.
        unsafe {
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(0)), Some(LPARAM(0x0014_0000 | 400)));
        }
        assert!(with_island(|i| !i.expanded()));
    }

    #[test]
    fn closing_an_island_on_another_screen_does_not_quit_the_program() {
        let main = create().unwrap();
        let extra = create_extra().unwrap();
        add_extra(extra, Island::new(Style::Notch), 1.0);
        close_extra(extra);
        unsafe {
            let mut msg = MSG::default();
            assert!(!PeekMessageW(&mut msg, None, WM_QUIT, WM_QUIT, PM_REMOVE).as_bool(), "no quit was posted");
            assert!(!IsWindow(Some(extra)).as_bool(), "the window is gone");
            let _ = DestroyWindow(main);
            // Clear the quit the main window's own destroy posts.
            while PeekMessageW(&mut msg, None, WM_QUIT, WM_QUIT, PM_REMOVE).as_bool() {}
        }
    }

    #[test]
    fn an_island_on_another_screen_has_its_own_state() {
        let main = create().unwrap();
        set_scale(1.0);
        with_island(|i| *i = Island::new(Style::Notch));
        let extra = create_extra().unwrap();
        add_extra(extra, Island::new(Style::Notch), 1.0);
        let at = LPARAM(((CANVAS_W / 2.0) as isize & 0xffff) | (20 << 16));
        unsafe {
            SendMessageW(extra, WM_MOUSEMOVE, Some(WPARAM(0)), Some(at));
        }
        assert_eq!(with_extra(0, |i, _| i.hovered), Some(true), "the pointer is on the other screen's island");
        assert!(with_island(|i| !i.hovered), "the main island does not follow it");
        assert_eq!(ACTIVE.get(), None, "the main island's state is back in place");
        // A click on the extra opens its settings-style actions on its own island: pin it with a right click.
        unsafe {
            SendMessageW(extra, WM_RBUTTONUP, Some(WPARAM(0)), Some(at));
        }
        assert_eq!(with_extra(0, |i, _| i.pinned), Some(true));
        assert!(with_island(|i| !i.pinned));
        // The main island answers for itself too.
        unsafe {
            SendMessageW(main, WM_MOUSEMOVE, Some(WPARAM(0)), Some(at));
        }
        assert!(with_island(|i| i.hovered));
        assert_eq!(with_extra(0, |i, _| i.pinned), Some(true), "and the extra is as it was");
        // Closing an extra window does not end the program.
        unsafe {
            SendMessageW(extra, WM_CLOSE, Some(WPARAM(0)), Some(LPARAM(0)));
            let _ = DestroyWindow(extra);
        }
        remove_extra(extra);
        unsafe {
            let _ = DestroyWindow(main);
        }
    }

    #[test]
    fn a_chip_with_an_action_waits_for_a_click_instead_of_opening_on_hover() {
        let hwnd = create().unwrap();
        set_scale(1.0);
        with_island(|i| {
            *i = Island::new(Style::Notch);
            i.live = Some((300.0, 60.0));
            i.live_click = true;
        });
        LIVE_CLICK.set(false);
        unsafe {
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(0)), Some(LPARAM(0x0014_0000 | 400)));
        }
        assert!(with_island(|i| !i.hovered), "hovering the chip leaves the island shut");
        click(hwnd, 0.0, 20.0);
        assert!(LIVE_CLICK.take(), "a click on it asks for its action");
        with_island(|i| i.live_click = false);
        click(hwnd, 0.0, 20.0);
        assert!(!LIVE_CLICK.take(), "a chip without an action never asks");
    }

    /// A notification chip is for reading: the pointer on it keeps it and does not open the island; a click
    /// opens the app, and its round button closes it.
    #[test]
    fn a_notification_chip_holds_under_the_pointer_and_has_a_close_button() {
        let hwnd = create().unwrap();
        set_scale(1.0);
        with_island(|i| {
            *i = Island::new(Style::Notch);
            i.live = Some((400.0, 62.0));
            i.live_count = 1;
            i.live_click = true;
            i.live_notice = true;
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let at = |dx: f32, dy: f32| {
            let (x, y) = (((CANVAS_W / 2.0 + dx) * SCALE.get()) as i32, (dy * SCALE.get()) as i32);
            LPARAM((x as isize & 0xffff) | ((y as isize & 0xffff) << 16))
        };
        NOTICE_HOVER.set(false);
        unsafe {
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(0)), Some(at(0.0, 30.0)));
        }
        assert!(NOTICE_HOVER.get(), "the pointer on the chip keeps it");
        assert!(with_island(|i| !i.hovered), "and does not open the island");
        LIVE_CLICK.set(false);
        click(hwnd, 0.0, 30.0);
        assert!(LIVE_CLICK.take(), "a click on the chip opens its app");
        let ((x, y), _) = with_island(|i| i.notice_spot()).unwrap();
        LIVE_NAV.set(0);
        click(hwnd, x, y);
        assert_eq!(LIVE_NAV.take(), 4, "the round button closes it");
        unsafe {
            SendMessageW(hwnd, WM_MOUSELEAVE, None, None);
        }
        assert!(!NOTICE_HOVER.get(), "leaving lets it go on its way");
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    #[test]
    fn the_wheel_scrolls_between_downloads_on_the_chip() {
        let hwnd = create().unwrap();
        set_scale(1.0);
        with_island(|i| {
            *i = Island::new(Style::Notch);
            i.live = Some((340.0, 60.0));
            i.live_downloads = 3;
            i.live_count = 1;
        });
        let wheel = |notches: i16| unsafe {
            SendMessageW(hwnd, WM_MOUSEWHEEL, Some(WPARAM((notches as u16 as usize) << 16)), Some(LPARAM(0)));
        };
        wheel(-120);
        assert_eq!(DL_STEP.take(), 1, "down goes to the next download");
        wheel(120);
        assert_eq!(DL_STEP.take(), -1);
        with_island(|i| i.live_downloads = 1);
        wheel(-120);
        assert_eq!(DL_STEP.take(), 0, "one download has nothing to scroll");
        // A right click on the chip sends the download away; it does not pin the island.
        with_island(|i| {
            i.live_downloads = 2;
            i.pinned = false;
        });
        unsafe {
            SendMessageW(hwnd, WM_RBUTTONUP, Some(WPARAM(0)), Some(LPARAM(0)));
        }
        assert!(DL_DISMISS.take());
        assert!(!with_island(|i| i.pinned));
        with_island(|i| i.live_downloads = 0);
        unsafe {
            SendMessageW(hwnd, WM_RBUTTONUP, Some(WPARAM(0)), Some(LPARAM(0)));
        }
        assert!(with_island(|i| i.pinned) && !DL_DISMISS.take(), "elsewhere it pins as ever");
        with_island(|i| i.pinned = false);
        // Hovering the download chip leaves the island shut; a click opens it.
        with_island(|i| {
            i.live_downloads = 2;
            i.hovered = false;
            i.live = Some((340.0, 60.0));
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let mid = |dy: f32| {
            let (x, y) = (((CANVAS_W / 2.0) * SCALE.get()) as i32, (dy * SCALE.get()) as i32);
            LPARAM((x as isize & 0xffff) | ((y as isize & 0xffff) << 16))
        };
        unsafe {
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(0)), Some(mid(10.0)));
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(0)), Some(mid(12.0)));
        }
        assert!(!with_island(|i| i.hovered), "hovering the download chip does not open it");
        click(hwnd, 0.0, 10.0);
        assert!(with_island(|i| i.hovered), "a click opens it");
        LIVE_HOLD.set(false);
    }

    /// Pins and unpins clipboard rows by clicking their pins in the real window, as a person does:
    /// `cargo test clicking_the_pin`.
    #[test]
    fn clicking_the_pin_of_a_clipboard_row_pins_it_and_does_not_crash() {
        let _guard = crate::appdata_lock();
        let dir = std::env::temp_dir().join(format!("lumi-pin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        unsafe { std::env::set_var("APPDATA", &dir) };
        let hwnd = create().unwrap();
        set_scale(1.0);
        crate::clipboard::with_history(|h| {
            *h = crate::clipboard::History::default();
            for t in ["one", "two", "three", "four", "five", "six"] {
                h.push(t, Instant::now());
            }
        });
        with_island(|i| {
            i.hovered = true;
            i.page = dashboard::Page::Clipboard;
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let row = |n: usize| dashboard::clip_row(n);
        // The pin is at the right end of each row.
        let pin = |n: usize| (row(n).x + row(n).w - 12.0, row(n).y + 8.0);
        let texts = || crate::clipboard::snapshot().iter().map(|c| (c.text.clone(), c.pinned)).collect::<Vec<_>>();
        assert_eq!(texts()[1], ("five".to_string(), false));
        let (x, y) = pin(1);
        click(hwnd, x, y);
        assert_eq!(texts()[0], ("five".to_string(), true), "the pinned one moves to the top: {:?}", texts());
        let (x, y) = pin(0);
        click(hwnd, x, y);
        assert!(!texts()[0].1, "and a second click lets it go: {:?}", texts());
        // Pin everything one after another, then a row of the list.
        for _ in 0..6 {
            let (x, y) = pin(3);
            click(hwnd, x, y);
        }
        assert!(texts().iter().any(|t| t.1));
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Searches and launches from the dashboard's search row in the real window, the way a person does:
    /// `cargo test the_search_row`.
    #[test]
    fn the_search_row_types_selects_launches_and_pins() {
        use crate::launcher::{catalog::{Entry, Kind}, state, store};
        let _guard = crate::appdata_lock();
        let hwnd = create().unwrap();
        set_scale(1.0);
        let app = |name: &str, target: &str| Entry { name: name.into(), target: target.into(), kind: Kind::App };
        state::set_entries(vec![app("Notepad", "n.lnk"), app("Notes", "no.lnk"), app("Calculator", "c.lnk")]);
        state::set_query("");
        with_island(|i| {
            *i = Island::new(Style::Notch);
            i.hovered = true;
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let field = dashboard::launch_field(0);
        click(hwnd, field.x + 40.0, field.y + 10.0);
        assert!(launching(), "a click on the field starts typing");
        unsafe {
            for c in ['n', 'o'] {
                SendMessageW(hwnd, WM_CHAR, Some(WPARAM(c as usize)), Some(LPARAM(0)));
            }
        }
        assert_eq!(state::query(), "no");
        assert_eq!(state::results().len(), 2, "Notepad and Notes match");
        let row = dashboard::launch_row(1);
        assert_eq!(live_hit(((CANVAS_W / 2.0 + row.x + 30.0) * SCALE.get()) as i32, ((row.y + 5.0) * SCALE.get()) as i32), Some(Hit::LaunchRow(1)));
        unsafe {
            SendMessageW(hwnd, WM_KEYDOWN, Some(WPARAM(VK_DOWN.0 as usize)), Some(LPARAM(0)));
        }
        assert_eq!(state::selected(), 1);
        let chosen = state::results()[1].target.clone();
        unsafe {
            SendMessageW(hwnd, WM_KEYDOWN, Some(WPARAM(VK_RETURN.0 as usize)), Some(LPARAM(0)));
        }
        assert!(!typing(), "Enter launches and leaves the field");
        assert_eq!(state::query(), "");
        assert_eq!(store::recents().first(), Some(&chosen));

        // Pin the first result from its pin, see the icon, and let it go with a right click.
        click(hwnd, field.x + 40.0, field.y + 10.0);
        unsafe {
            SendMessageW(hwnd, WM_CHAR, Some(WPARAM('c' as usize)), Some(LPARAM(0)));
        }
        let pin = dashboard::launch_row(0);
        click(hwnd, pin.x + pin.w - 10.0, pin.y + 5.0);
        assert!(store::is_pinned("c.lnk"));
        unsafe {
            SendMessageW(hwnd, WM_KEYDOWN, Some(WPARAM(VK_ESCAPE.0 as usize)), Some(LPARAM(0)));
            SendMessageW(hwnd, WM_KEYDOWN, Some(WPARAM(VK_ESCAPE.0 as usize)), Some(LPARAM(0)));
        }
        assert!(!typing(), "the first Esc clears the text, the second leaves");
        let slot = dashboard::pinned_slot(0, 1);
        let (x, y) = (((CANVAS_W / 2.0 + slot.x + 5.0) * SCALE.get()) as i32, ((slot.y + 5.0) * SCALE.get()) as i32);
        assert_eq!(live_hit(x, y), Some(Hit::Pinned(0)));
        unsafe {
            SendMessageW(hwnd, WM_RBUTTONUP, Some(WPARAM(0)), Some(LPARAM((x as isize & 0xffff) | ((y as isize & 0xffff) << 16))));
        }
        assert!(!store::is_pinned("c.lnk"), "a right click on a pinned icon unpins it");
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    /// The Alerts page on the real window: its tab opens it, the search field filters it, Esc clears the
    /// search and Clear empties the list.
    #[test]
    fn the_alerts_tab_opens_the_page_and_its_search_and_clear_work() {
        use crate::{history, notifications::Notice};
        let _guard = crate::appdata_lock();
        let hwnd = create().unwrap();
        set_scale(1.0);
        history::clear();
        history::set_query("");
        let now = Instant::now();
        for (id, title) in [(1, "alpha"), (2, "beta"), (3, "alpine")] {
            history::record(Notice { app: "zzqq".into(), title: title.into(), body: String::new(), id, aumid: String::new() }, now);
        }
        with_island(|i| {
            *i = Island::new(Style::Notch);
            i.hovered = true;
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let card = dashboard::dash_alerts();
        click(hwnd, card.x + card.w / 2.0, card.y + card.h / 2.0);
        assert_eq!(with_island(|i| i.page), dashboard::Page::Alerts, "the alerts card on the dashboard opens the page");
        assert_eq!(history::visible_rows(), 3);
        let field = dashboard::alert_search();
        click(hwnd, field.x + 40.0, field.y + 10.0);
        assert!(alerting(), "a click on the search field starts typing");
        unsafe {
            for c in ['a', 'l', 'p'] {
                SendMessageW(hwnd, WM_CHAR, Some(WPARAM(c as usize)), Some(LPARAM(0)));
            }
        }
        assert_eq!((history::query(), history::visible_count()), ("alp".to_string(), 2), "alpha and alpine");
        unsafe {
            SendMessageW(hwnd, WM_KEYDOWN, Some(WPARAM(VK_ESCAPE.0 as usize)), Some(LPARAM(0)));
        }
        assert!(!typing() && history::query().is_empty(), "Esc clears the search and leaves the field");
        assert_eq!(history::visible_count(), 3);
        let clear = dashboard::alert_clear();
        click(hwnd, clear.x + 10.0, clear.y + 10.0);
        assert_eq!(history::count(), 0, "Clear empties the list");
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    /// The Chats page on the real window: its tab opens it, New starts chats up to five, a chip picks one, Pin
    /// and Delete act on the picked one, and the message field takes the keyboard. Nothing is sent: that would
    /// start Claude.
    #[test]
    fn the_chats_tab_opens_the_page_and_its_buttons_work() {
        let _guard = crate::appdata_lock();
        let hwnd = create().unwrap();
        set_scale(1.0);
        crate::chats::reset_for_tests();
        with_island(|i| {
            *i = Island::new(Style::Notch);
            i.hovered = true;
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let tab = dashboard::tab(dashboard::Page::Chats);
        click(hwnd, tab.x + tab.w / 2.0, tab.y + tab.h / 2.0);
        assert_eq!(with_island(|i| i.page), dashboard::Page::Chats, "the seventh tab opens the page");
        let slot = |i| dashboard::chat_slot(i);
        click(hwnd, slot(0).x + 10.0, slot(0).y + 10.0);
        assert_eq!(crate::chats::count(), 1, "the plus in the first slot starts a chat");
        click(hwnd, slot(1).x + 10.0, slot(1).y + 10.0);
        assert_eq!(crate::chats::count(), 2);
        click(hwnd, slot(0).x + 10.0, slot(0).y + 10.0);
        assert_eq!(crate::chats::with(|s| s.selected_index()), 0, "a chip picks its chat");
        let pin = dashboard::chat_pin();
        click(hwnd, pin.x + 10.0, pin.y + 10.0);
        assert!(crate::chats::with(|s| s.selected().is_some_and(|c| c.pinned)), "Pin pins the chat on show");
        let field = dashboard::chat_input();
        click(hwnd, field.x + 40.0, field.y + 10.0);
        assert!(chatting(), "a click on the field starts typing");
        unsafe {
            SendMessageW(hwnd, WM_KEYDOWN, Some(WPARAM(VK_ESCAPE.0 as usize)), Some(LPARAM(0)));
        }
        assert!(!typing(), "Esc leaves it");
        let del = dashboard::chat_delete();
        click(hwnd, del.x + 10.0, del.y + 10.0);
        assert_eq!(crate::chats::count(), 1, "Delete removes the chat on show");
        for _ in 0..crate::chats::MAX {
            crate::chats::new_chat();
        }
        assert_eq!(crate::chats::count(), crate::chats::MAX);
        let last = dashboard::chat_slot(crate::chats::MAX - 1);
        click(hwnd, last.x + 5.0, last.y + 5.0);
        assert_eq!(crate::chats::with(|s| s.selected_index()), crate::chats::MAX - 1, "the fifth chip picks the fifth chat");
        // The grip drags the page taller and shorter, within limits.
        let card = dashboard::clip_card();
        let grip = dashboard::chat_grip();
        let y = (grip.y + 4.0) as i32;
        unsafe {
            SendMessageW(hwnd, WM_LBUTTONDOWN, Some(WPARAM(1)), Some(LPARAM(((y as isize) << 16) | 300)));
            assert!(resizing(), "pressing the grip starts the drag");
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(1)), Some(LPARAM((((card.y + card.h + 90.0) as isize) << 16) | 300)));
        }
        assert!((dashboard::chat_extra() - 88.0).abs() < 1.0, "{}", dashboard::chat_extra());
        assert!(dashboard::chat_lines() > 5);
        unsafe {
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(1)), Some(LPARAM(((5000isize) << 16) | 300)));
        }
        assert_eq!(dashboard::chat_extra(), dashboard::CHAT_EXTRA_MAX, "it stops at the most");
        unsafe {
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(1)), Some(LPARAM(0x0001_0000 | 300)));
        }
        assert_eq!(dashboard::chat_extra(), 0.0, "and at the usual height");
        unsafe {
            SendMessageW(hwnd, WM_LBUTTONUP, Some(WPARAM(0)), Some(LPARAM(0)));
        }
        assert!(!resizing());
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    /// A list opened from the island closes on the press that picks, and the release of that press must not click
    /// whatever lies under it.
    #[test]
    fn the_release_that_ends_a_list_does_not_click_what_is_under_it() {
        use crate::{history, notifications::Notice};
        let _guard = crate::appdata_lock();
        let hwnd = create().unwrap();
        set_scale(1.0);
        history::clear();
        history::set_query("");
        history::record(Notice { app: "zzqq".into(), title: "t".into(), body: String::new(), id: 1, aumid: String::new() }, Instant::now());
        with_island(|i| {
            *i = Island::new(Style::Notch);
            i.hovered = true;
            i.page = dashboard::Page::Alerts;
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let clear = dashboard::alert_clear();
        SWALLOW_UP.set(true);
        click(hwnd, clear.x + 10.0, clear.y + 10.0);
        assert_eq!(history::count(), 1, "the release that closed a list is not a click");
        assert!(!SWALLOW_UP.get(), "and only that one is dropped");
        click(hwnd, clear.x + 10.0, clear.y + 10.0);
        assert_eq!(history::count(), 0, "the next click works");
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    /// Enter with nothing to open leaves the field as it is, and losing the keyboard drops the search.
    #[test]
    fn enter_with_no_match_keeps_the_field_and_losing_focus_clears_the_search() {
        use crate::launcher::state;
        let _guard = crate::appdata_lock();
        let hwnd = create().unwrap();
        set_scale(1.0);
        state::set_entries(vec![]);
        state::set_query("");
        with_island(|i| {
            *i = Island::new(Style::Notch);
            i.hovered = true;
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let field = dashboard::launch_field(0);
        click(hwnd, field.x + 40.0, field.y + 10.0);
        unsafe {
            for c in ['z', 'z'] {
                SendMessageW(hwnd, WM_CHAR, Some(WPARAM(c as usize)), Some(LPARAM(0)));
            }
            SendMessageW(hwnd, WM_KEYDOWN, Some(WPARAM(VK_RETURN.0 as usize)), Some(LPARAM(0)));
        }
        assert!(launching() && state::query() == "zz", "nothing matched, so Enter changes nothing");
        unsafe {
            SendMessageW(hwnd, WM_KILLFOCUS, Some(WPARAM(0)), Some(LPARAM(0)));
        }
        assert!(!typing());
        assert_eq!(state::query(), "", "the island does not come back later showing an old search");
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    /// Typing into the search row closes an open glance, and a click on it takes the keyboard from the note.
    #[test]
    fn the_search_row_closes_glances_and_takes_the_keyboard_from_the_note() {
        let _guard = crate::appdata_lock();
        let hwnd = create().unwrap();
        set_scale(1.0);
        crate::launcher::state::set_query("");
        with_island(|i| {
            *i = Island::new(Style::Notch);
            i.hovered = true;
            i.glance = Some(Glance::Clock);
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let field = dashboard::launch_field(0);
        click(hwnd, field.x + 40.0, field.y + 10.0);
        unsafe {
            SendMessageW(hwnd, WM_CHAR, Some(WPARAM('n' as usize)), Some(LPARAM(0)));
        }
        assert!(with_island(|i| i.glance.is_none()), "the glance gives way to the results");
        end_typing(hwnd);
        crate::launcher::state::set_query("");

        begin_typing(hwnd, Field::Note);
        assert!(typing() && !launching());
        click(hwnd, field.x + 40.0, field.y + 10.0);
        assert!(launching(), "clicking the search row while a note is typed moves the keyboard to it");
        end_typing(hwnd);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    /// The hotkey opens the island, and with "Hotkey starts search" on it also puts the cursor in the search field.
    #[test]
    fn the_hotkey_starts_the_search_only_when_asked() {
        let _guard = crate::appdata_lock();
        let hwnd = create().unwrap();
        set_scale(1.0);
        let press = |hwnd: HWND| unsafe {
            SendMessageW(hwnd, WM_HOTKEY, Some(WPARAM(HOTKEY_TOGGLE as usize)), Some(LPARAM(0)));
        };
        let fresh = || {
            with_island(|i| {
                *i = Island::new(Style::Notch);
                i.retarget();
            });
            end_typing(hwnd);
        };
        crate::settings::set_for_session(|s| s.hotkey_search = false);
        fresh();
        press(hwnd);
        assert!(with_island(|i| i.expanded()) && !typing(), "off: it only opens");
        crate::settings::set_for_session(|s| s.hotkey_search = true);
        fresh();
        press(hwnd);
        assert!(launching(), "on: the search field has the keyboard");
        press(hwnd);
        assert!(with_island(|i| !i.expanded()) && !typing(), "a second press folds the island and ends the typing");
        crate::settings::set_for_session(|s| s.hotkey_search = false);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    /// The arrows of the live chip, on the real window: the pointer on one lights it without opening the
    /// island, and a click on it asks for the previous or next activity.
    #[test]
    fn the_live_chips_arrows_answer_the_pointer_and_clicks() {
        let hwnd = create().unwrap();
        set_scale(1.0);
        with_island(|i| {
            *i = Island::new(Style::Notch);
            i.live = Some((250.0, 34.0));
            i.live_count = 2;
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let at = |dx: f32, dy: f32| {
            let (x, y) = (((CANVAS_W / 2.0 + dx) * SCALE.get()) as i32, (dy * SCALE.get()) as i32);
            LPARAM((x as isize & 0xffff) | ((y as isize & 0xffff) << 16))
        };
        // The arrows are round buttons outside the notch, beside its ears.
        let ((left, y), _) = with_island(|i| i.live_arrow_spots().map(|(s, r)| (s[0], r))).unwrap();
        let right = -left;
        unsafe {
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(0)), Some(at(right, y)));
        }
        assert_eq!(with_island(|i| (i.arrow_hot, i.hovered)), (1, false), "on the right arrow: lit, and the island stays shut");
        click(hwnd, left, y);
        assert_eq!(LIVE_NAV.take(), -1, "the left arrow asks for the previous one");
        click(hwnd, right, y);
        assert_eq!(LIVE_NAV.take(), 1);
        assert!(LIVE_HOLD.replace(false));
        // The middle of the chip is not an arrow: the island opens as ever (once the pointer has left and
        // come back). One activity has no arrows at all.
        unsafe {
            SendMessageW(hwnd, WM_MOUSELEAVE, None, None);
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(0)), Some(at(0.0, 16.0)));
        }
        // With buttons beside it the pointer has to rest on the notch a moment before it opens.
        assert_eq!(with_island(|i| (i.arrow_hot, i.hovered)), (0, false));
        with_island(|i| i.pointer_moved(Instant::now() + std::time::Duration::from_millis(700)));
        assert!(with_island(|i| i.hovered), "and then it opens");
        with_island(|i| {
            i.hovered = false;
            i.live_count = 1;
        });
        click(hwnd, right, y);
        assert_eq!(LIVE_NAV.take(), 0);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    /// The folder button beside a download chip, on the real window: a click asks to show the file, and the
    /// island does not open under it.
    #[test]
    fn the_folder_button_on_a_download_chip_asks_to_show_the_file() {
        let hwnd = create().unwrap();
        set_scale(1.0);
        with_island(|i| {
            *i = Island::new(Style::Notch);
            i.live = Some((340.0, 56.0));
            i.live_count = 1;
            i.live_downloads = 1;
            i.live_park = true;
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let ((x, y), _) = with_island(|i| i.open_spot()).unwrap();
        LIVE_NAV.set(0);
        click(hwnd, x, y);
        assert_eq!(LIVE_NAV.take(), 5, "the folder button asks for the file to be shown");
        assert!(!with_island(|i| i.hovered), "and the island did not open");
        // The chip's own body is not the button.
        click(hwnd, 0.0, 28.0);
        assert_eq!(LIVE_NAV.take(), 0);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    /// A download chip's arrow that puts it away, and the button that brings it back, on the real window.
    #[test]
    fn a_download_can_be_put_away_and_brought_back_by_clicking_the_buttons() {
        let hwnd = create().unwrap();
        set_scale(1.0);
        with_island(|i| {
            *i = Island::new(Style::Notch);
            i.live = Some((360.0, 56.0));
            i.live_count = 1;
            i.live_park = true;
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let ((x, y), _) = with_island(|i| i.park_spot()).unwrap();
        click(hwnd, x, y);
        assert_eq!(LIVE_NAV.take(), 2, "the arrow puts the download away");
        // Away: the plain notch with a button that brings it back.
        with_island(|i| {
            i.live = None;
            i.live_park = false;
            i.restore = true;
            i.hovered = false;
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let ((x, y), _) = with_island(|i| i.restore_spot()).unwrap();
        click(hwnd, x, y);
        assert_eq!(LIVE_NAV.take(), 3);
        assert!(!with_island(|i| i.hovered), "and the island did not open");
        // The chip now grows and the pointer, still where the button was, is over its body: that is not a hover.
        with_island(|i| {
            i.restore = false;
            i.live = Some((360.0, 56.0));
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        let at = |dx: f32, dy: f32| {
            let (px, py) = (((CANVAS_W / 2.0 + dx) * SCALE.get()) as i32, (dy * SCALE.get()) as i32);
            LPARAM((px as isize & 0xffff) | ((py as isize & 0xffff) << 16))
        };
        unsafe {
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(0)), Some(at(x, y)));
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(0)), Some(at(x + 1.0, y)));
        }
        assert!(!with_island(|i| i.hovered), "the pointer over the new chip does not open the island");
        // Once the pointer has left, hovering works as ever.
        unsafe {
            SendMessageW(hwnd, WM_MOUSELEAVE, None, None);
            SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(0)), Some(at(0.0, 10.0)));
        }
        assert!(with_island(|i| i.hovered));
        with_island(|i| {
            i.hovered = false;
            i.live = None;
            i.retarget();
            i.w.snap();
            i.h.snap();
        });
        with_island(|i| i.restore = false);
        assert!(with_island(|i| i.restore_spot()).is_none());
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    /// Sweeps the pointer over the put-away button from every side, as a person reaches for it.
    #[test]
    fn moving_the_pointer_onto_the_put_away_button_never_opens_the_island() {
        let hwnd = create().unwrap();
        set_scale(1.0);
        for style in [Style::Notch, Style::Pill] {
            with_island(|i| {
                *i = Island::new(style);
                i.live = Some((380.0, 66.0));
                i.live_count = 1;
                i.live_park = true;
                i.retarget();
                i.w.snap();
                i.h.snap();
            });
            let ((bx, by), r) = with_island(|i| i.park_spot()).unwrap();
            let at = |dx: f32, dy: f32| {
                let (x, y) = (((CANVAS_W / 2.0 + dx) * SCALE.get()) as i32, (dy * SCALE.get()) as i32);
                LPARAM((x as isize & 0xffff) | ((y as isize & 0xffff) << 16))
            };
            // From the far right, from below and from above, in small steps, ending in the middle of the button.
            let paths: Vec<Vec<(f32, f32)>> = vec![
                (0..=40).map(|k| (bx + 80.0 - 2.0 * k as f32 - 0.0, by)).collect(),
                (0..=40).map(|k| (bx, by + 60.0 - 1.5 * k as f32)).collect(),
                (0..=40).map(|k| (bx + 40.0 - k as f32, by - 30.0 + 0.75 * k as f32)).collect(),
            ];
            for path in paths {
                unsafe {
                    SendMessageW(hwnd, WM_MOUSELEAVE, None, None);
                }
                for (x, y) in path {
                    unsafe {
                        SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(0)), Some(at(x, y)));
                    }
                    let near = ((x - bx).powi(2) + (y - by).powi(2)).sqrt() <= r + 2.5;
                    let (hot, hovered) = with_island(|i| (i.arrow_hot, i.hovered));
                    if near {
                        assert_eq!((hot, hovered), (2, false), "{style:?} at ({x}, {y}) on the button");
                    }
                    // Wherever the pointer is, once the island has opened it would be a glitch only if it was over the button.
                    assert!(!hovered || !near);
                    if hovered {
                        with_island(|i| i.hovered = false);
                    }
                }
            }
        }
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    #[test]
    fn the_region_covers_the_island_and_its_buttons_only() {
        unsafe {
            let hwnd =
                CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("region test"), WS_POPUP, 0, 0, 1, 1, None, None, None, None)
                    .unwrap();
            for scale in [1.0f32, 1.5] {
                let mut island = Island::new(Style::Notch);
                island.hovered = true;
                island.retarget();
                island.w.snap();
                island.h.snap();
                let mut shapes = vec![island.outline(scale, 2.0)];
                shapes.extend(dashboard::floating_region(CANVAS_W, scale, 2.0, false));
                apply_region(hwnd, &shapes);

                let region = CreateRectRgn(0, 0, 0, 0);
                GetWindowRgn(hwnd, region);
                let inside = |dx: f32, dy: f32| {
                    PtInRegion(region, ((CANVAS_W / 2.0 + dx) * scale) as i32, (dy * scale) as i32).as_bool()
                };

                assert!(inside(0.0, 100.0), "the body at {scale}x");
                for f in Floating::shown(false) {
                    let (cx, cy, r) = f.spot();
                    assert!(inside(cx, cy), "{f:?} centre at {scale}x");
                    if cx.abs() < 300.0 {
                        continue;
                    }
                    // A button swollen by the pointer, or bouncing past it, is still inside.
                    assert!(inside(cx + cx.signum() * r * 1.2, cy), "{f:?} swollen at {scale}x");
                    assert!(!inside(cx + cx.signum() * (r * BUBBLE_ROOM + 8.0), cy), "{f:?} has room to spare at {scale}x");
                }
                // The strips from the body to the buttons, and between the page buttons.
                assert!(inside(dashboard::half() + 20.0, 34.0), "the strip to the gear");
                assert!(!inside(-(dashboard::half() + 48.0), 34.0), "nothing floats left of the notch any more");
                assert!(!inside(dashboard::half() + 39.0, 34.0 + 17.0 * BUBBLE_ROOM + 8.0), "under the gear");

                // With an update waiting, the button under the gear is part of the window too.
                let mut shapes = vec![island.outline(scale, 2.0)];
                shapes.extend(dashboard::floating_region(CANVAS_W, scale, 2.0, true));
                apply_region(hwnd, &shapes);
                GetWindowRgn(hwnd, region);
                let (ux, uy, _) = Floating::Update.spot();
                assert!(inside(ux, uy), "the update button at {scale}x");

                let _ = DeleteObject(region.into());
            }
            let _ = DestroyWindow(hwnd);
        }
    }
}
