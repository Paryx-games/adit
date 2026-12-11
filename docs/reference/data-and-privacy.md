---
description: Where Adit keeps things and what it sends elsewhere.
---

# Data and privacy

## Where things are

Everything is in `%APPDATA%\Adit`, unless you chose another folder for a server or set `ADIT_DATA_DIR`. **Open data folder** in Settings takes you there.

Adit rotates its copy of each console log (10 MB, 5 files by default) and limits each server's `logs` folder (200 MB by default).

## Keys and passwords

* Your CurseForge key is stored in plain text in `panel.json` and sent only to CurseForge.
* Discord webhook links are stored in plain text in `panel.json`, sent only to Discord and never shown again in Adit. Anyone with a link can post in its channel, so replace a link you think has leaked.
* The playit agent key is stored in plain text in the `playit` folder. Unlink the account to forget it.
* Live monitoring uses RCON with a random 32 character password. Minecraft listens for it on all interfaces, so never forward that port.

## What leaves your PC

Adit contacts download and update services to fetch what you ask for, such as server software, Java and mods. Two checks ask first:

* The internet test sends your address and port to `api.mcsrvstat.us`.
* The domain check sends your domain name to Cloudflare's public DNS.

With Discord notifications set up, server names, player names and the reasons for crashes or failed backups are posted to the webhooks you chose.

The background service listens only on `127.0.0.1`, and every call needs a random token.

## Security problems

Please [report them privately](https://github.com/Paryx-games/adit/security/advisories/new), not in a public issue.
