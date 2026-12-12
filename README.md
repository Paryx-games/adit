<a id="readme-top"></a>

<div align="center">
  <a href="https://github.com/Paryx-games/adit">
    <img src="src-tauri/icons/128x128@2x.png" alt="Adit" width="128">
  </a>

  <h3 align="center">Adit</h3>

  <p align="center">
    A lightweight Windows panel for running Minecraft servers on your own PC, built with Tauri and Rust. Live stats, one-click setup, backups, schedules and easy ways to let friends join.
    <br />
    <a href="https://adit.gitbook.io/docs"><strong>Explore the docs »</strong></a>
    &nbsp;|&nbsp;
    <a href="#download"><strong>Download Adit »</strong></a>
    <br />
    <br />
    <a href="https://github.com/Paryx-games/adit/issues/new?template=bug_report.yml">Report Bug</a>
    &middot;
    <a href="https://github.com/Paryx-games/adit/issues/new?template=feature_request.yml">Request Feature</a>
  </p>

  <p align="center">
    <a href="https://github.com/Paryx-games/adit/actions/workflows/ci.yml">
      <img src="https://img.shields.io/github/actions/workflow/status/Paryx-games/adit/ci.yml?branch=main&event=push&label=ci&logo=github&logoColor=white&color=16a34a" alt="ci">
    </a>
    <a href="https://github.com/Paryx-games/adit/actions/workflows/release.yml">
      <img src="https://img.shields.io/github/actions/workflow/status/Paryx-games/adit/release.yml?label=release&logo=github&logoColor=white&color=15803d" alt="release">
    </a>
    <a href="https://github.com/Paryx-games/adit/releases/latest">
      <img src="https://img.shields.io/github/v/release/Paryx-games/adit?label=github%20latest&logo=github&logoColor=white&color=22c55e" alt="GitHub latest release">
    </a>
    <img src="https://img.shields.io/github/downloads/Paryx-games/adit/total?label=downloads&logo=github&logoColor=white&color=4ade80" alt="downloads">
    <img src="https://img.shields.io/github/license/Paryx-games/adit?label=license&logo=github&logoColor=white&color=3b82f6" alt="license">
    <img src="https://img.shields.io/github/stars/Paryx-games/adit?style=flat&label=stars&logo=github&logoColor=white&color=0ea5e9" alt="stars">
    <img src="https://img.shields.io/github/issues/Paryx-games/adit?label=issues&logo=github&logoColor=white&color=10b981" alt="issues">
  </p>
</div>

<details>
  <summary>Table of Contents</summary>
  <ol>
    <li><a href="#about-the-project">About The Project</a></li>
    <li><a href="#features">Features</a></li>
    <li><a href="#screenshots">Screenshots</a></li>
    <li>
      <a href="#download">Download</a>
      <ul>
        <li><a href="#system-requirements">System Requirements</a></li>
      </ul>
    </li>
    <li><a href="#security-notice">Security Notice</a></li>
    <li><a href="#usage">Usage</a></li>
    <li><a href="#public-access">Public access</a></li>
    <li><a href="#how-it-works">How it works</a></li>
    <li><a href="#things-to-know">Things to know</a></li>
    <li><a href="#support-the-project">Support the Project</a></li>
    <li><a href="#contributing">Contributing</a></li>
    <li><a href="#reporting-issues--requesting-features">Reporting Issues & Requesting Features</a></li>
    <li>
      <a href="#building-from-source">Building From Source</a>
      <ul>
        <li><a href="#prerequisites">Prerequisites</a></li>
        <li><a href="#build">Build</a></li>
      </ul>
    </li>
    <li><a href="#development-commands">Development Commands</a></li>
    <li><a href="#license">License</a></li>
  </ol>
</details>

## About The Project

