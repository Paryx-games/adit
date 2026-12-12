# Changelog

## v0.5.0

### Added

- Ctrl K finds actions as well as servers: start, stop or restart a server, back it up, open any of its pages, copy its address, or make a new server, all from the keyboard.
- The console highlights what you search for, counts its warnings and errors, and jumps between them with the arrow buttons or F8 and Shift+F8. Ctrl F goes to the search box.
- Earlier logs, including the server's packed `.log.gz` files and Adit's own copy of the console, open in the console page from the log picker, with the same search and filters.
- **Pick files** on a backup lets you look inside it and bring back only some files or folders, such as one player's inventory or one area of the world, instead of the whole server. Player files show whose they are and region files show which blocks they hold. A safety copy of what they replace is made first.
- A **History** tab on the Players page shows each player's first and last visit, total play time and number of visits, plus the busiest hours of the week. It works for Script and Custom servers too, which now have a Players page showing who is online.
- **Game rules** in Options, under Game settings: keep inventory, mob griefing, day and night, weather, fall damage, phantoms, raids and more as switches with a short explanation each, applied at once on the running server. It works with the rule names Minecraft 1.21.11 introduced as well as the older ones.
- **Discord notifications** in Settings, under Integrations. Add one or more webhooks, send a test, and choose which events go to which: a server coming online or stopping, a crash or a failed start, players joining or leaving, and failed backups. Webhook links stay on this PC and are never shown again.
- **Sleep when empty** in Options, under Automation. After a set time with nobody online, Adit stops the server to free its memory and CPU, and keeps answering on its port: the server list shows "Sleeping, join to wake it", and the first person to join wakes it. Servers show **Sleeping**, with **Wake now** and **Stay stopped**.
- Servers paused by Minecraft's own `pause-when-empty-seconds` (1.21.2 and later) show as **Paused** instead of Online.

### Changed
- The console is tidier: one bar of controls of the same height, a terminal that fills the window with the command box along its bottom, a button to jump back to the newest line, and long lines that wrap under their text instead of under the time.
- Buttons, text boxes, dropdowns and search boxes follow one look, as in Modrinth: the same surface, a fine edge and a soft shadow. Every search box has the same icon and a button to clear it.
- A selected card, such as the software on New server, is now a dark card with a light edge instead of a wash of the theme's colour, which looked red-brown in Retro. Focused fields, open dropdowns and hovered options also get a light edge, so the Retro theme no longer outlines them in orange.

- Dialogs grow out of the button that opened them and shrink back into it when they close.
- Buttons brighten smoothly on hover, and menu items appear one after another a little more gently.
- A new page shows its content straight away while its sections settle in, instead of starting blank.
- Toggle groups, chips, step markers and dropdown buttons have rounded corners instead of full pills, and small all-caps labels are now normal text.
- Icons appear only where they help, so no screen repeats the same symbol. Banners, stat tiles, server cards, list rows and most buttons no longer carry one, finished steps in New server keep their numbers, and settings that shared a symbol each have their own.
- Running programs has a terminal icon, Worlds a globe and Public access a symbol of its own.

### Fixed
- A full disk, a damaged server jar, a file locked by antivirus, a plugin that cannot load, a plugin built for a newer server and an invalid `server.properties` each get a plain banner saying what to do, instead of a bare error.
- Failures nobody handled, a lost internet connection, a failed playit start, an unreadable log list or backups list, and a failed add-on version check are now said on screen instead of only in the console or not at all.
- A switch that cannot be changed showed a grey circle from the hidden check box over its knob.
- Banners and warning tints on OLED were purple. OLED greys are now neutral and tints keep their own colour.
- A long player list no longer asks Mojang for every skin at once and gets turned away. Heads load a few at a time, and wait a minute if Mojang asks to slow down.
- The search box at the top no longer cuts off its own hint.

- Pressing a button shrinks it once, not twice.
- Screen readers name the links in the collapsed side rail and server sidebar.
- Pressing **Start** on a server that is already running no longer copies files from its original folder over the running server when updating from the original folder before each start is on.
- Adit's settings and server list are written to disk before they replace the old copy, so a power cut while saving can no longer leave Adit with an empty server list.
- A restore that cannot finish now also takes away folders and files the backup brought in, and never deletes files an earlier unfinished restore could not put back.
- Changes to `server.properties` made at the same moment, such as a saved setting and the message of the day changing, no longer overwrite each other.
- File names Windows keeps for devices, such as `NUL` or `COM1`, are refused instead of creating nothing.
- The rotating message of the day is written to the folder a script server really runs in.

