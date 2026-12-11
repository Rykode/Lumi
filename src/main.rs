// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(test)]
mod notification_spike;
mod agents;
mod alerts;
mod apps;
mod launcher;
mod download_flow;
mod downloads;
mod art_color;
mod atomic;
mod audio;
mod calendar;
mod calendar_feed;
mod chats;
mod claude_usage;
mod clip_image;
mod clipboard;
mod codes;
mod clock;
mod dashboard;
mod dragdrop;
mod gfx;
mod grab;
mod ics;
mod island;
mod json;
mod live;
mod privacy;
mod mascot;
mod media;
mod installer;
mod screens;
mod setup;
mod sha256;
mod update;
mod motion;
mod history;
mod instant;
mod kit;
mod notes;
mod qr;
mod quick;
mod schedule;
mod quiet;
mod rules;
mod phone;
mod picker;
mod plugins;
mod notifications;
mod settings;
mod spectrum;
mod shelf;
mod sound;
mod sqlite;
mod spring;
mod stack;
mod system;
mod sysops;
mod tasks;
mod theme;
mod tray;
mod visibility;
mod weather;
mod window;

use std::time::{Duration, Instant};

/// Tests that point APPDATA at a scratch folder take this first, since the variable is shared by all of them.
#[cfg(test)]
pub fn appdata_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