![Rust](https://cdn.jsdelivr.net/gh/JMcrafter26/badges@main/src/assets/built-with/rust/cozy.svg)
![Tauri](https://cdn.jsdelivr.net/gh/JMcrafter26/badges@main/src/assets/built-with/tauri/cozy.svg)
![Windows](https://cdn.jsdelivr.net/gh/JMcrafter26/badges@main/src/assets/supported/windows/cozy.svg)

A Windows panel for running Minecraft servers on your own PC. Create Paper, Vanilla, Fabric, Purpur, NeoForge, Forge or Quilt servers in a few clicks, watch them live, install content from Modrinth and CurseForge, and let friends join over the internet. The interface is inspired by Modrinth's, but is not an exact copy of it.

> [!NOTE]
> **Windows only.** Adit is built and tested for Windows 10 and 11 on x64. Server processes are tied to the app with Windows job objects, autostart uses the registry and the installer is NSIS. Other platforms are not supported.

> [!NOTE]
> This project is independent and is not affiliated with, endorsed by, or sponsored by Mojang, Microsoft, Modrinth, CurseForge or playit.gg.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Features

- **Quick setup** - Create a server from a preset or a Modrinth modpack, or import an existing folder. Java is detected, and a Temurin runtime is downloaded when none fits
- **Your own servers** - Run a server from your own script or command, with the console, files, scripts, backups and public access. Custom servers are only run: Adit does not manage them, and changes their files only when you do, in Files or by restoring a backup
- **Live overview** - Players, TPS, memory, CPU, a performance chart and the console in one place
- **Mods and plugins** - Install, update, disable and remove plugins, mods and datapacks from Modrinth or CurseForge, or upload a folder, with dependencies shown before installing
- **Sharing mods** - Export the mods players need as a `.mrpack` or `.zip`, dependencies included
- **Bedrock players** - Let them join Paper, Purpur, Fabric and NeoForge servers with one switch
- **Players and worlds** - Whitelist, operators and bans (also while offline); create, switch, duplicate and reset worlds
- **Files and backups** - Browse and edit server files, manual and scheduled zip backups, and restore with an automatic safety copy
- **Scripts** - Run your own programs by hand or when a server starts, stops, crashes, backs up or a player joins, and watch or type into them from the terminal button
- **Software updates** - Adit says when your server software has a newer build, and updates it after a backup
- **Crash recovery and schedules** - Restart after a crash with limits and backoff, and schedule restarts, starts, stops, backups and console commands with chat warnings
- **Public access** - A per-server guide for port forwarding, UPnP, a connection check, [playit.gg](https://playit.gg) set up inside Adit, and your own domain through an SRV record, with a notice when a tunnel address changes
- **Interface and service** - A tray icon and a background service keep servers, schedules and backups running with no window open, with alerts when something fails
- **Imported servers** - Imports are copied into Adit, marked "Imported from this PC", with optional syncing back to the original folder
- **Accessible** - Keyboard and screen reader support, and every theme keeps text at a 4.5:1 contrast or better

> [!IMPORTANT]
> Live monitoring uses RCON, which Minecraft listens for on all interfaces. Adit sets a random 32 character password, but never forward the RCON port (25575 and up) on your router.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Screenshots

![Your servers, with status and quick start](images/home.png)

![A server's Overview with live stats, console and addresses](images/overview.png)

![Creating a server from a preset](images/new-server.png)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Download

Download the latest `adit-vX.Y.Z-windows-x64-setup.exe` from the [releases page](https://github.com/Paryx-games/adit/releases/latest). A portable `adit-vX.Y.Z-windows-x64.exe` is published too. Adit checks for new versions itself and installs them after verifying the published checksum.

### System Requirements

- Windows 10 or 11, x64
- The WebView2 Runtime for the portable build (Windows 11 includes it; the installer handles it)
- Enough free memory for the servers you run

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Security Notice

Every release lists SHA256 checksums, carries a GitHub build provenance attestation and links a VirusTotal scan. Antivirus detections are signals to investigate, not proof that a file is safe or malicious, so review the vendor, detection name and linked report for each release.

<details>
  <summary>Verify a release download</summary>

Compare the file's SHA256 hash with its entry in `SHA256SUMS.txt`:

```powershell
Get-FileHash -Algorithm SHA256 .\adit-vX.Y.Z-windows-x64-setup.exe
```

Verify the GitHub build provenance with the [GitHub CLI](https://cli.github.com/):

```powershell
gh attestation verify .\adit-vX.Y.Z-windows-x64-setup.exe --repo Paryx-games/adit
```

A matching hash confirms the file matches the published checksum; the attestation verifies its build provenance. Neither check by itself proves that software is harmless.

</details>

Report suspicious behaviour or security concerns through [SECURITY.md](SECURITY.md).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Usage

1. **Create or import** - Open **New server** to create one from a preset, or **Import existing** (also the upload button on Your servers) to bring in a folder. Adit copies it, so the original stays as it is.
2. **Start and watch** - Use **Start** on Home or the Overview tab. The console, players and performance update live.
3. **Add content** - In **Mods**, **Plugins** or **Content**, browse Modrinth or CurseForge, or add files and folders you already have.
4. **Protect it** - Turn on crash recovery, schedules and scheduled backups in the server's **Options**.
5. **Let friends join** - Open the server's **Public access** tab. A short setup guide picks port forwarding or playit.gg for you, and "Skip to settings" goes straight to the options.
6. **Settings** - Pages for themes, default memory, Java runtimes, the background service, log limits and updates.

| Tab | What it does |
| ----- | -------------- |
| Home | All servers with status, totals, quick start and stop |
| New | Create from presets or a modpack, import an existing folder or run your own script |
| Overview | Live players, TPS, memory, CPU, console, chart, addresses, backups |
| Console | Full log, filtering, command history, Tab completion |
| Players | Online players, whitelist, operators and bans |
| Mods, Plugins or Content | Plugins, mods and datapacks |
| Worlds | Create, switch, duplicate, reset and delete worlds |
| Files | Browse, edit, add, rename and delete files |
| Backups | Manual and scheduled zip backups and restore |
| Options | Memory, Java, JVM flags, crash recovery, schedules, `server.properties`, syncing, version changes |
| Public access | Per server: a setup guide, then port forwarding, playit.gg, your own domain and an advanced Cloudflare Tunnel guide |
| Settings | Themes, defaults, Java runtimes, background service, logs, updates |

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Public access

Each server has a **Public access** tab that helps friends outside your home network join it. It opens as a step-by-step guide (choose how, set it up, optionally add a domain, share the address), and **Skip to settings** shows every option at once. Pick the way that suits you:

- **Port forwarding (easiest).** Free, fast and nothing extra to run. Adit can open the port with UPnP, check the connection and test it from the internet, and the page walks through forwarding it by hand when UPnP is off.
- **playit.gg (if you cannot port forward).** A free tunnel for carrier-grade NAT, shared networks or routers you cannot open. Adit downloads the official agent, verifies it against the checksum GitHub publishes, links your playit account through a browser approval, starts it and creates the tunnel for you.
- **Cloudflare Tunnel (advanced).** Every player must run `cloudflared` on their own PC, which is rarely worth it, so it is tucked away as an advanced guide on the page.

### Your own domain

Players can type a name you own, such as `mc.example.com`, with no port. Add an SRV record at your DNS provider that points at your tunnel (or your own address):

| Field | Value |
| ------- | ------- |
| Type | `SRV` |
| Name | `_minecraft._tcp.mc` |
| Priority | `0` |
| Weight | `5` |
| Port | the tunnel port, for example `12345` |
| Target | the tunnel host, for example `your-playit-host.playit.gg` |

Adit fills in the exact values for your domain and can check the record on request. Tunnel addresses can change. When Adit runs the playit agent and notices that the address moved, it shows a notice and a dot on **Public access** so you know to update the SRV record, then lets you confirm once you have.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## How it works

### Interface and service

Adit is two parts in one executable. The **service** (`adit.exe --service`) runs your servers, schedules, backups and updates with no window. The **interface** shows and controls the service over a local connection, and starts it if it is not running.

- Closing the window can leave the service running. Choose what happens in Settings under Background service.
- The service runs as your user, with no administrator rights and no Windows service to install. It listens only on `127.0.0.1` and every call needs a random token stored in `service.json` in the data folder.
- Windows ends the server processes with the service if it is killed. With "Start servers again if Adit stopped unexpectedly" on, servers that were running start again the next time the service runs. A hard power loss can still cost the last few minutes of world data.

### Crash recovery and schedules

Crash recovery (off by default) restarts a server that stops without being asked to, with a delay, a limit within a time window (default 3 in 10 minutes), optional backoff and an option for clean exits. Schedules run daily, on chosen days or every so often, and times use this computer's time zone. A slot that passes while the service is not running is skipped, not run late.

### Logs and data

Adit rotates its own copy of each console log (default 10 MB, 5 files) and prunes each server's `logs` folder past a size cap (default 200 MB). Everything lives in `%APPDATA%\Adit` (development builds use `%APPDATA%\dev.adit.panel`); set `ADIT_DATA_DIR` to use another folder.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Things to know

- **TPS needs Minecraft 1.20.3 or newer, or Paper or Purpur.** Where it can never be read, the readings are greyed out and say why on hover.
- **CurseForge needs your own API key** from [console.curseforge.com](https://console.curseforge.com/), pasted into Settings. It is stored in plain text in `panel.json` and sent only to CurseForge.
- **Imported servers are copies.** The original is never changed unless you sync, which only adds or replaces newer files and never deletes.
- **playit keeps its key on disk.** The agent key is stored in plain text in the `playit` folder of the data folder, not in `panel.json`. Unlink the account in Public access to forget it.
- **Some checks contact other services** and Adit asks first: the internet test sends your address and port to `api.mcsrvstat.us`, and the SRV check sends your domain to Cloudflare's public DNS.
- **Accessibility** was reviewed by reading and automated checks (`node scripts/contrast.cjs`), not with a screen reader on every page. Please report anything that gets in the way.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Support the Project

If Adit saves you time or you enjoy using it, you can support its development on Ko-fi. Donations are completely optional, but greatly appreciated.

<a href="https://ko-fi.com/paryx">
  <img src="https://jmcrafter26.github.io/badges/donate/kofi-plural-alt/compact.png" alt="Support me on Ko-fi" height="44">
</a>

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Contributing

Contributions are what make the open source community such an amazing place to learn, inspire, and create. Any contributions you make are **greatly appreciated**.

If you have a suggestion that would make this better, please fork the repo and create a pull request. You can also simply open an issue with the tag "enhancement". Read the [contributing guide](CONTRIBUTING.md) first, and follow the [code of conduct](CODE_OF_CONDUCT.md).

1. Fork the Project
2. Create your Feature Branch (`git checkout -b dev/short-feature-name`)
3. Commit your Changes (`git commit -m 'feat: add some amazing feature'`)
4. Push to the Branch (`git push origin dev/short-feature-name`)
5. Open a Pull Request

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Reporting Issues & Requesting Features

- **Bug report** - [Open a bug report](https://github.com/Paryx-games/adit/issues/new?template=bug_report.yml). Include your Adit version, Windows build and repro steps.
- **Feature request** - [Open a feature request](https://github.com/Paryx-games/adit/issues/new?template=feature_request.yml). Explain the use case, not just the feature.
- **Security vulnerability** - Do not open a public issue. Follow the private disclosure process in [SECURITY.md](SECURITY.md).
- **Existing issues** - Check the [open issues](https://github.com/Paryx-games/adit/issues) first in case it is already tracked.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Building From Source

### Prerequisites

- [Rust](https://rustup.rs) (the pinned toolchain in `rust-toolchain.toml` is used automatically)
- The Tauri CLI: `cargo install tauri-cli --version "^2"`
- [Node.js](https://nodejs.org) for the script checks (the interface itself has no build step)

### Build

```powershell
git clone https://github.com/Paryx-games/adit.git
cd adit/src-tauri
cargo tauri dev     # development
cargo tauri build   # release exe and installer
```

The release build writes `target/release/adit.exe` and an installer in `target/release/bundle/nsis/`.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Development Commands

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
node scripts/contrast.cjs
node --test .github/scripts/*.test.cjs
```

The interface is plain ES modules in `src/`. Check syntax with `node --check` on each file in `src/js`. See [CONTRIBUTING.md](CONTRIBUTING.md) for the layout, the hooks in `.githooks/` and the full list of CI checks, and [CHANGELOG.md](CHANGELOG.md) for what changed in each version.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## License

Adit is [MIT](LICENSE). The software icons in [`src/vendor/modrinth`](src/vendor/modrinth) come from
[Modrinth](https://github.com/modrinth/code) and are [GPL-3.0](src/vendor/modrinth/LICENSE). Other third-party
files, such as fonts, Lucide icons and the Monaco editor, keep their own licenses.

<p align="right">(<a href="#readme-top">back to top</a>)</p>
