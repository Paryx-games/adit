# Changelog

Releases are tagged `vX.Y.Z`. The section for a tag is used as its GitHub release notes, so every
release needs a `## vX.Y.Z` heading here before it is tagged.

## Unreleased

### Added
- Each server can live in its own folder: choose "Store it somewhere else" when creating one, or move an existing stopped server from its options. Adit's own data and backups stay where they are.
- Uploading a server icon also writes `server-icon.png` (64 by 64) into the server folder, so Minecraft shows it in the multiplayer list after the next start.
- Old automatic backups can be pruned every so many hours, by count and by age (for example older than 14 days), with a Prune now button. The newest automatic backup always stays.
- Backups can be timed closely: any interval from 5 minutes, only on chosen weekdays, only inside a window of hours (including through midnight), only while players are online or only while nobody is, skipped when nothing has changed, and optionally also after a clean stop. Older hourly settings keep working.
- Dropdowns stay open after a choice is clicked, so several can be tried. Enter, Escape or a click outside closes them.
- Each online player shows where they connected from: this computer, the local network, a playit tunnel or a direct address.
- After installing a mod or plugin on a running server, Adit offers to restart it.
- The server icon can be uploaded from the MOTD section.
- Leaving settings with unsaved changes offers Save changes next to Discard and Stay.
- Closing the window while servers keep running shows a Windows notification saying which ones.
- Refresh icons turn when pressed, ticks draw themselves in, buttons scale to 0.97 on press, switch knobs stretch while moving, and the sections of settings settle in one after another.
- Shared custom controls (`src/js/ui.js`): dropdowns, number boxes with - and + buttons, a time picker, sliders and check boxes are drawn by Adit instead of the browser, and apply to every page without changes.
- A player's gamemode buttons have icons, and the dimension and the X, Y and Z position are shown separately with their own icons.
- Changes on a player's page (gamemode, healing, feeding, inventory and ender chest slots) show at once, are checked against what the server reports, and are put back with a message if they did not happen.
- A development log. In debug builds, or with `ADIT_DEV=1`, the terminal Adit was started from shows every call the window makes (with secrets hidden) and its result, why a request was rejected, config saves, server launches, console replies, live monitoring and whether anything is listening where each playit tunnel sends players. The window repeats its calls in the browser console, or after `localStorage.setItem("adit.dev", "1")`.

- The app is split into an interface and a background service. The service runs servers, schedules and
  backups; the window only shows and controls it, and reconnects by itself if the connection drops.
- Crash recovery: restart a server after a crash with a delay, a limit within a time window, optional
  backoff and an option for clean exits. Servers that were running when the service itself was killed
  can start again next time it runs.
- Scheduled restarts, starts, stops, backups and console commands (daily, on chosen days, or every so
  often), with chat warnings before a restart or stop.
- Port helper: opens the game port on the router with UPnP, spots carrier-grade NAT, and can check from
  the internet on request.
- Log rotation for Adit's console logs and a size cap for each server's `logs` folder.
- Optional start at Windows sign-in, without a window.
- Update check and one-click install, verified against the checksum published with each release.
- Importing a server now copies the folder into Adit's servers folder, so the original is left alone. An
  imported server is marked as imported from this PC, and can be synced with its original folder by
  hand, after a clean stop, or before a start. A sync only adds or replaces newer files and never
  deletes. Import is also reachable from the upload button on the Your servers page.
- The Minecraft version of an imported folder is detected from more places: the jar, the folders a
  server downloads, `logs/latest.log` and the world's `level.dat`. The interface says where it came from.
- Server icons can come from a local file (PNG, JPEG, GIF including animated, WebP, BMP, ICO, TIFF and
  more) or from the icon the Minecraft server itself uses (`server-icon.png`).
- Once the playit agent is installed and linked, Adit starts it and creates the tunnel by itself, with a
  full window progress message while playit hands out the address.
- The SRV record card detects the domain's DNS provider when you check the record, and shows a tip that
  fits it (for example keeping the proxy off on Cloudflare).
- The last step of the Public access guide lists `localhost:<port>` for joining from the same PC.
- The Files page uses the Monaco editor (the editor from VS Code): syntax colouring, find, word wrap, and
  checking and formatting for JSON, CSS and HTML. It also has a filter, sortable columns, a right-click
  menu, and a dismissable note in the mods and plugins folders that points to the Content page.
- A message of the day editor with a formatting toolbar and live preview, and an option to rotate several
  messages on a schedule. Minecraft only reads the message at start, so Adit writes the right one before
  each start.
- Settings is split into pages (Appearance, Servers, Background service, Updates and about, Integrations).
- Keyboard and screen reader improvements: skip link, focus and announcements on page changes, a
  focus trap in dialogs, labelled status indicators and progress bars, and an alert role on errors.

- Public access tab on each server, separate from Settings and Options. It opens as a setup guide with
  a way to skip to the settings, and recommends port forwarding first and
  playit.gg when forwarding is not possible, and keeps UPnP, the connection check and the internet test.
- playit.gg set up inside Adit: download the official agent (verified against the GitHub checksum),
  link an account by browser approval, start or stop it, optionally start it with the service, and
  create a tunnel per server. An advanced Cloudflare Tunnel guide notes that every player needs `cloudflared` too.
- Custom domain through an SRV record, with the exact record to copy and an optional check through
  Cloudflare's public DNS. If the playit address changes, Adit shows a notice and a dot on Public
  access so the record can be updated.