use windows::{
    Win32::{
        Foundation::HWND,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::*,
};

use gfx::{Gfx, Look, Scene};
use clock::Clock;
use island::{Island, Style};
use motion::Motion;
use window::{
    AGENTS_TICK, UPDATE_TICK, CALENDAR_TICK, CLIP_TICK, DOWNLOAD_TICK, NOTES_TICK, NOTICE_TICK, SHELF_TICK, TYPING_TICK, CLOCK_TICK, FULLSCREEN_TICK, LIVE_TICK, MEDIA_TICK, PEEK_TICK, VIS_TICK, RELAYOUT, SETTINGS_TICK, STATS_TICK, WAVE_TICK, WEATHER_TICK, apply_region, set_stats_timer, set_wave_timer,
    with_island,
};

fn main() -> Result<()> {
    unsafe {
        // Must happen before any window exists.
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
    }
    // The same program is also the installer, the updater and the uninstaller.
    match setup::mode_from_env() {
        setup::Mode::Island => {}
        setup::Mode::Uninstall if setup::running_from(&setup::Target::real()) => {
            // The installed copy cannot delete itself, so a copy in the temp folder does it.
            setup::run_from_temp("lumi-uninstall.exe", "--uninstall");
            return Ok(());
        }
        mode => return installer::run(mode),
    }

    // Only one island at a time. An update that has just closed the old one waits a moment for it to go.
    let _single = match single_instance() {
        Some(guard) => guard,
        None => return Ok(()),
    };
    std::thread::spawn(update::tidy);

    if std::env::args().any(|a| a == "--pill") {
        settings::set_for_session(|s| s.style = Style::Pill);
    }
    let (style, look) = (settings::get().style, settings::get().appearance());
    with_island(|i| *i = island::Island::with_look(style, look));

    let hwnd = window::create()?;
    let (w, h, mut scale) = window::layout(hwnd, top_margin())?;
    window::set_scale(scale);
    let mut gfx = Gfx::new(Some(hwnd), w, h, scale)?;
    gfx.set_look(Look { corner: settings::get().appearance().corner, ..theme::look(settings::get().theme, settings::get().hue) });
    window::arm_clock_timer(hwnd);
    update::init(hwnd);
    if settings::get().check_updates {
        update::start_check();
    }
    let mut clock = Clock::now();
    let mut motion = Motion::new();
    let mut report = weather::current();
    let mut sampler = system::Sampler::default();
    let mut stats = sampler.sample();
    let mut stats_on = false;
    let mut wave_on = false;
    let started = Instant::now();
    weather::start(hwnd);
    let mut media = media::current();
    media::start(hwnd);
    clipboard::start(hwnd);
    live::start(hwnd);
    agents::set_enabled(&settings::get().agents());
    agents::set_limits(settings::get().claude_limits);
    agents::start(hwnd);
    spectrum::start();
    calendar::start(hwnd);
    launcher::state::start_scan(hwnd);
    let mut notes = notes::all();
    let mut shelf = shelf::all();
    phone::clear_after_restart();
    if phone::enabled() {
        phone::start(hwnd);
    }
    dragdrop::accept(hwnd);
    notifications::start(hwnd);
    downloads::set_enabled(settings::get().pop_download);
    downloads::load_folders();
    downloads::start(hwnd);
    let mut was_over = false;
    let mut extra_over: Vec<isize> = Vec::new();
    let mut calendar = calendar::snapshot();
    let mut agents: Option<agents::Snapshot> = None;
    window::watch_keyboard(hwnd);
    tray::add(hwnd);
    window::arm_fullscreen_timer(hwnd);
    chats::set_window(hwnd);
    plugins::set_window(hwnd);
    let mut vis = visibility::Visibility::default();
    let mut shown_now = true;
    let mut live = live::Live::default();
    let mut notices = stack::Stack::default();
    let mut hush = quiet::Hush::default();
    let mut code_copied: Option<Instant> = None;
    // The last frame failed to draw, and when the graphics were last made again.
    let mut retry_draw = false;
    let mut device_lost = false;
    #[cfg(debug_assertions)]
    let mut faked_loss = false;
    let mut last_rebuild = Instant::now().checked_sub(Duration::from_secs(5)).unwrap_or_else(Instant::now);
    // The monitor a full-screen app fills, which hides the island there.
    let mut fs_found: Option<windows::Win32::Graphics::Gdi::HMONITOR> = None;
    // The notification whose code was copied; the tick goes when another takes the chip.
    let mut code_copied_for = 0u32;
    let mut pulse_since: Option<Instant> = None;
    // The download the user scrolled to; otherwise the first going.
    let mut flow = download_flow::Flow::new(Instant::now());
    let mut alerts = alerts::Alerts::default();
    let mut monitor_was = settings::get().monitor;
    let mut keys: (Option<u8>, bool) = (None, false);
    let mut screens = screens::Screens::default();
    let mut screens_key = (false, 0isize, 0usize, 0i32);
    let mut volume_seen = live::volume().2;
    let mut usage = privacy::Usage::default();
    let mut usage_seen = 0;
    // The first reading of the sensors only says what is already in use; no chip for that.
    let mut usage_known = false;
    let mut clips = clipboard::snapshot();
    motion.on_time(&clock.time);

    let mut first = true;
    let mut toast_was = false;
    let mut mascot_sampled = Instant::now();
    let mut last = Instant::now();
    let mut msg = MSG::default();

    unsafe {
        update_region(hwnd, scale);
        with_island(|i| gfx.draw(&Scene { island: i, clock: &clock, report: &report, stats: &stats, media: &media, motion: &motion, clips: &clips, live: live.kind(), sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: (started.elapsed().as_secs_f64() % f64::from(dashboard::WAVE_PERIOD)) as f32 }, scale)).ok();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        'run: loop {
            if with_island(|i| i.animating()) || motion.animating() || screens.animating() {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        break 'run;
                    }
                    dispatch(&msg);
                }
            } else {
                if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                    break 'run;
                }
                dispatch(&msg);
                last = Instant::now(); // don't count idle time as animation time
            }

            let cfg = settings::get();
            let want = (cfg.hotkey.then_some(cfg.hotkey_combo), cfg.esc_closes && with_island(|i| i.expanded()) && !window::typing());
            if want != keys {
                keys = want;
                window::sync_hotkeys(hwnd, want.0, want.1);
            }

            let mut redraw = first || std::mem::take(&mut retry_draw);
            let mut settings_changed = false;
            // The window shape only changes when the island moves or the window is laid out again.
            let mut reshape = first;
            first = false;

            // The mascot blinks and eases by itself: it asks for frames only while it shows and moves, and otherwise
            // for one at its next blink.
            let showing = |i: &Island| !i.mascot_hidden() && i.revealed() > 0.01;
            if settings::get().mascot & 1 == 1 && vis.shown() && (with_island(|i| showing(i)) || screens.any_island(showing)) {
                let now = Instant::now();
                // The CPU is only sampled while the island is open, so a closed island looks now and then for the mascot.
                if mascot_sampled.elapsed() >= Duration::from_secs(2) {
                    mascot_sampled = Instant::now();
                    stats = sampler.sample();
                }
                if mascot::busy(now, &mascot::Config::unpack(settings::get().mascot)) {
                    redraw = true;
                    window::arm_mascot_timer(hwnd, 33);
                } else {
                    window::arm_mascot_timer(hwnd, mascot::next_wake(now).as_millis().min(60_000) as u32);
                }
            }

            if MEDIA_TICK.replace(false) {
                media = media::current();
                // A closed notch redraws on the music timer and spring, so only an open one needs this.
                redraw |= stats_on;
            }

            if SETTINGS_TICK.replace(false) {
                settings_changed = true;
                agents::set_enabled(&settings::get().agents());
                agents::set_limits(settings::get().claude_limits);
                let now = settings::get();
                let margin = with_island(|i| i.top_margin());
                with_island(|i| {
                    i.set_style(now.style);
                    i.set_look(now.appearance());
                });
                // The window sits lower or higher when the style or the pill's gap changes.
                if with_island(|i| i.top_margin()) != margin || with_island(|i| i.style) != now.style || std::mem::replace(&mut monitor_was, now.monitor) != now.monitor {
                    RELAYOUT.set(true);
                }
                // The clock's format and the date may have changed.
                CLOCK_TICK.set(true);
                let look = Look { corner: now.appearance().corner, ..theme::look(now.theme, now.hue) };
                gfx.set_look(look);
                screens.set_look(look);
                screens.each_island(|i| {
                    i.set_style(now.style);
                    i.set_look(now.appearance());
                });
                downloads::set_enabled(now.pop_download);
                // Turning the history off also forgets what it held.
                if !settings::get().clipboard && clipboard::count() > 0 {
                    clipboard::forget_all();
                    CLIP_TICK.set(true);
                }
                redraw = true;
            }

            if FULLSCREEN_TICK.replace(false) || settings_changed {
                let own: Vec<HWND> = std::iter::once(hwnd).chain(screens.list.iter().map(|s| s.hwnd)).collect();
                let found = if settings::get().hide_fullscreen { visibility::full_screen_monitor(&own) } else { None };
                let on = found.is_some_and(|m| m == window::chosen_monitor());
                if found != fs_found {
                    fs_found = found;
                    screens.apply_visibility(vis.manual, fs_found);
                }
                if on != vis.fullscreen {
                    vis.set_fullscreen(on);
                    window::set_peek_timer(hwnd, on);
                }
                // A chosen app maximized in front keeps the notch behind its nudge.
                let hide = apps::hiding_front_app(&[hwnd]);
                screens.each_island(|i| i.app_hide = hide);
                if with_island(|i| std::mem::replace(&mut i.app_hide, hide)) != hide {
                    redraw = true;
                }
            }
            if PEEK_TICK.replace(false) && vis.fullscreen
                && let Some((cursor, monitor)) = visibility::pointer_and_monitor(window::chosen_monitor())
            {
                let bottom = with_island(|i| i.rect().3);
                if !vis.peek && visibility::at_the_top(cursor, monitor, scale) {
                    vis.peek = true;
                } else if vis.peek && !visibility::still_near(cursor, monitor, scale, bottom) {
                    vis.peek = false;
                }
            }
            if VIS_TICK.replace(false) {
                vis.manual = window::MANUAL_HIDDEN.get();
                // The other screens follow the tray's Hide and Show whatever the main island is doing.
                screens.apply_visibility(vis.manual, fs_found);
            }
            let want = vis.shown();
            if want != shown_now {
                shown_now = want;
                window::set_visible(hwnd, want);
                screens.apply_visibility(vis.manual, fs_found);
                redraw |= want;
            }

            if SHELF_TICK.replace(false) || dragdrop::PARKED.replace(false) {
                shelf = shelf::all();
                redraw = true;
            }
            // A file dragged over the island opens it on the Files page, and it closes again after.
            let over_at = dragdrop::over_window();
            let over = over_at == hwnd.0 as isize;
            if over {
                with_island(|i| {
                    i.hovered = true;
                    // On the Phone page a drop is for the phone, so it stays there.
                    if i.page != dashboard::Page::Phone || !phone::running() {
                        i.page = dashboard::Page::Files;
                    }
                });
            } else if was_over {
                with_island(|i| i.hovered = false);
            }
            was_over = over;
            // The same on the island of another screen.
            for (k, s) in screens.list.iter().enumerate() {
                let (here, was) = (over_at == s.hwnd.0 as isize, extra_over.contains(&(s.hwnd.0 as isize)));
                if here {
                    window::with_extra(k, |i, _| {
                        i.hovered = true;
                        i.page = dashboard::Page::Files;
                    });
                } else if was {
                    window::with_extra(k, |i, _| i.hovered = false);
                }
            }
            extra_over = screens.list.iter().map(|s| s.hwnd.0 as isize).filter(|&h| h == over_at).collect();

            if NOTES_TICK.replace(false) {
                notes = notes::all();
                redraw |= stats_on;
            }
            if TYPING_TICK.replace(false) {
                redraw = true;
            }

            if CALENDAR_TICK.replace(false) {
                calendar = calendar::snapshot();
                redraw |= stats_on;
            }
            // An event close by is told about once, checked every minute and when the calendar is read.
            if (CLOCK_TICK.get() || settings_changed) && settings::get().pop_event
                && let Some(kind) = alerts.event(&calendar.events, ics::Moment::now())
            {
                pop(&mut live, hwnd, kind);
                redraw = true;
            }

            if AGENTS_TICK.replace(false) {
                agents = agents::snapshot();
                redraw |= stats_on;
                // A limit nearly used is told about once.
                let used = agents.as_ref().and_then(|s| s.rows.iter().find_map(|r| match &r.limits {
                    Some(Ok(l)) => Some(*l),
                    _ => None,
                }));
                if settings::get().pop_limits
                    && let Some(kind) = used.and_then(|l| alerts.limits(&l))
                {
                    pop(&mut live, hwnd, kind);
                    redraw = true;
                }
            }

            if DOWNLOAD_TICK.replace(false) {
                let on = settings::get().pop_download;
                // A finished download first, then the ones still arriving.
                let mut told = false;
                // Every one that finished, not only the first: they can end in the same second.
                while on && let Some(done) = downloads::take_finished() {
                    mascot::cheer();
                    live.show(live::Kind::Downloaded { name: done.name, bytes: done.bytes, path: done.path.display().to_string() }, Instant::now());
                    redraw = true;
                    told = true;
                }
                if !told && on {
                    redraw |= flow.tick(&mut live, &downloads::active(), Instant::now());
                }
                if redraw && let Some(left) = live.remaining(Instant::now()) {
                    window::arm_live_timer(hwnd, left.as_millis() as u32 + 30);
                }
            }

            // An answer came in, or a second went by: the chats take in replies and let go of old ones, and the
            // page redraws its countdown.
            if window::CHAT_TICK.replace(false) {
                plugins::tick(Instant::now());
                kit::refresh(&stats, &report, &media);
                kit::tick(hwnd);
                for chip in plugins::collect() {
                    live.show(chip, Instant::now());
                    redraw = true;
                }
                // What the phone sent is kept on the Phone page.
                for item in phone::take_received() {
                    match &item {
                        phone::Received::File(path) => {
                            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            instant::say("File from phone", &name, false);
                        }
                        phone::Received::Text(text) => instant::say("Text from phone", &text.chars().take(40).collect::<String>(), false),
                    }
                    phone::keep(item);
                    redraw = true;
                }
                clipboard::clear_private_copy(hwnd, settings::get().clear_private, Instant::now());
                instant::finish_timers(Instant::now(), hwnd);
                let changed = chats::apply_replies() | chats::expire(chats::now_secs());
                redraw |= changed || with_island(|i| i.expanded() && i.page == dashboard::Page::Chats);
            }

            for chip in instant::take_chips() {
                live.show(chip, Instant::now());
                redraw = true;
            }

            if NOTICE_TICK.replace(false) {
                while let Some(notice) = notifications::take() {
                    let (cfg, now) = (settings::get(), Instant::now());
                    // Every notification goes in the history, whatever happens to its pop-up.
                    history::record(notice.clone(), now);
                    sync_hush(&mut hush, &cfg);
                    let effect = rules::effect(&notice);
                    let route = if effect.show { quiet::route(hush.hushed(hour_now(), std::time::SystemTime::now()), cfg.pop_notify) } else { quiet::Route::Skip };
                    match route {
                        quiet::Route::Skip => redraw = true,
                        quiet::Route::Hold => {
                            hush.note_missed();
                            redraw = true;
                        }
                        quiet::Route::Show => {
                            mascot::notice();
                            notices.set_cap(usize::from(cfg.notice_stack), now);
                            let stay = u64::from(cfg.notice_secs) * if effect.important { 3 } else { 1 };
                            notices.push(notice, now, std::time::Duration::from_secs(stay));
                            show_front_notice(hwnd, &mut live, &notices, now);
                            if cfg.notice_pulse > 0 && vis.shown() {
                                pulse_since = Some(now);
                            }
                            if vis.shown() && effect.sound {
                                sound::play(&sound::current());
                            }
                            redraw = true;
                        }
                    }
                }
            }

            // Quiet time or a snooze ending with something missed: one chip says how much.
            sync_hush(&mut hush, &settings::get());
            if let Some(choice) = window::SNOOZE.take() {
                hush.apply(choice, clock::next_local_hour(8), std::time::SystemTime::now());
                redraw = true;
            }
            // The tick is what ends an expired snooze, so what the Snooze button says is read after it.
            let missed = hush.tick(hour_now(), std::time::SystemTime::now());
            let was_snoozed = quiet::snoozed();
            quiet::publish(&hush);
            redraw |= was_snoozed != quiet::snoozed();
            if let Some(count) = missed {
                live.show(live::Kind::Summary { count }, Instant::now());
                redraw = true;
            }

            if LIVE_TICK.replace(false) {
                let (level, muted, seq) = live::volume();
                if seq != volume_seen {
                    volume_seen = seq;
                    // Moving Lumi's own slider in the open dashboard is not news.
                    if settings::get().pop_volume && !with_island(|i| i.expanded()) {
                        live.show(live::Kind::Volume { level, muted }, Instant::now());
                    }
                }
                let (now_usage, seq) = live::privacy();
                if seq != usage_seen {
                    usage_seen = seq;
                    if settings::get().pop_privacy && usage_known {
                        for sensor in now_usage.active() {
                            if usage.app(sensor).is_none() {
                                let app = now_usage.app(sensor).unwrap_or_default().to_string();
                                live.show(live::Kind::Sensor { sensor, app }, Instant::now());
                            }
                        }
                    }
                    usage = now_usage;
                    usage_known = true;
                }
                if let Some(overwrite) = window::INSERT_EVENT.take()
                    && settings::get().pop_insert
                {
                    live.show(live::Kind::Insert(overwrite), Instant::now());
                }
                if let Some(on) = window::CAPS_EVENT.take()
                    && settings::get().pop_caps
                {
                    live.show(live::Kind::Caps(on), Instant::now());
                }
                if let Some(left) = live.remaining(Instant::now()) {
                    window::arm_live_timer(hwnd, left.as_millis() as u32 + 30);
                }
                redraw = true;
            }

            if CLIP_TICK.replace(false) {
                if let Some(text) = clipboard::take_fresh()
                    && settings::get().pop_copy
                {
                    live.show(live::Kind::Copied { preview: clipboard::preview(&text) }, Instant::now());
                    redraw = true;
                    if let Some(left) = live.remaining(Instant::now()) {
                        window::arm_live_timer(hwnd, left.as_millis() as u32 + 30);
                    }
                }
                clips = clipboard::snapshot();
                redraw |= stats_on;
            }

            if WEATHER_TICK.replace(false) {
                report = weather::current();
                redraw = true;
                if settings::get().pop_rain
                    && let weather::Report::Ready(w) = &report
                    && let Some(kind) = alerts.rain(w)
                {
                    pop(&mut live, hwnd, kind);
                }
            }

            if UPDATE_TICK.replace(false) {
                settings::window::redraw();
            }
            let ready = update::available().is_some();
            screens.each_island(|i| i.update_ready = ready);
            if with_island(|i| std::mem::replace(&mut i.update_ready, ready)) != ready {
                // The update button comes or goes, and with it a piece of the window's shape.
                reshape = true;
                redraw = true;
            }

            if CLOCK_TICK.replace(false) {
                clock = Clock::now();
                motion.on_time(&clock.time);
                screens.on_time(&clock.time);
                redraw = true;
            }

            let relaid = RELAYOUT.replace(false);
            if relaid
                && let Ok((w, h, s)) = window::layout(hwnd, top_margin())
                && gfx.resize(w, h, s).is_ok()
            {
                scale = s;
                window::set_scale(s);
                redraw = true;
                reshape = true;
            }

            {
                // One island on every other screen, when asked for.
                let here = window::chosen_monitor();
                let cfg = settings::get();
                let key = (cfg.all_monitors, here.0 as isize, window::monitor_count(), (top_margin() * 4.0) as i32);
                if key != screens_key || relaid {
                    screens_key = key;
                    screens.sync(cfg.all_monitors, here, cfg.style, cfg.appearance(), &clock.time);
                    screens.layout(top_margin());
                    screens.apply_visibility(vis.manual, fs_found);
                    redraw = true;
                    reshape = true;
                }
            }

            let now = Instant::now();
            // The animation speed setting runs every spring faster or slower.
            let dt = (now - last).as_secs_f32() * f32::from(settings::get().speed) / 100.0;
            last = now;

            // A notification stays while the pointer is on it; the timer keeps coming back to renew that.
            let hold = std::time::Duration::from_secs(u64::from(settings::get().notice_secs).max(2));
            if window::NOTICE_HOVER.get() && matches!(live.kind(), Some(live::Kind::Notice(_))) {
                notices.hold(now, hold);
                live.hold(now, hold);
                window::arm_live_timer(hwnd, 500);
            }
            live.prune(now);
            // The notifications whose time is up go, and an older one may come to the front.
            notices.set_cap(usize::from(settings::get().notice_stack), now);
            let front_was = notices.front().map(|f| f.notice.id);
            if !notices.expire(now).is_empty() {
                if notices.front().map(|f| f.notice.id) != front_was {
                    show_front_notice(hwnd, &mut live, &notices, now);
                }
                redraw = true;
            }
            // Wake for whichever of the chips and the notifications ends first.
            if !window::NOTICE_HOVER.get()
                && let Some(left) = [live.remaining(now), notices.remaining(now), code_copied.map(|u| u.saturating_duration_since(now))].into_iter().flatten().min()
            {
                window::arm_live_timer(hwnd, left.as_millis() as u32 + 30);
            }
            if code_copied.is_some_and(|until| now >= until) || (code_copied.is_some() && !matches!(live.kind(), Some(live::Kind::Notice(n)) if n.id == code_copied_for)) {
                code_copied = None;
                redraw = true;
            }
            with_island(|i| i.code_copied = code_copied.is_some());
            // The glow of a notification that just came in fades by the clock.
            let strength = f32::from(settings::get().notice_pulse) / 100.0;
            let glow = pulse_since.map_or(0.0, |at| island::pulse_at(now.saturating_duration_since(at).as_secs_f32()) * strength);
            if pulse_since.is_some_and(|at| now.saturating_duration_since(at) >= island::PULSE) {
                pulse_since = None;
            }
            let pulse_t = pulse_since.map_or(0.0, |at| now.saturating_duration_since(at).as_secs_f32());
            with_island(|i| i.pulse_t = pulse_t);
            if with_island(|i| std::mem::replace(&mut i.pulse, glow) != glow) {
                redraw = true;
            }
            // The arrows of the live chip: a click moves to the next activity, resting on one keeps them all going.
            let nav = window::LIVE_NAV.take();
            match nav {
                0 => {}
                // Put the download away, back to the time notch.
                2 => {
                    flow.put_away(&mut live, now);
                    redraw = true;
                }
                // Show the download on show in its folder.
                5 => {
                    if let Some(live::Kind::Download { path, .. }) = live.kind() {
                        reveal(path);
                    }
                }
                // Copy the code in the notification on show; the tick on the button says it is done.
                6 => {
                    if let Some(live::Kind::Notice(n)) = live.kind()
                        && let Some(code) = codes::find(&format!("{} {}", n.title, n.body))
                        && clipboard::put_text(hwnd, &code)
                    {
                        code_copied = Some(now + std::time::Duration::from_millis(1600));
                        code_copied_for = n.id;
                        window::arm_live_timer(hwnd, 1650);
                        redraw = true;
                    }
                }
                // Close the notification on show, in Windows' list too.
                4 => {
                    close_notice(hwnd, &mut live, &mut notices, window::NOTICE_TARGET.take(), now);
                    redraw = true;
                }
                // Bring it back, as it was last seen.
                3 => {
                    if flow.bring_back(&mut live, &downloads::active(), now) {
                        window::arm_live_timer(hwnd, 2300);
                    }
                    redraw = true;
                }
                dir => redraw |= live.step(dir, now),
            }
            if window::DL_DISMISS.take() {
                redraw |= flow.dismiss(&mut live, &downloads::active(), now);
            }
            // The list of older notifications opens while the pointer is on the chip; rows slide away as they end
            // and come in from the bottom as room is made.
            if with_island(|i| i.live_notice) || notices.moving(now) {
                let rows = notices.rows(now);
                motion.set_notices(window::NOTICE_HOVER.get() && !rows.is_empty());
                let (list_now, others, waiting) = (motion.notices.value, notices.len().saturating_sub(1), notices.waiting());
                let changed = with_island(|i| {
                    let same = i.notice_rows == rows && (i.notice_list - list_now).abs() < 1e-4 && (i.notice_others, i.notice_waiting) == (others, waiting);
                    (i.notice_rows, i.notice_list, i.notice_others, i.notice_waiting) = (rows, list_now, others, waiting);
                    !same
                });
                if changed || notices.moving(now) {
                    reshape = true;
                    redraw = true;
                }
            } else {
                motion.set_notices(false);
                let cleared = with_island(|i| {
                    let had = !i.notice_rows.is_empty() || i.notice_list != 0.0 || i.notice_others != 0;
                    i.notice_rows.clear();
                    (i.notice_list, i.notice_others, i.notice_waiting) = (0.0, 0, 0);
                    had
                });
                if cleared {
                    reshape = true;
                    redraw = true;
                }
            }
            // A click on a chip that has somewhere to go.
            if window::LIVE_CLICK.take() {
                if matches!(live.kind(), Some(live::Kind::Notice(_))) {
                    // Opens the app the notification came from, and clears it: the chip's or a row's.
                    let id = window::NOTICE_TARGET.take();
                    if let Some(n) = notices.find(id) {
                        notifications::open_app(&n);
                        close_notice(hwnd, &mut live, &mut notices, id, now);
                    }
                }
                match live.kind() {
                    Some(live::Kind::Downloaded { path, .. }) => reveal(path),
                    Some(live::Kind::Event { .. }) => open_page(dashboard::Page::Calendar),
                    Some(live::Kind::Limit { .. }) => open_page(dashboard::Page::Agents),
                    Some(live::Kind::Rain { .. }) => open_page(dashboard::Page::Dashboard),
                    Some(live::Kind::Summary { .. }) => open_page(dashboard::Page::Alerts),
                    _ => {}
                }
                redraw = true;
            }
            let dl_step = window::DL_STEP.take();
            if dl_step != 0 {
                redraw |= flow.scroll(&mut live, &downloads::active(), dl_step, now);
            }
            if live.parked() && downloads::active().is_empty() {
                live.unpark();
            }
            if window::LIVE_HOLD.replace(false) && live.active(now) {
                live.hold(now, std::time::Duration::from_millis(2500));
                window::arm_live_timer(hwnd, 2600);
            }
            let showing = live.active(now);
            motion.set_live(showing);
            let sensors = if settings::get().pop_privacy { usage.active() } else { Vec::new() };
            let animating = with_island(|i| sync_island(i, &live, &media, sensors.len(), showing, now, dt));
            // The pill under an open island is part of the window's shape: it comes and goes without the body moving.
            let toast = with_island(|i| i.notice_toast().is_some()) || (0..screens.list.len()).any(|k| window::with_extra(k, |i, _| i.notice_toast().is_some()).unwrap_or(false));
            if toast != toast_was {
                toast_was = toast;
                reshape = true;
            }

            let expanded = with_island(|i| i.expanded());
            // Open on any screen: the numbers and waves keep going for it.
            let open_anywhere = expanded || screens.any_island(Island::expanded);
            motion.set_open(expanded);
            motion.set_sources(with_island(|i| i.sources_open));
            // An AI tool working: its colour, a wave beside the closed notch and the room for it.
            let working = if settings::get().agent_glow { agents::working() } else { None };
            motion.set_working(working.is_some());
            let room = working.is_some() || motion.working.value > 0.005;
            let colour = working.map(agents::Provider::color);
            let apply = |i: &mut Island| {
                if let Some(c) = colour {
                    i.agent_color = c;
                }
                i.agent_room = room;
            };
            with_island(apply);
            screens.each_island(apply);
            let page = with_island(|i| i.page);
            motion.set_page(page);
            // Keep the Agents page on a tool that exists.
            let tools = agents.as_ref().map_or(0, |s| s.visible().len());
            let agent = with_island(|i| {
                i.agent = i.agent.min(tools.saturating_sub(1));
                i.agent
            });
            motion.set_agent(agent);
            agents::set_watching((expanded && page == dashboard::Page::Agents) || screens.any_island(|i| i.expanded() && i.page == dashboard::Page::Agents));
            let (hover, pressed) = window::pointer_targets();
            motion.bubbles.aim(hover, pressed);
            let searching = !launcher::state::query().trim().is_empty();
            let (selected, pinned) = (launcher::state::selected(), launcher::store::pin_count());
            motion.follow_launcher(searching, selected, pinned);
            motion.set_focus(window::launching());
            if let Some(i) = window::PIN_KICK.take() {
                motion.kick_pin(i);
                redraw = true;
            }
            if open_anywhere != stats_on {
                stats_on = open_anywhere;
                set_stats_timer(hwnd, open_anywhere);
                // Sampling on both edges keeps a CPU baseline, so it never opens at a made-up 0%.
                if open_anywhere {
                    sampler.reopen();
                }
                stats = sampler.sample();
                redraw = open_anywhere || redraw;
            }
            // The wave moves only while it is on screen and music is playing.
            let playing = media.active && media.playing;
            motion.set_music(playing && settings::get().music);
            // The waves listen to the music only while they are on screen.
            spectrum::set_active(playing && settings::get().music && !stats_on);
            // The audio sources are read only while the volume glance is open.
            media::watch_audio(with_island(|i| {
                i.source_rows = media.sources.len().clamp(1, dashboard::MAX_SOURCES);
                i.glance == Some(dashboard::Glance::Music)
            }));
            if stats_on {
                motion.set_playing(playing);
            } else {
                motion.park_wave();
            }
            // Something moves while music plays: the wave when open, the bars when collapsed.
            // Closed, the wave timer only serves the notch's bars, which the music setting can turn off.
            // A download chip keeps its bar moving, so it redraws on the same timer.
            let downloading = (live.active(Instant::now()) && matches!(live.kind(), Some(live::Kind::Download { .. }))) || with_island(|i| i.restore);
            let moving_music = (playing && (stats_on || settings::get().music)) || downloading || working.is_some() || notices.moving(now) || pulse_since.is_some();
            if moving_music != wave_on {
                wave_on = moving_music;
                set_wave_timer(hwnd, wave_on);
            }
            if WAVE_TICK.replace(false) && wave_on {
                redraw = true;
            }
            if STATS_TICK.replace(false) && stats_on {
                stats = sampler.sample();
                // The volume can change from the keyboard while the glance is open.
                if with_island(|i| i.glance == Some(dashboard::Glance::Music)) {
                    media::poll();
                }
                redraw = true;
            }
            let moving = motion.animating();
            if moving {
                motion.step(dt);
            }

            let typing = window::typing_snapshot();
            let (updating, wave_time) = (animating || moving || redraw, (started.elapsed().as_secs_f64() % f64::from(dashboard::WAVE_PERIOD)) as f32);
            // The islands on the other screens, each as far along as its own state is.
            for k in 0..screens.list.len() {
                let busy = window::with_extra(k, |i, _| sync_island(i, &live, &media, sensors.len(), showing, now, dt)).unwrap_or(false);
                let (open, page, agent) = window::with_extra(k, |i, _| (i.expanded(), i.page, i.agent.min(tools.saturating_sub(1)))).unwrap_or((false, dashboard::Page::Dashboard, 0));
                let (hover, pressed) = window::extra_targets(k);
                let screen = &mut screens.list[k];
                screen.motion.set_live(showing);
                screen.motion.set_open(open);
                screen.motion.set_working(working.is_some());
                let sources = window::with_extra(k, |i, _| i.sources_open).unwrap_or(false);
                screen.motion.set_sources(sources);
                screen.motion.set_page(page);
                screen.motion.set_agent(agent);
                screen.motion.bubbles.aim(hover, pressed);
                screen.motion.follow_launcher(searching, selected, pinned);
                screen.motion.set_music(playing && settings::get().music);
                if stats_on {
                    screen.motion.set_playing(playing);
                } else {
                    screen.motion.park_wave();
                }
                let moving = screen.motion.animating();
                if moving {
                    screen.motion.step(dt);
                }
                if busy || moving || updating || screen.dirty {
                    let hwnd_k = screen.hwnd;
                    let scale_k = screen.scale;
                    if (busy || reshape || screen.dirty)
                        && let Some(shapes) = window::with_extra(k, |i, _| region_of(i, scale_k))
                    {
                        apply_region(hwnd_k, &shapes);
                    }
                    let mut failed = screens.list[k].lost;
                    if failed && last_rebuild.elapsed() >= Duration::from_secs(1) {
                        last_rebuild = Instant::now();
                        failed = !screens.recover(k, top_margin());
                    }
                    let screen = &screens.list[k];
                    if !failed {
                    window::with_extra(k, |i, _| {
                        let scene = Scene { island: i, clock: &clock, report: &report, stats: &stats, media: &media, motion: &screen.motion, clips: &clips, live: live.kind(), sensors: &sensors, agents: agents.as_ref(), calendar: Some(&calendar), notes: &notes, shelf: &shelf, dropping: over_at == screen.hwnd.0 as isize, typing: if window::typing_owner() == screen.hwnd.0 as isize { typing.as_ref() } else { None }, time: wave_time };
                        failed = screen.gfx.draw(&scene, scale_k).is_err();
                    });
                    }
                    // The device of this screen's window is made again, and it draws again at the next turn.
                    screens.list[k].lost = failed;
                    screens.list[k].dirty = failed;
                    if failed {
                        retry_draw = true;
                        window::arm_live_timer(hwnd, 400);
                    }
                }
            }
            if animating || moving || redraw {
                if animating || reshape {
                    update_region(hwnd, scale);
                }
                // With no usable device the graphics are made again (once a second) before anything is drawn.
                if device_lost && last_rebuild.elapsed() >= Duration::from_secs(1) {
                    last_rebuild = Instant::now();
                    if let Some(s) = rebuild_gfx(hwnd, &mut gfx) {
                        device_lost = false;
                        scale = s;
                        window::set_scale(s);
                    }
                }
                let drawn = if device_lost { Err(Error::from(windows::Win32::Foundation::E_FAIL)) } else { with_island(|i| {
                    let scene = Scene { island: i, clock: &clock, report: &report, stats: &stats, media: &media, motion: &motion, clips: &clips, live: live.kind(), sensors: &sensors, agents: agents.as_ref(), calendar: Some(&calendar), notes: &notes, shelf: &shelf, dropping: over, typing: typing.as_ref(), time: (started.elapsed().as_secs_f64() % f64::from(dashboard::WAVE_PERIOD)) as f32 };
                    gfx.draw(&scene, scale)
                }) };
                // A debug build can be made to lose its device once, to try the way back (LUMI_FAKE_DEVICE_LOSS=<seconds>).
                #[cfg(debug_assertions)]
                let drawn = match std::env::var("LUMI_FAKE_DEVICE_LOSS").ok().and_then(|s| s.parse::<u64>().ok()) {
                    Some(after) if !faked_loss && started.elapsed().as_secs() >= after => {
                        faked_loss = true;
                        Err(Error::from(windows::Win32::Foundation::E_FAIL))
                    }
                    _ => drawn,
                };
                // A drawing error (the graphics device was reset or removed: a driver update, a hung GPU, a
                // remote session) is not the end: the device is made again and the frame drawn once more.
                if drawn.is_err() {
                    device_lost = true;
                    retry_draw = true;
                    // Wakes the loop again soon, or nothing would draw until something else happened.
                    window::arm_live_timer(hwnd, 400);
                }
            }
        }
    }
    tray::remove(hwnd);
    Ok(())
}

