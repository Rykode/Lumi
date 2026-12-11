//! Drag and drop for the files shelf: files and folders dropped on the island are parked, and a
//! parked item can be dragged out to any other app.

use std::cell::Cell;
use std::path::PathBuf;

use windows::{
    Win32::{
        Foundation::*,
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL},
            Ole::*,
            SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
        },
        UI::Shell::{BHID_DataObject, DragQueryFileW, HDROP, IShellItem, SHCreateItemFromParsingName},
    },
    core::*,
};

thread_local! {
    /// A drag from the island ended on the island itself.
    static SELF_DROP: Cell<bool> = const { Cell::new(false) };
    /// The island window something is being dragged over (0 for none), so that island stays open on the Files page.
    static OVER_AT: Cell<isize> = const { Cell::new(0) };
    static OVER_RIGHT: Cell<bool> = const { Cell::new(false) };
    /// New items were parked: the main loop reads the shelf again.
    pub static PARKED: Cell<bool> = const { Cell::new(false) };
}

/// Whether the pointer of a drag over the island is on its right half, where the Files page offers sending to the phone.
pub fn over_right_half() -> bool {
    OVER_RIGHT.get()
}

fn note_side(window: isize, pt: &POINTL) {
    let mut r = RECT::default();
    unsafe {
        if windows::Win32::UI::WindowsAndMessaging::GetWindowRect(HWND(window as *mut _), &mut r).is_ok() {
            OVER_RIGHT.set(pt.x >= (r.left + r.right) / 2);
        }
    }
}

/// The island window a drag is over now, as a handle value; 0 when nothing is.
pub fn over_window() -> isize {
    OVER_AT.get()
}

/// The paths in a drag's data, if it carries files.
fn files_in(data: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    let mut out = Vec::new();
    unsafe {
        let Ok(mut medium) = data.GetData(&format) else {
            return out;
        };
        let drop = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        for i in 0..count {
            let len = DragQueryFileW(drop, i, None) as usize;
            let mut buf = vec![0u16; len + 1];
            let n = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
            out.push(PathBuf::from(String::from_utf16_lossy(&buf[..n])));
        }
        ReleaseStgMedium(&mut medium);
    }
    out
}

