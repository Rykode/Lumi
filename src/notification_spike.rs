use windows::{
    Foundation::TypedEventHandler,
    UI::Notifications::{
        Management::{UserNotificationListener, UserNotificationListenerAccessStatus},
        NotificationKinds,
    },
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
};

fn dump(n: &windows::UI::Notifications::UserNotification) {
    let id = n.Id().map(|v| v.to_string()).unwrap_or_else(|e| format!("ERR {e:?}"));
    let app = match n.AppInfo() {
        Ok(a) => a.DisplayInfo().and_then(|d| d.DisplayName()).map(|s| s.to_string_lossy()).unwrap_or_else(|e| format!("ERR {e:?}")),
        Err(e) => format!("ERR {e:?}"),
    };
    let created = n.CreationTime().map(|t| t.universal_time).unwrap_or(-1);
    let mut texts = vec![];
    match n.Notification().and_then(|x| x.Visual()).and_then(|v| v.Bindings()) {
        Ok(bs) => {
            for b in bs {
                if let Ok(els) = b.GetTextElements() {
                    for e in els {
                        texts.push(e.Text().map(|s| s.to_string_lossy()).unwrap_or_default());
                    }
                }
            }
        }
        Err(e) => texts.push(format!("ERR {e:?}")),
    }
    println!("  id={id} app={app:?} created(ticks)={created} text={texts:?}");
}

#[test]
#[ignore]
fn user_notification_listener_spike() {
    unsafe {
        let r = RoInitialize(RO_INIT_MULTITHREADED);
        println!("RoInitialize: {r:?}");
    }

    let listener = match UserNotificationListener::Current() {
        Ok(l) => {
            println!("Current(): OK");
            l
        }
        Err(e) => {
            println!("Current(): ERR {e:?} (hresult 0x{:08X})", e.code().0 as u32);
            return;
        }
    };

    match listener.GetAccessStatus() {
        Ok(s) => println!("GetAccessStatus() before request: {s:?}"),
        Err(e) => println!("GetAccessStatus(): ERR {e:?} (0x{:08X})", e.code().0 as u32),
    }

    let status = match listener.RequestAccessAsync().and_then(|op| op.join()) {
        Ok(s) => {
            println!("RequestAccessAsync(): {s:?}");
            Some(s)
        }
        Err(e) => {
            println!("RequestAccessAsync(): ERR {e:?} (0x{:08X})", e.code().0 as u32);
            None
        }
    };

    match listener.GetAccessStatus() {
        Ok(s) => println!("GetAccessStatus() after request: {s:?}"),
        Err(e) => println!("GetAccessStatus(): ERR {e:?} (0x{:08X})", e.code().0 as u32),
    }

    match listener.GetNotificationsAsync(NotificationKinds::Toast).and_then(|op| op.join()) {
        Ok(list) => {
            println!("GetNotificationsAsync(Toast): OK, count={}", list.Size().unwrap_or(0));
            for n in list {
                dump(&n);
            }
        }
        Err(e) => println!("GetNotificationsAsync(Toast): ERR {e:?} (0x{:08X})", e.code().0 as u32),
    }

    if status != Some(UserNotificationListenerAccessStatus::Allowed) {
        println!("not Allowed, still trying NotificationChanged subscription");
    }
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let token = listener.NotificationChanged(&TypedEventHandler::new(move |_, args: windows::core::Ref<'_, windows::UI::Notifications::UserNotificationChangedEventArgs>| {
        if let Some(a) = args.as_ref() {
            let _ = tx.send(format!("kind={:?} id={:?}", a.ChangeKind(), a.UserNotificationId()));
        }
        Ok(())
    }));
    match token {
        Ok(t) => {
            println!("NotificationChanged subscribe: OK token={t}");
            let wait: u64 = std::env::var("SPIKE_WAIT").ok().and_then(|v| v.parse().ok()).unwrap_or(20);
            println!("waiting {wait}s for events");
            let end = std::time::Instant::now() + std::time::Duration::from_secs(wait);
            while let Some(left) = end.checked_duration_since(std::time::Instant::now()) {
                match rx.recv_timeout(left) {
                    Ok(m) => println!("EVENT: {m}"),
                    Err(_) => break,
                }
            }
            println!("done waiting");
            let _ = listener.RemoveNotificationChanged(t);
        }
        Err(e) => println!("NotificationChanged subscribe: ERR {e:?} (0x{:08X})", e.code().0 as u32),
    }

    println!("polling GetNotificationsAsync every 300ms");
    let wait: u64 = std::env::var("SPIKE_WAIT").ok().and_then(|v| v.parse().ok()).unwrap_or(20);
    let start = std::time::Instant::now();
    let mut seen: std::collections::HashSet<u32> = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|o| o.join())
        .map(|l| l.into_iter().filter_map(|n| n.Id().ok()).collect())
        .unwrap_or_default();
    while start.elapsed().as_secs() < wait {
        if let Ok(l) = listener.GetNotificationsAsync(NotificationKinds::Toast).and_then(|o| o.join()) {
            for n in l {
                if let Ok(id) = n.Id() {
                    if seen.insert(id) {
                        println!("NEW after {:?}:", start.elapsed());
                        dump(&n);
                    }
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}