/// Makes the main island's graphics again: the old swap chain has to be gone before the window can have a new one.
fn rebuild_gfx(hwnd: HWND, gfx: &mut Gfx) -> Option<f32> {
    let placeholder = Gfx::new(None, 8, 8, 1.0).ok()?;
    drop(std::mem::replace(gfx, placeholder));
    let (w, h, scale) = window::layout(hwnd, top_margin()).ok()?;
    let mut fresh = Gfx::new(Some(hwnd), w, h, scale).ok()?;
    fresh.set_look(Look { corner: settings::get().appearance().corner, ..theme::look(settings::get().theme, settings::get().hue) });
    *gfx = fresh;
    Some(scale)
}

fn dispatch(msg: &MSG) {
    unsafe {
        let _ = TranslateMessage(msg);
        DispatchMessageW(msg);
    }
}

/// Holds a named mutex for as long as the island runs; `None` when another island has it.
fn single_instance() -> Option<windows::Win32::Foundation::HANDLE> {
    use std::time::Duration;
    use windows::Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::CreateMutexW,
    };
    for _ in 0..15 {
        unsafe {
            // A second name lets a test copy run beside the real one (LUMI_INSTANCE=test).
            let name = windows::core::HSTRING::from(format!("Local\\LumiIsland{}", std::env::var("LUMI_INSTANCE").unwrap_or_default()));
            let mutex = CreateMutexW(None, false, &name).ok()?;
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return Some(mutex);
            }
            let _ = CloseHandle(mutex);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    None
}

