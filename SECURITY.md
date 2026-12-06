# Security Policy

Adit starts and supervises Minecraft server processes, writes into server folders, talks to a local
background service and installs updates for itself. A flaw here can mean running someone else's code on
your PC or exposing a server, so please report accordingly.

## Supported versions

Adit is young and has no long-term release tracks. Fixes are made against the latest release and the
default branch.

## Reporting a vulnerability

**Do not open a public issue for a vulnerability.** Report it privately through
[GitHub Security Advisories](https://github.com/Paryx-games/adit/security/advisories/new).

Say which part is affected (`adit_core` or the Tauri app, and the module if you know it), how to
reproduce it, and what an attacker could do. A credible theoretical issue is worth reporting too. Never
attach a real RCON password, API key or world data; use synthetic ones.

## In scope

- The local service connection: anything that lets another program or user on the PC call the service
  without the token in `service.json`, or reach it from another machine
- The updater: running a file that was not verified against the release checksum, or downloading from
  anywhere but this repository's releases
- Path handling: reading or writing outside a server folder through file, backup, world or content
  features, including zip extraction and drag and drop
- Console and schedule commands reaching somewhere they should not
- Secrets leaking into logs, events or error messages (CurseForge key, RCON password)
- The Tauri boundary: the content security policy, capabilities and the commands the window may call

## Out of scope

- Mods, plugins or server jars that you chose to install doing something harmful
- A Minecraft server forwarded to the internet being attacked (keep it updated and use a whitelist)
- Local access by someone who already controls your Windows account
- Denial of service against your own copy

## Things that work as designed

- The CurseForge key is stored in plain text in `panel.json` and only sent to CurseForge.
- RCON is bound to a random 32 character password. Do not forward its port.
- The optional "test from the internet" check sends your public address and the game port to
  `api.mcsrvstat.us`, and only after you confirm it.

## Response

This is a small project without a security team or a fixed response time. Reports about the service
connection, the updater and path handling come first. Please allow a reasonable time for a fix before
disclosing, and say whether you want to be credited.
