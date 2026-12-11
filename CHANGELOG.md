# Changelog

All notable changes to Lumi. The newest release is at the top; the text under a version is what its
GitHub release says.

## [Unreleased]

## [1.6.0] - 2026-12-12

### Added
- The mascot is bubbly now: its eyes move on springs that overshoot and ring, swell and hop every time the look changes, squash wide as they blink (and blink more often), breathe and glance around between looks, hop to a beat when dancing or celebrating, and jump when a notification arrives or something finishes. Settings, Mascot, Energy picks Calm (settles and rests between blinks), Bubbly (the default) or Wild. Calm asks for frames only while it moves; Bubbly and Wild keep the closed island drawing about 30 times a second while the mascot shows
- A mascot: a pair of animated eyes beside the clock on the closed island, with 24 looks (happy, joy, wink, love, excited, proud, cool, sleepy, asleep, tired, focused, thinking, surprised, alarmed, worried, sad, sweating, hot, bored, dancing, celebrating, mischief, confused, neutral). They blink, ease from one look to the next, and react by themselves: alarmed when a notification arrives, celebrating when a task or timer finishes, worried on a low battery, sweating when the CPU is high, focused during a focus, dancing to music, sleepy and then asleep when you are idle, tired late at night, thinking while you search, and now and then a wink or a grin. Settings has a Mascot tab (size, corner style, eye style, accessory, colour, what it reacts to, and a button to try each look in the preview). Plugins can dress it (`mascot.accessory`, `mascot.hue`, `mascot.eyes`, `mascot.corners`, `mascot.size`), so `/plugin give my mascot purple eyes and glasses` works
- Widgets on Home from plugins: `widget = Disk free | {disk.free} | {disk.free.pct}` puts a small card (label, value, optional bar) in a new row under the note, and Home grows by one row while there are any (up to three). Asking the chat for "a widget on the dashboard" now makes one instead of a page of its own; a plugin with only widgets has no Plugins tab. New values for it: `disk.free`, `disk.total`, `disk.free.pct`
- The plugin maker knows what Lumi already has (clock, weather, system stats, music, calendar, alerts, clipboard, files, phone, tasks, reminders, chats) and no longer suggests rebuilding them; it only builds one when you ask for it by name
- Removing plugins: a Remove button in the Plugins tab (press twice) and `plugins` in the search row (lists what is installed; Enter twice removes one). A removed plugin's file is only renamed to `.lumi.removed`, so renaming it back brings it back
- A smarter plugin maker: plugins can chart a number over the last minute (`chart`), group with `title`, alert you (`when = {cpu} > 90 | notify ...`, once when it turns true) and add commands to the search row (`command = Deep work | focus 50`); there are more values (battery, volume, calendar.next, weather.high and low, tasks.overdue and others). `/plugin` now carries the plugins you already made, so asking to change one updates it by name, and `/plugin` alone suggests five plugins to build
- Plugins you can ask the chat for: in Chats type `/plugin` and what you want (`/plugin a page with my cpu and open tasks and a button to add a task`). Claude writes a small plugin file in Lumi's own format from a reference of what Lumi offers (live values like cpu, tasks, weather, alerts, media; lists; button actions like add a task, remind, copy, open a web address, snap a window; icons; a theme of hue, roundness and bounce), and an Install button appears under the answer. Lumi checks the file, writes it into `%APPDATA%\Lumi\plugins`, and a Plugins tab shows the pages (a switch in its header when there are several). The assistant still has no tools: it cannot read or change any file, so it cannot touch Lumi's program; a plugin made this way cannot run programs, and a file with a program in it is refused when it is loaded. What the assistant reads is also saved as `README-for-AI.md` in the plugins folder
- Read text from the screen: `grab text` (or `ocr`, `scan`, `read`) in the search row dims the screen, you drag a box over the text, and it is read with Windows' own text recognition and copied. Needs a recognition language installed in Windows (Settings, Time & language); a chip says so when there is none
- Quick ask: `? why is the sky blue` in the search row sends the question in a chat of its own and opens the Chats page, where the answer is written out as it arrives. Nothing is sent until you press Enter
- Window layouts in the search row: `snap left`, `right`, `top`, `bottom`, `max`, `center`, the four corners and the three thirds move the window you were in (it is brought back from maximized first, and sized to the screen's usable area); `snap restore` undoes it
- System controls in the search row: `vol 30`, `wifi off` / `wifi on`, `bluetooth off` / `bluetooth on`, `ip` (your address), `kill chrome` (ends every program of that name except the system's own and Lumi), `empty temp` (removes what is a day old in the temp folder, never Lumi's own). Turning Wi-Fi or Bluetooth off, ending a program and emptying temp ask for a second Enter
- Snippets: `;` lists your pinned texts and `;name` pastes one. A pinned text that starts with `;name ` is called that; the paste leaves the name out
- Tasks, a ninth tab: a to-do list with a field to add one (a time at its end, like `file taxes tomorrow 9am` or `call dad in 2h`, sets when it is due and the island tells you then), round buttons to tick them off, a cross to remove one and Clear for the ticked ones. Saved in `%APPDATA%\Lumi\tasks.txt`. The open width now goes from 560 to 650 so nine tabs keep their label
- Reminders by the clock in the search row (`remind 15m call mom`, `remind at 5pm ...`, `remind tomorrow 9am ...`, `reminders` lists and removes them). They are saved, so one that came due while Lumi was closed is told on the next start. `focus` and `pomodoro` take a length (`focus 45`) and hold notifications for as long as they run; cancelling them lifts the hold
- More answers in the search row: dates (`days until dec 25`, `today + 90 days`, `what day is 2027-03-14`, `days between a and b`), percentages, tips and splits (`20% of 85`, `tip 18% 64`, `split 120 by 4`, `20% off 85`), number bases (`255 in hex`), colours (`#ff8800`, `rgb(...)`, `hsl(...)` with a swatch), emoji (`:fire`), web shortcuts (`g`, `yt`, `gh`, `w`, `maps`, `so`, `ddg`, `amazon` then what to look up), and small tools under the apps (`uuid`, `password 20`, `base64`, `md5`, `sha256`, `upper`, `lower`, `title`, `slug`, `count`, `lorem`; with no text they work on what you copied)
- Time zones in the search row: `11 am pst in pkt` gives the time there and the day it falls on, and `11 am pst` alone gives your own time. Pacific, Mountain, Central, Eastern, UK and Central European time follow summer time

### Changed
- A quieter look: the weather card says what to do when it has no city (an icon and "Set your city") instead of an error, the alerts card names the latest sender or says "Nothing new", rows in Files and the phone views show their copy and show-in-folder buttons only under the pointer, Files lists the folder's name instead of a clipped path, Clear is a plain word until the pointer is on it, and the "1 parked" count is gone from the Files header
- Fewer tabs: Calendar and Alerts no longer have tabs. Two small cards beside the note on Home show the next event and the alerts (click one to open the full page; Home stays lit). The phone's pages moved into the Files tab, whose header switches between Parked, Received, Sent and Pair. Six tabs remain: Home, Clipboard, Agents, Files, Chats, Tasks
- The open island is wider: 600 by default (Settings, Look, Open width goes from 560 to 650). A width left at the old default of 520 moves to the new one

## [1.5.0] - 2026-12-11

### Added
- A notification that arrives while the island is open shows on a pill under it (click it to open the app, like the chip), instead of being missed

### Changed
- Phone link: turning it on adds a firewall rule for Lumi (one admin prompt, local subnet only) instead of Windows asking "allow this app" every time
- Dragging files over the island while the phone link is on splits the Files page into Park here and Send to phone; the file goes to the half it is dropped on
- Phone link has a page of its own, an eighth tab. What the phone sends (texts and files) is listed there to copy, open or remove instead of going to the clipboard history and the Files page; Sent shows what waits for the phone, and files or text dropped on the island while the page is open are sent to it. Pairing (QR code, Turn on/off, New code) moved to the page's Pair view. With eight tabs the gap between them is smaller

## [1.4.0] - 2026-12-11

### Added
- Plugins: `.lumi` files in `%APPDATA%\Lumi\plugins` add commands to the search row and, with `every`, watchers that tell you on the island when their output changes
- Phone link: a Phone button on the Files page shows a QR code for a page Lumi serves on the local network, to send files and text between the PC and a phone in either direction. Off until turned on, private networks only, protected by a token that keeps the pairing across restarts (New code unpairs)
- Chats: a button on each clipboard text asks Claude about it (explain, summarize, rewrite, fix spelling, translate, shorten); Ctrl+Alt+Shift+Q opens a fresh chat ready to type in; a Copy code button copies the code block of the newest answer
- Clipboard: Enter on a search that matches nothing keeps the text as a pinned snippet; copies from a password manager are wiped from the clipboard after 30 seconds (Settings, Widgets, Clipboard, "Wipe passwords")
- Instant answers in the search row: sums, conversions of units and money, timers (`timer 10m`, `pomodoro`, `timers`) and commands (lock, sleep, mute, dark mode, empty recycle bin; sleep and the recycle bin ask for a second Enter)
- Chats, a seventh tab: quick conversations with Claude Haiku 5.5, each a Claude Code session on this PC (up to five). Pin one to keep it across restarts, or it deletes itself after two hours idle, with a countdown; each shows the tokens and cost it used. Settings, Widgets, Chats picks the folder they run in. With seven tabs, only the open tab shows its name. The Chats page can be dragged taller by the bar at its bottom edge, and Lumi remembers the height
- Notification rules: a text file (Settings, Pop-ups, Notifications, Rules opens it; right click a row in the Alerts tab for the quick ones) with lines like `hide app=Discord`, `silent word=newsletter` or `important app=Teams word=urgent`. Hide keeps a notification off the island, silent plays no Lumi sound for it, important keeps it three times as long with an accent-coloured bell. The Alerts list still keeps all of them
- Repeats from one app with one title come in as a single notification with a count ("Sana ×3") that shows the latest message; closing it clears them all from Windows' list
- A copy button on notifications that carry a one-time code: it copies just the digits, keeps them out of the clipboard history and shows a tick
- A wide soft glow along the whole bottom of the island (accent into violet and pink) when a notification arrives (Settings, Pop-ups, Notifications, Pulse, 60% at first, 0 turns it off)
- .mp3 files as the notification sound, besides .wav

### Fixed
- A graphics device that is reset or removed (a driver update, a hung GPU) no longer ends Lumi: the graphics are made again within a second, on every screen
- The list that opens from Settings scrolls when it is taller than the screen
- Downloads: a stalled download is no longer reported as finished, a dismissed one stays away, one finishing twice is announced once, and partial files in a folder of thousands are found
- With "Show on every screen", the hotkey opens or folds the island on the screen the pointer is on, files can be dropped on the island of any screen (it opens on the Files page), and a full-screen app hides only the island on its own screen
- A chat answer appears as it is written, instead of all at once at the end
- The "While you were away" count stops at 99+ and the chip stays for 10 seconds
- "Until tomorrow morning" is 08:00 by the calendar, also on a day the clocks change
- Lumi plays no notification sound while the island is hidden behind a full-screen app
- Reset to default also switches the notification sound off

## [1.3.0] - 2026-12-11

### Added
- A search row at the top of the Dashboard: type to find an installed app (Store apps included) by name (fuzzy, so `vsc` finds Visual Studio Code), up and down to choose, Enter to open it, Esc to clear and leave. Apps you opened lately come first. The pin on a result pins the app as an icon beside the search field (up to six); click an icon to open the app, right click to unpin
- The search row also finds files and folders anywhere on the fixed drives, by name. Lumi keeps a list of names, built by a low-priority walk in the background (not in `Windows`, `node_modules`, `.git`, `target` or the recycle bin), saved so results are there right after a start. Settings, Widgets, Launcher turns it off, rebuilds the list and clears recent launches
- The search row moves with you: the cards fade out as results come in, the results rise into place one after another, the selection is one surface that glides from row to row, the field's ring fades in with the keyboard, and the field and each pinned app lift a step under the pointer. A pinned app grows in when pinned, sinks when pressed and swells once when opened
- Faster: app and file icons are fetched on a thread of their own (one at a time, as the shell needs) instead of while drawing, the text of the rows is fitted once instead of every frame, and the walk of the drives runs in the system's background mode, which also lowers its disk priority
- "Hotkey starts search" (Settings, Behavior, Hotkeys, off at first): the hotkey opens the island with the cursor already in the search field
- Notifications you can act on: click one to open the app it came from (a minimised window is restored, an app that is not running is started) and clear it, also from Windows' own list; a round close button beside it clears it without opening anything. The pointer on a notification keeps it on screen and never opens the island
- When several notifications arrive, the newest is the chip and the pointer on it opens a list of the others under the island, each with its own close button and its own time; a row slides away and fades when its time is up. A small island under the chip counts the others (+2, +3 ...). More notifications than the stack size wait out of sight (their time starts when they are shown) and come in from the bottom as one is dismissed or runs out; a second small island under the list counts them. Settings, Pop-ups, Notifications sets how long they stay (2 to 20 seconds) and how many the stack shows (3 to 5)
- Alerts, a sixth tab: a list of every notification that arrives (kept in memory only, up to 200) that you can search, click to open the app, scroll and clear
- Quiet time (Settings, Behavior) and Snooze (Alerts tab): hold Lumi's notification pop-ups and sounds on a schedule or for a while, with a "While you were away" chip at the end that opens the Alerts tab
- A notification sound (Settings, Pop-ups, Notifications, Sound): off at first, one of five Windows sounds or your own .wav
- A round folder button on the left of the download chip shows the file being downloaded in Explorer; the chip stays as it is

## [1.2.0] - 2026-12-09

### Changed
- A new look across the whole app, professional and minimal: one neutral graphite ramp without outlines, a single accent
  (the theme only changes the accent), Rubik (built into the program, in several weights) as the one typeface, solid icons, small rounded controls, no glows and no
  bounce. This replaces the earlier Material 3 Expressive look
- Every icon button answers the pointer, with no bounce: icons grow a little and fade to a brighter colour, and most do a small move of their own. The settings gear turns, the previous, next and calendar arrows lean the way they point, the refresh icons turn (and keep turning while reading), the pin tilts, the close cross turns a quarter, the minimise line sinks, the volume list's arrow flips over as the list opens, and the tab icons grow. This covers the island, the clipboard, files and calendar pages, the Settings window and the installer
- The theme colours are now named by their accent (Blue, Teal, Green, Orange, Pink, Violet, Yellow, Silver)
- "Bounciness" and "Wavy download bar" are off by default (still in Settings); a settings file from the old look is reset to that once, and keeps everything else
- While music plays, the closed island shows the cover turning slowly behind the time and a thin line in the cover's colour
  that follows the sound, without the glow
- The installer, the settings window and the lists that open from Settings follow the same look

### Added
- More to customise: a custom colour made from a hue slider (Settings, Look; moving the slider picks it), a Display page with a 24-hour or 12-hour clock for the closed island, the date on or off, the time in the accent colour, and an animation speed from 50% to 200%
- Settings no longer change as you click: press Save to keep them (the preview shows them meanwhile), or close the window to drop them. A Reset to default button puts every setting back to its default, to be saved the same way
- A preview of the closed island under every page of Settings. It shows the notch or the pill with the look you have chosen (style, sizes, the pill's gap above, roundness, colour, weather, music and the AI tool wave on or off; a sample stands in when there is no weather, music or AI tool working) and moves between sizes as you drag a slider; it never shows the open island
- A short, smooth line beside the closed notch while an AI tool is working: it runs along the outside of both side edges in the tool's own colour (Claude orange, OpenCode near white, Codex green, Antigravity blue). Lumi reads the end of the tool's newest log: the line shows while a turn is going and stops as soon as the log says it ended or was interrupted. Turn it off in Settings, Agents ("Wave when an agent works")
- A Support button in Settings, About opens Lumi's Patreon page
- Lumi is released under the MIT License

## [1.1.0] - 2026-12-09

### Fixed
- Turning "Show on every screen" off no longer quits the whole app: closing an island on another screen was
  taken for closing the main one
- The lists that open from Settings ("Hide behind these apps", "Folders watched for downloads") can be clicked
  again: the pick was lost as the list let go of the mouse
- The hot-reload script runs each copy as `lumi.exe`, so Windows no longer shows `lumi-115.exe`
- Windows lists the program as just "Lumi"

## [1.0.0] - 2026-12-09

The first release.

### The island
- A Dynamic Island for Windows in two styles, a notch or a floating pill, that grows from the top of the
  screen: the time, the date and the weather when closed, a dashboard when open
- Widgets for the clock, the weather, the system (CPU, memory, the first drive, network speeds), the
  music player and a quick note, each with a glance that opens beneath it
- Pages for the clipboard history, the AI coding tools you use and their plan limits, the Google
  Calendar, and files parked for later
- Live chips for the volume, copying, Caps Lock and Insert, the microphone, camera and location, Windows
  notifications, downloads (several at once, with a wiggly progress bar), the next calendar event, rain
  coming, and a Claude plan limit that is nearly used
- Click a clipboard entry to paste it into the window you were in; Esc folds the island and
  Ctrl+Alt+Space (or another combination you pick) opens it from anywhere
- Hide until hovered, hide over full-screen apps or chosen apps, a choice of screen, and an island of its own
  on every other screen, each with its own open and hover state

### Settings
- A wide settings window with a rail of tabs (Look, Behavior, Pop-ups, Widgets, Agents, About), themes,
  shape and size sliders, and a soft shadow
- Lists that open from settings are drawn in the app's own look

### Installing and updating
- A custom installer, `Lumi-Setup.exe`: per user, no administrator rights, a Start menu shortcut and an
  entry in Windows' app list. When Lumi is already installed it offers Repair and Uninstall, and Update
  when the installer is newer
- Lumi has an icon, in the program, the tray, the taskbar buttons of its windows and the Start menu shortcut
- Lumi checks GitHub for a newer release when it starts (turn it off in Settings, About) and has a
  button to check now. When one is found an Update button appears under the settings button of the open
  island; it downloads the installer, checks it against its published SHA-256, closes Lumi, installs it
  and opens it again

[Unreleased]: https://github.com/Rykode/Lumi/compare/v1.6.0...HEAD
[1.6.0]: https://github.com/Rykode/Lumi/compare/v1.5.0...v1.6.0
[1.5.0]: https://github.com/Rykode/Lumi/compare/v1.4.0...v1.5.0
[1.4.0]: https://github.com/Rykode/Lumi/compare/v1.3.0...v1.4.0
[1.3.0]: https://github.com/Rykode/Lumi/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/Rykode/Lumi/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/Rykode/Lumi/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/Rykode/Lumi/releases/tag/v1.0.0