fn top_margin() -> f32 {
    with_island(|i| i.top_margin())
}

/// Shows the newest notification as the chip for the rest of its time, or ends the chip when none is left.
fn show_front_notice(hwnd: HWND, live: &mut live::Live, notices: &stack::Stack, now: Instant) {
    match notices.front() {
        Some(front) => {
            let left = front.until.map_or(std::time::Duration::from_secs(5), |u| u.saturating_duration_since(now));
            live.show_for(live::Kind::Notice(front.shown()), now, left);
            window::arm_live_timer(hwnd, left.as_millis() as u32 + 30);
        }
        None => live.drop_notice(now),
    }
}

/// Dismisses a notification here and in Windows' own list; the chip changes only when it was the one on it.
fn close_notice(hwnd: HWND, live: &mut live::Live, notices: &mut stack::Stack, id: u32, now: Instant) {
    let front_was = notices.front().map(|f| f.notice.id);
    let ids = notices.ids(id);
    if notices.dismiss(id, now).is_some() {
        ids.into_iter().for_each(notifications::remove_from_windows);
        if notices.front().map(|f| f.notice.id) != front_was {
            show_front_notice(hwnd, live, notices, now);
        }
    }
}

/// Builds the outline first so SetWindowRgn runs outside the borrow; it re-enters the window procedure.
fn update_region(hwnd: HWND, scale: f32) {
    let shapes = with_island(|i| region_of(i, scale));
    apply_region(hwnd, &shapes);
}