/// The text in a drag's data, if it carries some.
fn text_in(data: &IDataObject) -> Option<String> {
    let format = FORMATETC { cfFormat: CF_UNICODETEXT.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe {
        let mut medium = data.GetData(&format).ok()?;
        let global = medium.u.hGlobal;
        let p = windows::Win32::System::Memory::GlobalLock(global) as *const u16;
        let text = (!p.is_null()).then(|| {
            // Never past what the drag source gave, whether or not it ended the text.
            let room = windows::Win32::System::Memory::GlobalSize(global) / 2;
            let len = (0..room).take_while(|&i| *p.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
        });
        let _ = windows::Win32::System::Memory::GlobalUnlock(global);
        ReleaseStgMedium(&mut medium);
        text
    }
}

fn carries_text(data: &IDataObject) -> bool {
    let format = FORMATETC { cfFormat: CF_UNICODETEXT.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe { data.QueryGetData(&format) == S_OK }
}

fn carries_files(data: &IDataObject) -> bool {
    let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe { data.QueryGetData(&format) == S_OK }
}

#[implement(IDropTarget)]
struct Target {
    /// The window it belongs to: there is one on every screen.
    window: isize,
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, _pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // Text is taken too on the Phone page while the link is on: it is sent to the phone.
        let files = data.as_ref().is_some_and(|d| carries_files(d) || (crate::phone::running() && crate::window::phone_page_open_on(self.window) && carries_text(d)));
        unsafe { *effect = if files { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        OVER_AT.set(if files { self.window } else { 0 });
        note_side(self.window, _pt);
        Ok(())
    }

    fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, _pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        note_side(self.window, _pt);
        unsafe { *effect = if OVER_AT.get() != 0 { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        OVER_AT.set(0);
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, _pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        note_side(self.window, _pt);
        OVER_AT.set(0);
        SELF_DROP.set(true);
        let paths = data.as_ref().map(files_in).unwrap_or_default();
        // On the Phone page what is dropped is for the phone; anywhere else files are parked.
        // The Files page offers two places while a phone is connected: parked on the left, the phone on the right.
        let to_phone = crate::phone::running() && (crate::window::phone_page_open_on(self.window) || (crate::window::files_page_open_on(self.window) && over_right_half()));
        if to_phone {
            if paths.is_empty() {
                if let Some(text) = data.as_ref().and_then(text_in).filter(|t| !t.trim().is_empty()) {
                    crate::phone::send_text(&text);
                    crate::instant::say("Sent to phone", &text.chars().take(40).collect::<String>(), false);
                    unsafe { *effect = DROPEFFECT_COPY };
                    return Ok(());
                }
            } else {
                crate::phone::add_outgoing(&paths);
                crate::instant::say("Sent to phone", &format!("{} file{}", paths.len(), if paths.len() == 1 { "" } else { "s" }), false);
                unsafe { *effect = DROPEFFECT_COPY };
                return Ok(());
            }
        }
        let added = crate::shelf::add(&paths);
        PARKED.set(true);
        unsafe { *effect = if added > 0 || !paths.is_empty() { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        Ok(())
    }
}

/// Makes the island accept dropped files. Call once the window exists, on the thread that runs its messages.
pub fn accept(hwnd: HWND) {
    unsafe {
        let _ = OleInitialize(None);
        let target: IDropTarget = Target { window: hwnd.0 as isize }.into();
        let _ = RegisterDragDrop(hwnd, &target);
    }
}

/// Stops a window taking drops, before it is destroyed.
pub fn refuse(hwnd: HWND) {
    unsafe {
        let _ = RevokeDragDrop(hwnd);
    }
}

#[implement(IDropSource)]
struct Source;

impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            DRAGDROP_S_CANCEL
        } else if keys.0 & MK_LBUTTON.0 == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Drags `path` out of the island to wherever the pointer is released. Blocks until the drop is
/// done. Returns whether something received it.
pub fn drag_out(path: &std::path::Path) -> bool {
    unsafe {
        let wide = HSTRING::from(path.as_os_str());
        let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&wide, None) else {
            return false;
        };
        let Ok(data) = item.BindToHandler::<_, IDataObject>(None, &BHID_DataObject) else {
            return false;
        };
        let source: IDropSource = Source.into();
        let mut effect = DROPEFFECT_NONE;
        SELF_DROP.set(false);
        let result = DoDragDrop(&data, &source, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK, &mut effect);
        // Let go over the island again: the item was only moved to the top, it was not taken anywhere.
        result == DRAGDROP_S_DROP && effect != DROPEFFECT_NONE && !SELF_DROP.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The data a drag out carries is what a drop reads back: a file and a folder survive the round trip.
    #[test]
    fn the_data_of_a_drag_out_reads_back_as_its_path() {
        unsafe {
            let _ = OleInitialize(None);
        }
        let dir = std::env::temp_dir().join(format!("lumi-dragdrop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("report.txt");
        std::fs::write(&file, "x").unwrap();
        for path in [&file, &dir] {
            let wide = HSTRING::from(path.as_os_str());
            let item: IShellItem = unsafe { SHCreateItemFromParsingName(&wide, None) }.unwrap();
            let data: IDataObject = unsafe { item.BindToHandler(None, &BHID_DataObject) }.unwrap();
            assert!(carries_files(&data));
            // The shell hands back the long form of a path, while the temp folder may be given in its short 8.3
            // form (RUNNER~1 on a build machine), so both are compared as the system resolves them.
            let read: Vec<PathBuf> = files_in(&data).iter().map(|p| std::fs::canonicalize(p).unwrap()).collect();
            assert_eq!(read, vec![std::fs::canonicalize(path).unwrap()]);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
