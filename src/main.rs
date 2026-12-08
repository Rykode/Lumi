// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gfx;
mod island;
mod spring;
mod window;

use std::time::Instant;

use windows::{
    Win32::{
        Foundation::HWND,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::*,
};

use gfx::Gfx;
use window::{RELAYOUT, apply_region, with_island};

fn main() -> Result<()> {
    unsafe {
        // Must happen before any window exists.
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
    }

    let hwnd = window::create()?;
    let (w, h, mut scale) = window::layout(hwnd)?;
    let mut gfx = Gfx::new(hwnd, w, h, scale)?;

    let mut first = true;
    let mut last = Instant::now();
    let mut msg = MSG::default();

    unsafe {
        // Draw once before showing so there's no blank flash.
        update_region(hwnd, scale);
        with_island(|i| gfx.draw(i, scale))?;
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        'run: loop {
            if with_island(|i| i.animating()) {
                // Animating: pump messages without blocking, then draw at vsync.
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        break 'run;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            } else {
                // Idle: sleep until a message arrives. Zero CPU while at rest.
                if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                    break 'run;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                last = Instant::now(); // don't count idle time as animation time
            }

            let mut redraw = first;
            first = false;

            if RELAYOUT.replace(false)
                && let Ok((w, h, s)) = window::layout(hwnd)
                && gfx.resize(w, h, s).is_ok()
            {
                scale = s;
                redraw = true;
            }

            let now = Instant::now();
            let dt = (now - last).as_secs_f32();
            last = now;

            let animating = with_island(|i| {
                i.retarget();
                let was = i.animating();
                if was {
                    i.step(dt);
                    if !i.animating() {
                        i.w.snap();
                        i.h.snap();
                    }
                }
                was
            });

            if animating || redraw {
                update_region(hwnd, scale);
                with_island(|i| gfx.draw(i, scale))?;
            }
        }
    }
    Ok(())
}

/// Compute the pill shape under the borrow, then call Win32 outside it, because
/// SetWindowRgn sends messages that re-enter the window procedure.
fn update_region(hwnd: HWND, scale: f32) {
    let (rect, radius) = with_island(|i| (scaled(i.rect(), scale), i.radius() * scale));
    apply_region(hwnd, rect, radius);
}

fn scaled(r: (f32, f32, f32, f32), s: f32) -> (f32, f32, f32, f32) {
    (r.0 * s, r.1 * s, r.2 * s, r.3 * s)
}