/// The outline of what is clickable in an island's window.
fn region_of(i: &Island, scale: f32) -> Vec<Vec<(f32, f32)>> {
    // A little extra room under the body so its rippling bottom edge is not cut off.
    // While an AI tool's wave shows, the window reaches a little further out round the notch to hold it.
    let room = if i.agent_room { 14.0 * scale } else { 0.0 };
    let mut shapes = vec![i.outline(scale, 2.0 + island::WAVE_ROOM * i.look.wave.max(1.0) * scale + room)];
    shapes.extend(i.hot_zone(scale));
    shapes.extend(i.live_arrow_region(scale, 2.0));
    shapes.extend(i.notice_list_region(scale));
    shapes.extend(i.notice_toast_region(scale));
    if i.floating() > 0.0 {
        shapes.extend(dashboard::floating_region(island::CANVAS_W, scale, 2.0, i.update_ready));
    }
    shapes
}

/// Gives the hush the quiet hours from the settings.
fn sync_hush(hush: &mut quiet::Hush, cfg: &settings::Settings) {
    hush.set_quiet(cfg.quiet_on.then_some((cfg.quiet_from as u8, cfg.quiet_until as u8)));
}

/// The local hour, 0 to 23.
fn hour_now() -> u8 {
    (clock::local_minutes() / 60) as u8
}