### Security

- A modpack that would unpack more than 8 GB of its own files is stopped, so a damaged or hostile pack cannot fill the disk.

## v0.4.0

### Added

- A **Customise** menu when creating a server: message of the day with a preview, whitelist, hiding who is online, flight, keeping the gamemode, spawn protection, kicking idle players and view and simulation distance. PvP and command blocks are offered for Minecraft versions before 1.21.9.
- Extra Java arguments can be set while creating a server.
- A server's **Options** are split into sections listed down the side: General, Game settings, Message of the day, Java and memory, Automation, Files and version, and Remove.

### Changed

- Gamemode, difficulty and world type lists have icons and capital letters.
- Options have icons on their headings, settings and lists. Game settings are grouped, each with a line saying what it does, and view and simulation distance are sliders.
- Options only offer PvP and command blocks for Minecraft versions before 1.21.9, which are the ones that read them. They stay in **All properties**.
- **Verify accounts with Mojang** now also says (Online mode).
- Creating a server is now a step by step guide: preset, software, world, customise, server, then a summary to check before creating. **Expand** shows every setting on one page as before, and Adit remembers which you prefer.

### Fixed

- Choosing a preset that does not ask for a particular amount of memory now uses your default from Settings, not 4 GB.

## v0.3.1

### Changed

- Installing an update now shows the installer's progress, and no longer goes through a hidden PowerShell script, which antivirus software could flag.

## v0.3.0

### Added

- Every server has a **Scripts** page. Add your own programs and run them by hand, or when the server starts, is ready, stops, crashes or restarts, after a backup, or when a player joins or leaves. A script server's own script is listed there too.
- The terminal button at the top lists what is running with its latest line. Open one for its full log, to stop it, or to type into it.
- Modded servers have **Export client mods**: it lists what players need, with the dependencies, and saves a `.mrpack` or `.zip` to send to friends.
- Servers added with "Run a server" can now be backed up and restored.
- A script server that fails because its script waits with `timeout` now says so, with what to use instead and a button to open the script. Click the command to copy it.
- The Overview says when Paper, Purpur, Fabric, Quilt, Forge or NeoForge has a newer build for your Minecraft version, and updates it in one click after a backup.
- A new version pops up with what changed in it, and Settings shows the same notes formatted.
- A developer page under Settings, behind a warning: make the next server start fail in any of the ways Adit knows, without running or changing the server, and try every notification, dialog and banner.

### Changed

- Custom servers are now only run: console, files and backups, plus public access and playit. Adit no longer turns on RCON for them or shows TPS, add-ons, worlds or game settings.
- Removing a custom server only takes it off the list. Its files and backups are never deleted, and the page says so instead of "Danger zone".
- Servers added with "Run a server" are labelled Script instead of "Available locally". Point at Script or Custom to see what it means.
- Public access for a custom server is a single page with its own playit program, port forwarding and your domain, without the setup guide or Bedrock.
- A playit program chosen for a custom server runs hidden inside Adit instead of in its own window. On the Scripts page, it and any script can be shown in a terminal window instead. A new terminal button at the top shows what it and Adit's own playit are printing.
- The Content page is now called Mods or Plugins, after what the server takes.
- Uptime on the Overview counts every second with rolling digits, and is hidden while the server is offline.
- A server's error and progress banners float at the top of all its pages while you scroll, and the lost connection strip floats above everything, without moving the page. The older service strip can be dismissed.
- The startup screen is one flat surface with only the window buttons, and a failed connection animates in. The top bar and sidebar icons follow as it leaves.
- Buttons in error and warning notices are red or orange to match, instead of green.
- Check boxes fill with the theme colour, and the tick draws in from the bottom.
- Software icons and names beside a server stay grey, and fade into their colour when you point at them.
- New fonts: Geist for the interface and Sora for headings, instead of Inter.
- A newer Adit replaces an older background service by itself. While servers are running it waits for them
  to stop, and opening Adit asks whether to restart it at once.

### Fixed

- Quitting Adit no longer leaves a new background service running, which could stop an update installing.
- Missing mod warnings leave out what only players' computers need and what your server software cannot load. Where Adit cannot tell, you can dismiss the warning.

## v0.2.0

### Your own servers

- Add a server Adit does not manage: give it a script (`.bat`, `.cmd`, `.ps1`, `.sh`) or a command and a
  folder. It gets start, stop and restart, the console, players, memory and CPU, connection details,
  public access, the file browser, crash recovery and start with the service. Adit never changes or deletes
  its files.
