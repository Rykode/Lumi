# Lumi

A Dynamic Island for Windows, written in Rust. It's a plain Win32 window drawn with DirectComposition and Direct2D, so there's no UI framework in the way.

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

- The closed notch (and the pill) shows the date, the time and the weather as plain heavy type in a row close together in the middle: the weekday's first letter (first two letters when another day starts with the same one: TU, TH, SA, SU) and a dot in grey and the date with two digits after it (W.09, TH.13), lying on their side against the time and reading upwards, on the left, the hour in white, a colon and the minutes in the accent colour in the middle, and the weather icon in a deeper tint of the accent behind the temperature, which overlaps its right half, on the right, the time and the weather standing on one baseline. The row shrinks to fit a small notch. "Date and weather when closed" in Settings turns the two outer groups off, leaving the time. The notch is 220 by 45 by default (the sliders go from 140 by 24 to 360 by 80). "Corner roundness" (Settings, Look) goes up to 300%: the closed notch takes all of it, up to a bottom edge that is a half circle, while the open notch stops at 150% so its cards still fit
- One Material 3 Expressive look across the whole app, apart from the closed notch's own design (the open notch, the settings window and the pop-up chips share it, `src/gfx/funk.rs`): tonal containers taken from the theme accent (surfaces in a tinted neutral, the clock card in a deep tint of the accent, the weather card in the accent turned to another hue, with a big dim icon behind the temperature); a family of scalloped shapes (cookie, sunny, flower, clover) for icons and markers, so the chips' icons, the folders and files, the theme swatches, today's day and the section bullets each get their own; the play button is a sunny shape that turns while music plays, in a connected group with previous and next that are round at the outer ends and small-cornered where they meet; sliders are thick tracks that part around a tall pill handle; switches are wide tonal tracks whose knob turns as it slides and carries a tick when on; the selected tab is the accent container; headings and titles are in emphasised weights, Settings has a display-size title next to its gear in a flower, and the big numbers are in the heaviest face; the cover art is a soft square set a little crooked and the week number lies on its side along the clock card's edge
- The calendar's agenda shows each day as a small heading pill (in the accent tone for today) and each event as a pill: a darker chip with the time (or All day) at its left, the title, and how long it lasts; timed events are in the accent's tone and all-day ones in the other
- Music playing: the collapsed notch keeps its cluster of date, time and weather, and the song's cover turns slowly behind the time as a big round picture whose top half is cut off by the top edge, so a half-disc hangs from it (one turn every twelve seconds). The moving bars are gone. "Music when closed" in Settings turns the cover, the waves and the glow off
- While music plays the closed notch's bottom edge ripples like a wave (the same moving-bars switch in Settings controls it); a thin line in the colour of the song's cover runs along the middle of the rippling bottom edge and fades out towards both ends, with a soft gradient of the same colour rising from it behind the clock and the cover, so it all merges with the black. the waves follow the music itself: Lumi listens to what the PC is playing (nothing is recorded or kept, and only while the waves show), the middle of the edge moves with the bass and the ends with the treble, every beat pushes the edge down and lights the line, and louder parts make the waves travel faster. "Music wave intensity" (Settings, Look) makes the ripples stronger or weaker, from none to twice the default. It all flattens as the notch opens
- Buttons, cards and the player answer the pointer with a springy swell on hover and squash on press
- Hover: expand into the dashboard (clock and week, weather, CPU and memory, music)
- Music: previous, play/pause, next, click or drag the wave to seek; click the player row for the music app's own volume, with an arrow that opens a volume slider for every app making sound
- Live activities: the closed notch briefly grows to show the volume (a bar and the percentage), a Copied chip with a preview of what you copied, Caps Lock on or off, the Insert key switching between insert and overwrite (Windows keeps no global state for it, so Lumi counts the presses and it can disagree with an app that started in the other mode), and a chip when an app starts using the microphone, camera or location. While one is in use its icon (orange, green, blue) stays in the closed notch. Each can be turned off in Settings, under Pop-ups
- Windows notifications: a new notification grows the closed notch into a two-line chip with the app, the title and the message for five seconds. Lumi only reads them; Windows still shows its own pop-up (there is no safe, supported way to hide it). Turn it off in Settings, More
- Downloads: while a browser is downloading a file, the closed notch grows to show its name, how much has arrived, the speed and a wiggly progress bar (the same kind of wave as the music player's; "Wavy download bar" in Settings, More turns it back into a straight bar) ("Downloading 3 files" when there are several); a round button beside the chip, a small digital clock, the hour over the minutes in the same numerals as the notch's clock,, puts it away, back to the time notch, while the download carries on (the time notch then has a small download button beside it that brings the chip back; its border is a wiggly arc that travels round it and grows from the top as far as the download has got, a short one going round when the size is not known, and it is straight with "Wavy download bar" off); when it finishes it says "Downloaded" with the name and size. Lumi watches the Downloads folder for the browser's unfinished files (`.crdownload` from Chrome, Edge and Brave, `.part` from Firefox, `.opdownload` from Opera, and from download managers `.fdmdownload` from Free Download Manager, `.!qB`, `.!ut`, `.td`, `.bc!`) once a second, reading only names and sizes. For a manager that reserves the whole file at once (Free Download Manager), Lumi also looks at a couple of hundred small places spread over the file and checks whether they are still all zeros, to tell how much has arrived; that is why the progress is right even after Lumi restarts. Nothing is kept or sent anywhere. There is no percentage because browsers do not say how big the file will be. Several downloads from any mix of sources (two browsers, a browser and Free Download Manager, two from the manager) are each followed on their own, even when they share a file name; the wheel over the chip scrolls between them and a paused one says so, with its wiggly bar gone straight. The folders to watch are also found from the browsers' own settings (Chrome, Edge, Brave, Vivaldi, Opera, Firefox) and from where Free Download Manager last saved, and aria2's files are followed too. Any other file in those folders that is 1 MB or more and is seen growing is treated as a download until it stops. Right-click the download chip to send that download away if it is only a leftover file (it comes back if it starts moving again). Installers are not special: any file counts. Turn it off with Settings, More, Downloads. "Folders watched for downloads" (Settings, More, Choose) lists the folders being watched: Downloads always, and any you add with "Add a folder" (click an added one to take it off again), for a browser or download manager that saves somewhere else. They are kept in `%APPDATA%\Lumi\download_folders.txt`
- Several live activities at once (a download, the volume, a copy, a notification): they all stay for their own time, the newest on show, and a round arrow button appears on each side of the closed notch, like the settings button. Click an arrow (or use the wheel over the notch) to move between them, round and round; resting the pointer on an arrow keeps them all from ending, and it does not open the dashboard
- Right click, anywhere on the notch: pin it open, or let it go
- Open notch: the Dashboard and Clipboard tabs across its top switch pages (the page slides); the gear beside it on the right opens the settings window. The mouse wheel turns the pages too (down for the next one, once per flick); on pages with a list or several tools it scrolls those first and turns the page when it reaches the end
- Clipboard page: the text and pictures you copy while Lumi runs, newest first, with a search field (click it and type; Enter keeps the filter, Esc clears it). Click an entry to copy it again, the pin on its right keeps it at the top (pinned text is saved in `%APPDATA%\Lumi\pins.txt`, pinned pictures last until Lumi quits), the wheel scrolls, Clear empties everything that is not pinned. History is kept in memory only (pins aside), and anything a password manager marks private is skipped
- Settings: notch or pill, Celsius or Fahrenheit, what the closed notch shows, clipboard history on or off, city, start with Windows, and Quit Lumi. Saved in `%APPDATA%\Lumi\settings.txt`. "Hide until hovered" (General) keeps the notch out of sight: only a small wide nudge shows at the top edge. Move the pointer onto it and the notch comes out; stay a moment and it opens as usual. Live pop-ups, and the mic/camera/location icons while in use, still show. "Choose apps" (General) opens a list of the apps that have a window open, with a tick on the chosen ones: while a chosen app's maximized (or full-screen) window is showing at the top of the screen, whether or not it has the focus, the notch hides behind its nudge until hovered, as with "Hide until hovered". The chosen apps are kept in `%APPDATA%\Lumi\hide_apps.txt`
- Agents page: one widget per AI tool (Claude Code, OpenCode, Codex): tokens today in large figures, the last five hours and the week, and a bar per day. Scroll the wheel or click the widget to move to the next tool. It reads the logs those tools already keep on this PC (nothing is sent anywhere), and what to watch is chosen in Settings, Agents. Switch on "Claude plan limits" in Settings and the Claude Code row also shows how much of the 5 hour and weekly limits are used: Lumi then asks Anthropic with the login Claude Code already keeps (the token only goes to api.anthropic.com and is never stored or printed). Antigravity is listed but keeps no usage Lumi can read. The Claude plan limits (opt-in in Settings) are read once and kept in `%APPDATA%\Lumi\claude_limits.txt`: opening the page does not ask Anthropic again. They are asked for again only when Claude Code's use has changed since (at most every ten minutes) or when you press the reload button beside the tool's name. A failed or rate-limited ask keeps the last numbers and shows how old they are
- Calendar page: a month grid you can browse (arrows, two months back and three ahead; Today jumps back) with a dot under days that have events. Click a day and the agenda on the right starts from it; on today it also says what is next and in how long. Events show their start and length, Refresh reads the calendar again now. The agenda comes from your Google Calendar. Until a link is added the page walks you through it: "Open Google Calendar" opens its settings, you copy the calendar's "Secret address in iCal format", and "Paste link" takes it from the clipboard (it says if what you copied is not an iCal address). Settings, More has the same Paste link and a Remove button. Read-only, refreshed every ten minutes, and the link is kept in `%APPDATA%\Lumi\calendar.txt`
- Note: a row on the Home page under the player. Click it and type, Enter or clicking away saves, Esc keeps the old text. It is one line, kept in `%APPDATA%\Lumi
ote.txt` (the first line of an older `quicknotes.txt` seeds it), so it survives restarts of the app and the PC. Pinned clipboard text is kept the same way in `%APPDATA%\Lumi\pins.txt`. While you type the island takes the keyboard, and gives it back when you press Esc or click away
- Files page: drag files or folders onto the notch and they are parked (just their paths, in `%APPDATA%\Lumi\shelf.txt`); drag a row out to drop it in another app, which takes it off the shelf, or click a row to open it. Each row also has buttons to show it in its folder in Explorer, to copy its path, and to take it off the shelf; Clear empties the shelf, the wheel scrolls past four rows, and the header counts what is parked
- Widgets are the tiles on the Home page: clock, weather, system, music player and the note. Click the clock, weather or system widget and a glance opens under the music player (clock: local time, UTC, the date and a sun wave with sunrise and sunset for your weather city; weather: the next eight hours plus feels like, humidity, wind, chance of rain, UV index and pressure; system: network and drives). Click again to close it. On the weather widget, click the city name to change the city (it opens the settings window with the city ready to type)

## Source

- `main.rs`: DPI setup and the event loop
- `window.rs`: the window, input, click-through, monitor and DPI changes
- `gfx.rs`: D3D11, swap chain, DirectComposition, text drawing (`gfx/dashboard.rs` draws the cards)
- `island.rs`: island state, sizes and shape
- `clock.rs`: formatted time and date, week number, minute timer maths
- `dashboard.rs`: where the three cards sit, greeting, uptime text
- `system.rs`: CPU, memory, uptime, network speed and drive space
- `audio.rs`: per-app volume (audio sessions)
- `media.rs`: what's playing (Windows media session), cover art, button presses
- `clipboard.rs`: clipboard history (pins, search, pictures) and the clipboard listener
- `clip_image.rs`: reads a copied bitmap and makes its thumbnail
- `settings.rs`: the settings and their file; `settings/ui.rs` lays out the settings window, `settings/window.rs` runs it (a borderless window with its own title bar, drawn like the island by `gfx/dashboard/settings_ui.rs`)
- `live.rs`: live activities and the thread that watches the volume and the sensors; `privacy.rs`: which apps use the microphone, camera and location
- `agents.rs`, `json.rs`, `sqlite.rs`: AI tool usage from their logs, a small JSON reader, and OpenCode's database through the SQLite that ships with Windows
- `motion.rs`: the bouncy clock animation
- `weather.rs`: Open-Meteo weather on a background thread (WinHTTP)
- `gfx/icons.rs`: draws the solid, rounded icons (weather, buttons, speaker, tabs) from `gfx/icons_data.rs`, which `tools/gen_icons.py` generates from the bold set of the [Solar Icon Set](https://www.figma.com/community/file/1166831539721848736) by 480 Design (CC BY 4.0, https://creativecommons.org/licenses/by/4.0/), read from Iconify's `solar` collection and flattened to polylines, so the app needs no SVG parser
- `spring.rs`: the spring behind every animation

## Not done yet

- Not hand-tested on a live desktop
- Doesn't draw over exclusive-fullscreen apps
- Doesn't re-assert topmost when another topmost window covers it
- No recovery after a GPU reset
- Copied pictures are kept as 24 or 32 bit bitmaps only (at most 6 at a time, up to 64 MB each); other picture formats are not read

## Credits

Icons: Solar Icon Set (bold) by 480 Design, licensed under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/), converted to polylines without other changes.