/// Brings an island up to date with what is going on, and moves it a step. Returns whether it was moving.
fn sync_island(i: &mut Island, live: &live::Live, media: &media::Media, sensors: usize, showing: bool, now: Instant, dt: f32) -> bool {
    i.sensors = sensors;
    i.player = media.active;
    i.live = if showing { live.size(i.closed_size()) } else { None };
    i.live_count = if showing { live.count(now) } else { 0 };
    i.live_click = showing && matches!(live.kind(), Some(live::Kind::Downloaded { .. } | live::Kind::Event { .. } | live::Kind::Limit { .. } | live::Kind::Rain { .. } | live::Kind::Notice(_) | live::Kind::Summary { .. }));
    i.live_notice = showing && matches!(live.kind(), Some(live::Kind::Notice(_)));
    i.notice_code = showing && matches!(live.kind(), Some(live::Kind::Notice(n)) if codes::find(&format!("{} {}", n.title, n.body)).is_some());
    i.notice_front = match live.kind() {
        Some(live::Kind::Notice(n)) if showing => n.id,
        _ => 0,
    };
    i.live_downloads = match live.kind() {
        Some(live::Kind::Download { count, .. }) if showing => *count,
        _ => 0,
    };
    i.live_index = live.index(now);
    i.live_park = showing && live.download_on_show(now);
    i.restore = live.parked() && !downloads::active().is_empty();
    i.restore_paused = i.restore && downloads::active().iter().all(|d| d.paused);
    i.restore_fraction = if i.restore { downloads::active().first().and_then(downloads::Item::fraction) } else { None };
    if i.side_buttons().is_empty() {
        i.arrow_hot = 0;
    }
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
}

/// Shows a chip now and sets the timer that ends it.
fn pop(live: &mut live::Live, hwnd: HWND, kind: live::Kind) {
    let now = Instant::now();
    live.show(kind, now);
    if let Some(left) = live.remaining(now) {
        window::arm_live_timer(hwnd, left.as_millis() as u32 + 30);
    }
}

/// Shows a file in its folder in Explorer, with the file selected.
fn reveal(path: &str) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
}

/// Opens the island on a page.
fn open_page(page: dashboard::Page) {
    // On the screen whose chip was clicked.
    window::with_last(|i| {
        i.page = page;
        i.hovered = true;
        i.hover_lock = false;
    });
}
