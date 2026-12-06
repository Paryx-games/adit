# Adit

A desktop panel for running Minecraft servers on your own PC, built with Tauri and Rust.
The design starts from `references/index.html` and is inspired by Modrinth.

> **Windows only.** Adit is built and tested for Windows 10 and 11 on x64. Server processes are tied to
> the app with Windows job objects, autostart uses the registry and the installer is NSIS. Other
> platforms are not supported, and the code is not expected to build or run correctly on them.

## Screenshots

Screenshots are not added yet. Drop PNGs into `docs/screenshots/` and list them here, for example:

<!--
![Overview](docs/screenshots/overview.png)
![Console](docs/screenshots/console.png)
![Options](docs/screenshots/options.png)
-->

## Install

Download the latest `adit-vX.Y.Z-windows-x64-setup.exe` from the
[releases page](https://github.com/Paryx-games/adit/releases/latest). A portable
`adit-vX.Y.Z-windows-x64.exe` is published too (it needs the WebView2 Runtime, which Windows 11 includes).
Each release lists SHA256 checksums, carries a build provenance attestation and links a VirusTotal scan.
Adit can check for new versions itself and installs them after verifying the published checksum.

## Run it

Needs [Rust](https://rustup.rs) and the Tauri CLI (`cargo install tauri-cli --version "^2"`).

```sh
cd src-tauri
cargo tauri dev        # development
cargo tauri build      # release exe and installer
cargo test --workspace # unit and service tests
```

The release build writes `target/release/adit.exe` and an installer in
`target/release/bundle/nsis/`.

## What it does

| Tab      | Features |
|----------|----------|
| Home     | All servers with status, totals, quick start and stop |
| New      | Create Paper, Vanilla, Fabric, Purpur, NeoForge, Forge or Quilt servers from presets, or import an existing folder (copied into Adit, with optional sync back to the original) |
| Overview | Live players, TPS, memory, CPU, console, performance chart, addresses, backups |
| Console  | Full log, filtering, command history, Tab completion |
| Players  | Online players, whitelist, operators, bans; works while the server is offline too |
| Content  | Install, update, disable and remove plugins, mods or datapacks from Modrinth or CurseForge; links to their pages; import from any folder |
| Worlds   | Create, switch, duplicate, reset and delete worlds, with superflat and void options |
| Files    | Browse, edit, add, rename and delete files; drag and drop to add |
| Backups  | Manual and scheduled zip backups, restore with an automatic safety copy |
| Options  | Memory, Java, JVM flags, crash recovery, schedules, port helper, `server.properties`, version changes, removal |
| Settings | Themes, defaults, Java runtimes, background service, logs, updates |

Java is detected automatically. If no suitable version is installed, a Temurin runtime is downloaded.

Animations live in `src/js/motion.js` and `src/motion.css`. They are switched off when Windows has
animation effects turned off (`prefers-reduced-motion`).

## Interface and service

Adit is two parts in one executable. The **service** (`adit.exe --service`) runs your servers,
schedules, backups and updates, with no window. The **interface** is the window you see; it shows and
controls the service over a local connection, and starts the service if it is not running yet.

- Closing the window can leave the service running, so servers, schedules and backups carry on. Choose
  what happens in Settings under Background service, or answer when you close the window.
- The service runs as your user, with no administrator rights and no Windows service to install. It
  listens only on `127.0.0.1` and every call needs a random token stored in `service.json` in the data
  folder.
- If the window loses the service it says so and reconnects by itself. Servers are not affected.
- Switching on "Start the service when I sign in to Windows" runs it without a window at sign-in, which
  is what lets servers set to start with the service and schedules work with no window open.
- Windows ends the server processes with the service if it is killed. With "Start servers again if Adit
  stopped unexpectedly" on, servers that were running start again the next time the service runs.
  Windows logoff and shutdown are handled on a best effort basis, so a hard power loss can still cost
  you the last few minutes of world data.

## Crash recovery

In a server's Options, **Crash recovery** restarts it when it stops without being asked to (stopping it
yourself, or an Adit shutdown, never counts). You choose the delay before restarting, how many restarts
are allowed within a time window (default 3 in 10 minutes), whether the delay doubles each time up to
15 minutes, and whether a clean exit also counts. After too many restarts it is left stopped, with the
reason in the console. Crash recovery is off by default.

## Schedules

A server's Options also hold **Schedules**: restart, start, stop, back up or run a console command,
either every day at a time, on chosen days, or every so often. Restarts and stops can warn players in
chat first (for example 10, 5 and 1 minutes before). Times use this computer's time zone. A slot that
passes while the service is not running is skipped, not run late.

## Port helper

Options also has a **Network** card. It can open the game port on your router with UPnP while the
server runs (and close it again), and **Check connection** looks at whether the server is listening, the
local address, whether your router has a public address or sits behind carrier-grade NAT (where
forwarding cannot work), and whether UPnP is available. **Test from the internet** goes further and asks
`api.mcsrvstat.us` to connect to your public address and port. That sends it those details, so Adit asks
you to confirm first. Many routers keep UPnP off, and then the port still has to be forwarded by hand.

## Logs

Adit keeps its own copy of each server's console, starting a new file at a size you set (default 10 MB)
and keeping a set number of files (default 5). The Minecraft `logs` folder of each server is pruned,
oldest first, once it passes a size cap (default 200 MB). Both limits are in Settings, and 0 switches
them off.

## Accessibility

The interface works with the keyboard and screen readers: a skip link, focus moves to the new page
and its name is announced on every navigation, dialogs hold focus and close with Escape, errors are
announced as alerts, and status dots and progress bars have text alternatives. All themes keep text at
a 4.5:1 contrast or better, checked by `node scripts/contrast.cjs`. This was reviewed by reading and
automated checks, not with a screen reader on every page, so please report anything that gets in the way.

## Things to know

- **Live monitoring uses RCON.** TPS and player locations are read over RCON, which Adit enables with a
  random 32 character password. Minecraft listens for it on all interfaces, so do not forward the RCON
  port (25575 and up) on your router. It can be turned off per server in Options.
- **TPS needs Minecraft 1.20.3 or newer, or Paper or Purpur.** Where it can never be read, the TPS and
  tick time readings are greyed out and say why on hover.
- **CurseForge needs your own API key** from [console.curseforge.com](https://console.curseforge.com/),
  pasted into Settings. It is stored in plain text in `panel.json` and sent only to CurseForge. Authors
  who forbid third party downloads are respected: Adit links to the page instead.
- **Imported servers are copies.** Importing copies the folder into Adit's servers folder and runs the
  copy, marked "Imported from this PC". The original is never changed unless you sync, which only adds
  or replaces newer files and never deletes. Sync from the server's Options, or turn on copying back
  after a clean stop and picking up changes before a start. Large worlds take a while to copy.
- **Upload folder** reads jar and zip metadata to sort mods, plugins and datapacks, and also offers
  worlds and a `config` folder. Existing files are kept unless you choose to replace settings.
- **Playing over the internet** needs the game port reachable from outside: switch on UPnP in Options
  or forward the port on your router (see Port helper).
- Forge, NeoForge and Quilt are installed by running their official installers in the server folder. Player skins are fetched from Mojang by name, and item pictures come from the official game download for the server's version (about 30 MB, fetched the first time a player page needs it). Inventories can be edited while the player is online; offline players are shown from their last save, read only.

## Data

Everything lives in `%APPDATA%\dev.adit.panel`: `panel.json`, `servers/`, `backups/`, `java/` and
`logs/`, plus `service.json` (the connection details while the service runs), `service.lock` and
`running.json` (which servers were running). Set `ADIT_DATA_DIR` to use another folder, for example
when testing.

## Support the Project

If Adit saves you time or you enjoy using it, you can support its development on Ko-fi. Donations are completely optional, but greatly appreciated.

<a href="https://ko-fi.com/paryx">
  <img src="https://jmcrafter26.github.io/badges/donate/kofi-plural-alt/compact.png" alt="Support me on Ko-fi" height="44">
</a>

## Contributing and security

See [CONTRIBUTING.md](CONTRIBUTING.md) for the layout and checks, [SECURITY.md](SECURITY.md) to report a
vulnerability, [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) for how we work together, and [CHANGELOG.md](CHANGELOG.md) for what changed in each version.

## License

[MIT](LICENSE)
