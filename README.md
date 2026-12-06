# Adit

A desktop panel for running Minecraft servers on your own PC, built with Tauri and Rust.
The design starts from `references/index.html` and is inspired by Modrinth.

## Run it

Needs [Rust](https://rustup.rs) and the Tauri CLI (`cargo install tauri-cli --version "^2"`).

```sh
cd src-tauri
cargo tauri dev        # development
cargo tauri build      # release exe and installer
cargo test             # unit tests
```

The release build writes `target/release/adit.exe` and an installer in
`target/release/bundle/nsis/`.

## What it does

| Tab      | Features |
|----------|----------|
| Home     | All servers with status, totals, quick start and stop |
| New      | Create Paper, Vanilla, Fabric, Purpur, NeoForge, Forge or Quilt servers from presets, or import an existing folder |
| Overview | Live players, TPS, memory, CPU, console, performance chart, addresses, backups |
| Console  | Full log, filtering, command history, Tab completion |
| Players  | Online players, whitelist, operators, bans; works while the server is offline too |
| Content  | Install, update, disable and remove plugins, mods or datapacks from Modrinth or CurseForge; links to their pages; import from any folder |
| Worlds   | Create, switch, duplicate, reset and delete worlds, with superflat and void options |
| Files    | Browse, edit, add, rename and delete files; drag and drop to add |
| Backups  | Manual and scheduled zip backups, restore with an automatic safety copy |
| Options  | Memory, Java, JVM flags, `server.properties`, version changes, removal |
| Settings | Themes, defaults, Java runtimes |

Java is detected automatically. If no suitable version is installed, a Temurin runtime is downloaded.

Animations live in `src/js/motion.js` and `src/motion.css`. They are switched off when Windows has
animation effects turned off (`prefers-reduced-motion`).

## Things to know

- **Servers run only while Adit is open.** Closing the window asks first, then saves and stops them.
  Scheduled backups also need Adit open. If Adit itself is killed, Windows ends the server processes
  with it.
- **Live monitoring uses RCON.** TPS and player locations are read over RCON, which Adit enables with a
  random 32 character password. Minecraft listens for it on all interfaces, so do not forward the RCON
  port (25575 and up) on your router. It can be turned off per server in Options.
- **TPS needs Minecraft 1.20.3 or newer, or Paper or Purpur.** Where it can never be read, the TPS and
  tick time readings are greyed out and say why on hover.
- **CurseForge needs your own API key** from [console.curseforge.com](https://console.curseforge.com/),
  pasted into Settings. It is stored in plain text in `panel.json` and sent only to CurseForge. Authors
  who forbid third party downloads are respected: Adit links to the page instead.
- **Upload folder** reads jar and zip metadata to sort mods, plugins and datapacks, and also offers
  worlds and a `config` folder. Existing files are kept unless you choose to replace settings.
- **Playing over the internet** needs the game port forwarded on your router.
- Forge, NeoForge and Quilt are installed by running their official installers in the server folder. Player skins are fetched from Mojang by name, and item pictures come from the official game download for the server's version (about 30 MB, fetched the first time a player page needs it). Inventories can be edited while the player is online; offline players are shown from their last save, read only.

## Data

Everything lives in `%APPDATA%\dev.adit.panel`: `panel.json`, `servers/`, `backups/` and `java/`.
Set `ADIT_DATA_DIR` to use another folder, for example when testing.
