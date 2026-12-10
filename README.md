[![Support Lumi on Patreon](assets/support-banner.png)](https://www.patreon.com/theryko)

# Lumi

A Dynamic Island for Windows, written in Rust. It's a plain Win32 window drawn with DirectComposition and Direct2D, so there's no UI framework in the way.

## Install

Download `Lumi-Setup.exe` from the [latest release](https://github.com/Rykode/Lumi/releases/latest) and run it. It installs Lumi for your user only (no administrator rights) into `%LOCALAPPDATA%\Programs\Lumi`, adds a Start menu shortcut and an entry in Windows' app list, and offers to start Lumi with Windows. The installer is not code-signed yet, so Windows SmartScreen may ask you to confirm ("More info", then "Run anyway").

Run the installer again, or pick Lumi in Windows' app list, to **Repair** or **Uninstall** it; when the installer is newer than what is installed it offers **Update** as well. Uninstalling keeps your settings, notes and pins unless you tick the box to delete them.

**Updates:** Lumi asks GitHub for a newer release when it starts (Settings, About, "Check when Lumi starts"; the "Check" button does it at once). When there is one, an Update button appears under the settings button of the open island. It opens the installer's window, downloads `Lumi-Setup.exe`, checks it against the SHA-256 published with the release, closes Lumi, installs it and opens it again. This only works while the repository is public, because the app asks GitHub without logging in.

`Lumi-Setup.exe` is simply `lumi.exe` under another name: a program named `Lumi-Setup*.exe` (or started with `--setup`) shows the installer instead of the island. `--update` and `--uninstall` are the same window doing the update and the removal.

## Run

```
cargo run              # notch, attached to the top of the screen
cargo run -- --pill    # floating pill
```

Needs Rust (MSVC toolchain) and the Visual Studio C++ build tools.

## Develop with auto reload

```
python tools/dev.py            # add --pill and so on after it; they go to Lumi
```

Watches `src/` and `Cargo.toml`. When you save, it builds into `target/hot`, starts the new build, then stops the old one (about 3 seconds for a small change). A failed build prints the errors and leaves the running Lumi alone. Saved settings carry over; the pinned state and open page reset.

## Weather

Set your city from the settings window, or put it on the first line of `%APPDATA%\Lumi\city.txt`. It shows in the open notch and refreshes every 30 minutes.

## Controls

- The closed notch (and the pill) shows the date in small capitals over a large time ("WED 09" over "9:30", both centred), with the weather beside them: a weather icon and the temperature in secondary text, all standing on one middle line. The row shrinks to fit a small notch. "Weather when closed" (Settings, Behavior) hides the weather, leaving the date over the time. "Open width" (Settings, Look) sets how wide the open island is, from 480 to 570 (520 by default): the cards, the player row, the tabs and the pages stretch to it and the settings button moves out with the edge. The notch is 180 by 45 by default (the sliders go from 140 by 24 to 360 by 80). "Corner roundness" (Settings, Look) goes up to 300%: the closed notch takes all of it, up to a bottom edge that is a half circle, while the open notch stops at 150% so its cards still fit
- One quiet, minimal look across the whole app: a black island, cards in one neutral graphite ramp (rest, hover, selected) with no outlines (surfaces separate by their step, rows by a thin line), text in three roles (primary, secondary, muted) and a single accent that marks the selection, the progress and the one number that matters; the theme only changes that accent. Everything is set in Rubik, which is built into the program (weights from Light for the big clock to Semibold for titles; digits are tabular so figures do not shift as they change), icons are thin line icons in one size. Controls are small rounded rectangles (radius 8), cards 12, panels 16; nothing glows, nothing bounces (every spring is critically damped; the "Bounciness" setting is off by default and the download bar is straight unless "Wavy download bar" is on). The one rich thing on the closed island is the music: a thin line in the cover's colour along the bottom edge that follows the sound (`src/gfx/design.rs` holds the colours and radii)
- The calendar's agenda shows each day as a small heading pill (in the accent tone for today) and each event as a pill: a darker chip with the time (or All day) at its left, the title, and how long it lasts; timed events are in the accent's tone and all-day ones in the other
- The settings window is wide and short, with a rail of tab buttons down its left side (Look, Behavior, Pop-ups, Widgets, Agents) and the page's settings in two columns beside it: Look has the theme colours, the shape (style, roundness, bounciness) and the sizes of the notch, the pill and the open island; Behavior has what the closed island shows, when it hides and starting with Windows; Pop-ups has the pop-up for each event and the download options; Widgets has the weather (unit and city), the clipboard and the Google Calendar link; Agents has the Claude plan limits and the tools to watch. Quit Lumi is at the bottom of the rail
- Music playing: the collapsed notch keeps the date, time and weather, and the song's cover turns slowly behind the time as a round picture whose top half is cut off by the top edge, so a half-disc hangs from it (one turn every twelve seconds, dimmed so the time stays easy to read); the bottom edge also starts to move with the music (below). "Music when closed" in Settings turns the cover and the waves off
- While music plays the closed notch's bottom edge ripples like a wave (the same moving-bars switch in Settings controls it); a thin line in the colour of the song's cover runs along the middle of the rippling bottom edge and fades out towards both ends, so it merges with the black. The waves follow the music itself: Lumi listens to what the PC is playing (nothing is recorded or kept, and only while the waves show), the middle of the edge moves with the bass and the ends with the treble, every beat pushes the edge down and lights the line, and louder parts make the waves travel faster. "Music wave intensity" (Settings, Look) makes the ripples stronger or weaker, from none to twice the default. It all flattens as the notch opens
- While an AI coding tool is working (the end of its newest log says a turn is still going, as in Claude Code's and Codex's logs, or for OpenCode its database was written to in the last 8 seconds); the line stops as soon as the log says the turn is over or the user interrupted it, a short, smooth line with a gentle sway runs along the outside of both side edges of the closed notch, in the tool's colour: Claude Code orange, OpenCode near white, Codex green, Antigravity blue (Antigravity keeps no logs Lumi can read, so it never shows). When several are working, the one written to last is shown. "Wave when an agent works" (Settings, Agents) turns it off
- Settings shows a preview of the closed island under every page, drawn by the same code as the real one with the current settings (the pill floats below the top by its gap) and live data (the time, the weather, the music playing); where there is no weather, music or AI tool working it shows a sample so those switches still show; it moves between sizes as sliders are dragged and never shows the open island
- Buttons, cards and rows answer the pointer quietly: a slightly lighter surface on hover, and a press shrinks a button a few percent; nothing bounces
- Hover: expand into the dashboard (a search row, clock and week, weather, CPU and memory, music)
- Search and pinned apps: the row at the top of the dashboard finds installed apps, and files and folders anywhere on your drives, by name as you type (fuzzy: `vsc` finds Visual Studio Code); up and down choose, Enter opens, Esc clears the text and then leaves the field, and the pin on a row pins the app as an icon beside the search field (up to six; click an icon to open it, right click to unpin). While something is typed the cards give way to the matches. Apps you open often rise in the list. Files and folders open with their default program; they are found from a list of names that Lumi builds in the background (a low-priority walk of the fixed drives, skipping `Windows`, `node_modules`, `.git`, `target` and the recycle bin, at most 3 million entries) and keeps in `%APPDATA%\Lumi\files.idx`, so results are there right after a start; Settings, Widgets, Launcher turns file search off, rebuilds the list or clears the recent launches
- Music: previous, play/pause, next, click or drag the wave to seek; click the player row for the music app's own volume, with an arrow that opens a volume slider for every app making sound
- Live activities: the closed notch briefly grows to show the volume (a bar and the percentage), a Copied chip with a preview of what you copied, Caps Lock on or off, the Insert key switching between insert and overwrite (Windows keeps no global state for it, so Lumi counts the presses and it can disagree with an app that started in the other mode), and a chip when an app starts using the microphone, camera or location. While one is in use its icon (orange, green, blue) stays in the closed notch. Each can be turned off in Settings, Pop-ups
- Windows notifications: a new notification grows the closed notch into a two-line chip with the app, the title and the message, for as long as Settings, Pop-ups, Notifications, "Stays for" says (5 seconds at first). The pointer on it keeps it there and does not open the island. Click it to open the app it came from (a minimised window is restored, an app that is not running is started) and clear it, also from Windows' own list; the round button beside it only clears it. When several arrive, the newest is the chip and the pointer on it opens a list of the others below, up to "Stack shows" in all (3 to 5), each with its own close button and its own time, sliding away and fading when it ends. A small island under the chip says how many others there are (+2, +3 ...). Notifications beyond the stack size wait out of sight with their time not started, up to 50, and come in from the bottom as room is made by a dismissed or timed-out one; the small island under the open list counts the ones waiting. Windows still shows its own pop-up (there is no safe, supported way to hide it). Turn it off in Settings, Pop-ups
- Downloads: while a browser is downloading a file, the closed notch grows to show its name, how much has arrived, the speed and a straight progress bar ("Wavy download bar" in Settings, Pop-ups makes it a moving wave) ("Downloading 3 files" when there are several); a round button beside the chip, a small digital clock, the hour over the minutes in the same numerals as the notch's clock,, puts it away, back to the time notch, while the download carries on (the time notch then has a small download button beside it that brings the chip back; its border is a wiggly arc that travels round it and grows from the top as far as the download has got, a short one going round when the size is not known, and it is straight with "Wavy download bar" off); when it finishes it says "Downloaded" with the name and size. Lumi watches the Downloads folder for the browser's unfinished files (`.crdownload` from Chrome, Edge and Brave, `.part` from Firefox, `.opdownload` from Opera, and from download managers `.fdmdownload` from Free Download Manager, `.!qB`, `.!ut`, `.td`, `.bc!`) once a second, reading only names and sizes. For a manager that reserves the whole file at once (Free Download Manager), Lumi also looks at a couple of hundred small places spread over the file and checks whether they are still all zeros, to tell how much has arrived; that is why the progress is right even after Lumi restarts. Nothing is kept or sent anywhere. There is no percentage because browsers do not say how big the file will be. Several downloads from any mix of sources (two browsers, a browser and Free Download Manager, two from the manager) are each followed on their own, even when they share a file name; the wheel over the chip scrolls between them and a paused one says so, with its wiggly bar gone straight. The folders to watch are also found from the browsers' own settings (Chrome, Edge, Brave, Vivaldi, Opera, Firefox) and from where Free Download Manager last saved, and aria2's files are followed too. Any other file in those folders that is 1 MB or more and is seen growing is treated as a download until it stops. Right-click the download chip to send that download away if it is only a leftover file (it comes back if it starts moving again). Installers are not special: any file counts. Turn it off with Settings, Pop-ups, Show downloads. "Folders watched for downloads" (Settings, Pop-ups, Watched folders, Choose) lists the folders being watched: Downloads always, and any you add with "Add a folder" (click an added one to take it off again), for a browser or download manager that saves somewhere else. They are kept in `%APPDATA%\Lumi\download_folders.txt`
- Several live activities at once (a download, the volume, a copy, a notification): they all stay for their own time, the newest on show, and a round arrow button appears on each side of the closed notch, like the settings button. Click an arrow (or use the wheel over the notch) to move between them, round and round; resting the pointer on an arrow keeps them all from ending, and it does not open the dashboard
- Right click, anywhere on the notch: pin it open, or let it go
- Heads-up chips for what is coming: "Next calendar event" shows its title and how soon five minutes before it starts, "Rain coming" says rain, snow or a storm is due in the next few hours (once per spell, not while it is already falling) and "Alert near a limit" (Settings, Agents) says a Claude plan limit has reached 90% and again at 100%. Each is turned off under Settings, Pop-ups or Agents. Clicking an event chip opens the Calendar page, the rain chip the dashboard, the limit chip opens Agents, and the Downloaded chip shows the file in Explorer; a chip with a click like that does not open the island when hovered
- "Paste when clicked" (Settings, Widgets): clicking a clipboard entry copies it and then presses Ctrl+V in the window you were in, and the island folds away. Esc folds the open island (Esc is only taken while it is open and not being typed in) and Ctrl+Alt+Space opens or folds it from anywhere ("Hotkey", Settings, Behavior); another app holding that combination wins and the hotkey simply does nothing
- "Screen" (Settings, Behavior) picks which monitor the island sits on: Main, then Screen 2, 3 and so on; it falls back to the main one if that screen is unplugged
- "Show on every screen" (Settings, Behavior) gives each screen an island of its own: its own window, scale (each screen's DPI), hover, open and pinned state, so one can be open on a screen while the others sit idle. They all show the same things (time, music, clipboard history, parked files, chips). Not on the extra screens yet: dropping files onto the island, and the hotkeys (they act on the main screen's island)
- Settings, Behavior has a Hotkeys section: the open-or-fold hotkey on or off, the keys for it (Ctrl+Alt+Space, Ctrl+Shift+Space, Ctrl+Alt+L or Ctrl+Alt+I, one per press of Change) and whether Esc folds the island, and "Hotkey starts search" (off at first), which puts the cursor in the search field when the hotkey opens the island on the dashboard
- The lists that open from Settings ("Hide behind these apps", "Folders watched for downloads") are drawn in the app's own look, not the system menu: a quiet surface with a hairline edge, a title and a soft shadow, a highlight under the row you point at, a check mark on what is chosen; Esc, the arrow keys and Enter work, and a click elsewhere puts it away
- The settings window has a soft shadow around it (drawn inside a transparent margin, so the window is a little larger than what shows), and keeps its taskbar button, minimise button and title-bar dragging like an ordinary window
- The System card also shows the first drive's usage and the network's down and up speeds
- Open notch: the Dashboard and Clipboard tabs across its top switch pages (the page slides); the gear beside it on the right opens the settings window. The mouse wheel turns the pages too (down for the next one, once per flick); on pages with a list or several tools it scrolls those first and turns the page when it reaches the end
- Clipboard page: the text and pictures you copy while Lumi runs, newest first, with a search field (click it and type; Enter keeps the filter, Esc clears it). Click an entry to copy it again, the pin on its right keeps it at the top (pinned text is saved in `%APPDATA%\Lumi\pins.txt`, pinned pictures last until Lumi quits), the wheel scrolls, Clear empties everything that is not pinned. History is kept in memory only (pins aside), and anything a password manager marks private is skipped
- Settings: changes are tried out in the window and the preview, and only take effect when you press Save (above Quit Lumi; closing the window without it drops them); Reset to default puts every setting back to its default, to be saved the same way. The start-with-Windows switch, the city and the other buttons act at once. Look has eight named colours and a custom one from a hue slider; Display sets a 24-hour or 12-hour clock, the date on or off, the time in the accent colour and the animation speed. Notch or pill, Celsius or Fahrenheit, what the closed notch shows, clipboard history on or off, city, start with Windows, and Quit Lumi. Saved in `%APPDATA%\Lumi\settings.txt`. "Hide until hovered" (General) keeps the notch out of sight: only a small wide nudge shows at the top edge. Move the pointer onto it and the notch comes out; stay a moment and it opens as usual. Live pop-ups, and the mic/camera/location icons while in use, still show. "Choose apps" (General) opens a list of the apps that have a window open, with a tick on the chosen ones: while a chosen app's maximized (or full-screen) window is showing at the top of the screen, whether or not it has the focus, the notch hides behind its nudge until hovered, as with "Hide until hovered". The chosen apps are kept in `%APPDATA%\Lumi\hide_apps.txt`
- Agents page: one widget per AI tool (Claude Code, OpenCode, Codex): tokens today in large figures, the last five hours and the week, and a bar per day. Scroll the wheel or click the widget to move to the next tool. It reads the logs those tools already keep on this PC (nothing is sent anywhere), and what to watch is chosen in Settings, Agents. Switch on "Claude plan limits" in Settings and the Claude Code row also shows how much of the 5 hour and weekly limits are used: Lumi then asks Anthropic with the login Claude Code already keeps (the token only goes to api.anthropic.com and is never stored or printed). Antigravity is listed but keeps no usage Lumi can read. The Claude plan limits (opt-in in Settings) are read once and kept in `%APPDATA%\Lumi\claude_limits.txt`: opening the page does not ask Anthropic again. They are asked for again only when Claude Code's use has changed since (at most every ten minutes) or when you press the reload button beside the tool's name. A failed or rate-limited ask keeps the last numbers and shows how old they are
- Calendar page: a month grid you can browse (arrows, two months back and three ahead; Today jumps back) with a dot under days that have events. Click a day and the agenda on the right starts from it; on today it also says what is next and in how long. Events show their start and length, Refresh reads the calendar again now. The agenda comes from your Google Calendar. Until a link is added the page walks you through it: "Open Google Calendar" opens its settings, you copy the calendar's "Secret address in iCal format", and "Paste link" takes it from the clipboard (it says if what you copied is not an iCal address). Settings, Widgets has the same Paste link and a Remove button. Read-only, refreshed every ten minutes, and the link is kept in `%APPDATA%\Lumi\calendar.txt`
- Note: a row on the Home page under the player. Click it and type, Enter or clicking away saves, Esc keeps the old text. It is one line, kept in `%APPDATA%\Lumi
ote.txt` (the first line of an older `quicknotes.txt` seeds it), so it survives restarts of the app and the PC. Pinned clipboard text is kept the same way in `%APPDATA%\Lumi\pins.txt`. While you type the island takes the keyboard, and gives it back when you press Esc or click away
- Files page: drag files or folders onto the notch and they are parked (just their paths, in `%APPDATA%\Lumi\shelf.txt`); drag a row out to drop it in another app, which takes it off the shelf, or click a row to open it. Each row also has buttons to show it in its folder in Explorer, to copy its path, and to take it off the shelf; Clear empties the shelf, the wheel scrolls past four rows, and the header counts what is parked
- Widgets are the tiles on the Home page: clock, weather, system, music player and the note. Click the clock, weather or system widget and a glance opens under the music player (clock: local time, UTC, the date and a sun wave with sunrise and sunset for your weather city; weather: the next eight hours plus feels like, humidity, wind, chance of rain, UV index and pressure; system: network and drives). Click again to close it. On the weather widget, click the city name to change the city (it opens the settings window with the city ready to type)

## Releasing

Hooks and checks live in the repository: run `sh tools/setup-hooks.sh` once in a clone to turn on `.githooks` (the pre-commit hook keeps AI tool files out and runs `cargo check`, commit-msg wants a first line of up to 100 characters, pre-push runs clippy and the tests and checks a version tag against `Cargo.toml`). CI (`.github/workflows/ci.yml`) runs clippy with warnings as errors and a release build on every push and pull request, and the tests too.

To make a release:

1. Write what changed under `## [Unreleased]` in `CHANGELOG.md`.
2. `python tools/release.py 1.0.1` bumps `Cargo.toml`, dates the changelog, commits and tags `v1.0.1` (nothing is pushed).
3. `git push origin main v1.0.1`. The tag starts `.github/workflows/release.yml`, which checks the tag against `Cargo.toml`, builds in release mode, and drafts a GitHub release with `Lumi-Setup.exe`, its `Lumi-Setup.exe.sha256` and that version's changelog as the text.
4. Read the draft on GitHub and publish it. The in-app updater only sees published releases.

## Source

- `main.rs`: DPI setup and the event loop
- `window.rs`: the window, input, click-through, monitor and DPI changes
- `gfx.rs`: D3D11, swap chain, DirectComposition, text drawing (`gfx/dashboard.rs` draws the cards)
- `island.rs`: island state, sizes and shape
- `clock.rs`: formatted time and date, week number, minute timer maths
- `dashboard.rs`: where the three cards sit, greeting, uptime text
- `launcher/`: the search row's logic: `fuzzy.rs` scores a name against what was typed, `catalog.rs` lists the installed apps (Start menu shortcuts and the registry), `search.rs` ranks, `files.rs` builds and searches the list of file names, `store.rs` keeps the pins and recent launches in `%APPDATA%\Lumi`, `icon.rs` asks the shell for icons, `launch.rs` opens a result, `state.rs` holds what is typed and selected; `gfx/dashboard/launcher_ui.rs` draws it
- `system.rs`: CPU, memory, uptime, network speed and drive space
- `audio.rs`: per-app volume (audio sessions)
- `media.rs`: what's playing (Windows media session), cover art, button presses
- `clipboard.rs`: clipboard history (pins, search, pictures) and the clipboard listener
- `clip_image.rs`: reads a copied bitmap and makes its thumbnail
- `setup.rs`: installing, repairing and removing Lumi (files, the Start menu shortcut, the registry entry) and the choice of what the program does from its command line; `installer.rs` is the installer's window and `gfx/dashboard/setup_ui.rs` draws it; `update.rs` asks GitHub for a newer release and downloads it (checked by `sha256.rs`)
- `picker.rs`: the lists that open at the pointer from settings; `screens.rs`: the islands on the other screens (their windows, motion and drawing; `window.rs` swaps each one's state in while its messages are handled)
- `settings.rs`: the settings and their file; `settings/ui.rs` lays out the settings window, `settings/window.rs` runs it (a borderless window with its own title bar, drawn like the island by `gfx/dashboard/settings_ui.rs`)
- `live.rs`: live activities and the thread that watches the volume and the sensors; `privacy.rs`: which apps use the microphone, camera and location
- `agents.rs`, `json.rs`, `sqlite.rs`: AI tool usage from their logs, a small JSON reader, and OpenCode's database through the SQLite that ships with Windows
- `motion.rs`: the springs behind the clock digits, the pages and the hover highlights (all critically damped, no overshoot)
- `weather.rs`: Open-Meteo weather on a background thread (WinHTTP)
- `gfx/icons.rs`: draws the solid icons (weather, buttons, speaker, tabs) from `gfx/icons_data.rs`, which `tools/gen_icons.py` generates from the bold set of the [Solar Icon Set](https://www.figma.com/community/file/1166831539721848736) by 480 Design (CC BY 4.0, https://creativecommons.org/licenses/by/4.0/), read from Iconify's `solar` collection and flattened to polylines, so the app needs no SVG parser
- `spring.rs`: the spring behind every animation

## Not done yet

**Known gaps**
- Doesn't draw over exclusive-fullscreen apps
- Doesn't re-assert topmost when another topmost window covers it
- No recovery after a GPU reset
- Copied pictures are kept as 24 or 32 bit bitmaps only (at most 6 at a time, up to 64 MB each); other picture formats are not read
- With "Show on every screen", the islands on the extra screens can't take dropped files, the hotkeys only act on the main screen's island, and hiding for full-screen apps follows the main screen only
- The hotkey can be one of four key combinations only, not any key you press; if another app already holds it, it does nothing
- The installer and the program are not code-signed, so Windows SmartScreen asks for confirmation on first run
- The file list for the launcher is rebuilt each time Lumi starts, not kept up to date live, so a file made since then is not found until the next start (or a rebuild in Settings); files on external or network drives are not listed
- The updater only sees published releases, and only works while the repository is public

**Not tested enough**
- Mostly covered by automated tests and spot checks, not by long use on a variety of machines; one and two screens are the only layouts tried
- The installer, updater and uninstaller are covered by tests in scratch folders, and a real update from one published version to the next has been run by hand; other machines and Windows versions are untried

**Planned**
- Controls for downloads (pause, cancel, open) and a history of notifications
- Notification sounds and extras Windows' own notifications lack: rules per app (hide, quiet, important), quiet times and snooze, grouping repeats, and a soft pulse or coloured glow on the island when one arrives
- Quick Claude chats in the island with the Haiku model, pinnable across restarts
- A phone link: scan a QR code, then drag files or text between the PC and the phone's browser

## License

Lumi is released under the [MIT License](LICENSE). The icons it draws are under CC BY 4.0, see Credits.

## Credits

Font: Rubik by The Rubik Project Authors, licensed under the SIL Open Font License 1.1 (`assets/fonts/OFL.txt`), built into the program.

Icons: Solar Icon Set (bold) by 480 Design, licensed under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/), converted to polylines without other changes.