- The folder the script changes into is found, so the port and files are the server's own. A playit program
  kept there, or one you point to, can be run with the server.

### Servers and content

- Create a server from a modpack on Modrinth or from a `.mrpack` file.
- Let Bedrock players join Paper, Purpur, Fabric and NeoForge servers with one switch.
- Installing content shows what comes with it. Adit warns about missing dependencies and before risky
  changes, such as removing something another mod needs or changing the Minecraft version.
- A server that fails says why in plain words and offers a fix: more memory, another Java or port, a
  missing mod, turning a broken file off, or accepting the EULA.
- Duplicate a server.
- New backups can also be copied to a second folder, such as one that syncs online.
- The Overview shows playit: its tunnel address, and for your own servers whether it runs with them.

### Interface

- Adit lives in the tray. Closing the window leaves running servers going, and starting with Windows opens
  no window.
- The computer stays awake while a server runs.
- Alerts for crashes, failed schedules and backups, and a changed playit address.
- Right-click a server in the sidebar for its actions, and hover it to see its software.
- Choose which tab servers open on.
- Each server software shows its mark in its own colour, presets have icons, and "All icons" opens many
  more server pictures to choose from.
- Sidebar tooltips sit beside the sidebar instead of covering it.

## v0.1.0

First release of Adit, a Windows panel for running Minecraft servers.

### Servers

- Create a server (Vanilla, Paper, Fabric, Forge, NeoForge and more) from a preset, or import an existing
  folder. Imports are copied into Adit, can be synced with the original by hand, after a clean stop or
  before a start, and never delete anything. The Minecraft version of an imported folder is detected from
  the jar, the folders a server downloads, `logs/latest.log` and the world's `level.dat`.
- Each server can live in its own folder, chosen when it is created or changed later. Adit's own data and
  backups stay in its data folder.
- Start, stop, restart and force kill, with a live console, memory and CPU history, TPS and player counts.
- Crash recovery with a delay, a limit within a time window, optional backoff and a choice for clean exits.
- Scheduled restarts, starts, stops, backups and console commands (daily, on chosen days or every so often),
  with chat warnings before a restart or stop.
- Optional start at Windows sign-in, without a window. A notification says which servers keep running when
  the window is closed.
- Server icons from a local file (PNG, JPEG, GIF including animated, WebP, BMP, ICO, TIFF and more) or the
  server's own `server-icon.png`. An uploaded icon is also written to `server-icon.png`, so Minecraft shows
  it in the multiplayer list.
- A message of the day editor with a formatting toolbar, a preview drawn like Minecraft's server list, and
  optional rotation between several messages.

### Players and files

- Online players with where they connected from, and a player page with the inventory and ender chest drawn
  like the game's own, plus gamemode, dimension and position. Changes show at once, are checked against the
  server and are put back with a message if they did not happen.
- Mods and plugins from Modrinth and CurseForge, with update checks and an offer to restart a running
  server after an install.
- A file browser and editor built on Monaco, with syntax colouring for the formats Minecraft uses.

### Backups

- Manual and automatic zip backups of the whole server or only its worlds.
- Timed closely: any interval from 5 minutes, chosen weekdays, a window of hours (also through midnight),
  only while players are online or only while nobody is, skipped when nothing has changed, and optionally
  after a clean stop.
- Old automatic backups are pruned by count and age, on a timer or on demand. The newest always stays.

### Public access

- A setup guide that recommends port forwarding first and playit.gg when forwarding is not possible.
- playit.gg inside Adit: the official agent is downloaded and verified, an account is linked by browser
  approval, and tunnels are created, reused or removed per server.
- Custom domains through an SRV record, with the exact record to copy and a check through Cloudflare's
  public DNS.
- UPnP port opening, carrier-grade NAT detection and a connection test from the internet.

### Interface

- A background service runs servers, schedules and backups, and the window reconnects to it by itself.
- Light, dark and retro themes, a start-up screen, notifications that stack and can be copied, and
  controls drawn by Adit (dropdowns, number boxes, time pickers, sliders, check boxes) that stay open
  after a choice.
- Short, ease-out animations for page changes, menus and confirmations, switched off by the system's
  reduced motion setting.
- Keyboard and screen reader support: a skip link, focus and announcements on page changes, focus trapping
  in dialogs and labelled status and progress.
- Settings that are not saved prompt on leaving, with Save changes next to Discard.
- Updates are checked against the checksum published with each release and installed in one click.
- A development log in the terminal in debug builds, or with `ADIT_DEV=1`, with secrets hidden.