- Public access remembers which step of the guide you were on, and the full window "creating your tunnel"
  message comes back if you leave the page and return while it is still being made.
- If tunnels already exist on your playit account, you can pick one to use for a server before a new one is
  made. With none, one is created automatically. Extra tunnels pointing at the same server can be removed.
- Monaco colours more of the files in a server folder: TOML, `.properties`, `options.txt`, Forge `.cfg`,
  HOCON `.conf`, `.mcfunction`, Skript and logs, alongside the YAML, JSON and INI it already knew.
- The message of the day preview is drawn like Minecraft's server list: dirt background, the server icon, the
  player count and ping bars, and obfuscated text that really changes letters. It uses the Monocraft font
  (SIL Open Font Licence), which resembles but is not Minecraft's own font.
- A lot more logging in the terminal `cargo tauri dev` runs in, especially for playit: every request with its
  result and timing, the agent's own output, and a summary of the tunnels whenever it changes.

### Changed

- A start-up screen shows the "Adit GUI Client" and "Adit Service" connecting, with a retry when the
  service cannot be reached.
- Notifications sit bottom right as a stack with the newest in front, a dismiss button, and pause while
  the pointer is over them.
- Non-essential animations were removed, except the circular theme change and menus, whose rows now ease in one after another, and tooltips now look like Modrinth's.
- The Public access guide shows short a, b, c steps for port forwarding and playit.gg, with Expand for
  the full view. Page headers have one consistent height.
- Notifications keep one width, and clicking one copies its text.
- Switching from one server to another is animated.
- Progress banners use the theme's green (red on failure) instead of a blue card with a green bar.
- "Check for updates" sits on the same row as the Installed and Browse tabs.
- The Network card moved out of a server's Options to its Public access tab.
- Text and status colours in the light, dark and retro themes were adjusted to reach a 4.5:1 contrast.
- The content security policy is stricter (no objects, frames, base URIs or form posts).
- "Start with Adit" is now "Start with the service", and the old per-server auto restart option is
  replaced by crash recovery.
- The public address on the Overview is now the playit tunnel address and follows it automatically. Using your
  own address is an override in the server's Options that has to be switched on. An address typed in before
  this change is kept as an override.
- An automatic tunnel request never adds to tunnels the account already has, whichever port they use.
- A player's inventory is drawn like the game's own: armour, off hand, the three rows and the hotbar. The ender chest
  opens from a button in a window of its own.
- The Overview shows the domain as the public address once its SRV record has been found, with the tunnel address
  behind Expand.
- Results on the Public access page (connection checks, SRV records found) are shown as notifications instead of
  small lines in the page. Once a domain's SRV record is seen to lead to the tunnel, the domain step shows it as
  detected, and the setup guide's "Skip for now" becomes "Next". The record is looked up again every time the
  service starts (this sends the domain to Cloudflare's public DNS), so the guide reflects what is really there.

### Fixed
- Progress bars start empty and fill up, instead of starting full and dropping.
- Some pages could be scrolled sideways far past their content.
- The message of the day did not ask to be saved when changed, and its server icon preview failed to load.
- Overshooting and spinning animations (the gamemode icon pop, larger hover scales) are now small and plain.
- The playit agent now starts with a server when an account is linked, so a tunnel works without switching on start with the service. Before, nothing started it and players could not connect.
- Items placed in a slot are limited to 1 to 64, and the item picker no longer animates items out of its box while searching.

- The setup guide's "Skip for now" now turns into "Next" once the record is found (the saved flag was being dropped).
- The collapsed "All properties" card no longer has its heading squashed against the bottom edge.
- Servers that share a port now all find the playit tunnel for it, so the setup guide no longer stalls on a
  tunnel that exists.
- A refused playit key no longer shows the raw reply from playit.gg.
- Unlinking the playit account (or having its key refused) now forgets the tunnels, the address shown to
  players and any SRV record set up for a tunnel, as if they had never existed. A record that exists in DNS
  is ignored, and one that leads somewhere else, such as your router, is left alone.
- Several playit tunnels for one server no longer make the address flip between them. One is chosen
  deterministically and kept, and a second tunnel is never requested while one is being made or waiting for
  its address.
- The wizard no longer creates a second tunnel behind your back. When the playit account already has tunnels,
  both the setup guide and the settings view ask which to use (or whether to make a new one), the choice is
  remembered, and only with no tunnels at all is one made automatically.
- Whether a playit tunnel is "still waiting" is judged from the account list, because the agent's own count
  flickers while a finished tunnel reconnects.
- A playit key that the service has rejected is forgotten and you are asked to link the account again.
- The playit tunnel address is now read from the account's tunnel list as well as the agent, so a tunnel
  that was created no longer shows as missing.
- The tunnel progress message covers only the page, not the sidebars.
- Buttons in page headers share one size, and server cards line up.
- Unlinking playit now clears the playit address that the Overview still showed, and stale agents left by
  an earlier run are ended before a new one starts.
- Switching servers no longer flashes black, and the playit tunnel no longer flickers between "create a
  tunnel" and its address.
- Public addresses on the Overview stay on one line, and problems on the Public access page appear as
  notifications instead of inline messages.
- The default window is larger.
- The playit agent now gets a named pipe path, so it starts on Windows.
- A new playit tunnel no longer reports failure while playit is still handing out its address. Adit keeps
  looking every couple of seconds and does not create it twice.
- Opening a link in the browser (such as the playit approval page) was refused by the app's permissions.

## v0.1.0

Initial import of the Adit panel.
