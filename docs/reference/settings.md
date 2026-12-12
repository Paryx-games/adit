---
description: App settings, and how servers keep running with the window closed.
---

# Settings and background service

## Settings

* **Appearance** - the theme: sync with Windows, Light, Dark, OLED (true black for OLED screens) or Retro. The palette button at the top changes it too.
* **Servers** - default memory, where new servers go, which page servers open on, stop confirmation, backup copies and Java runtimes
* **Background service** - what happens when the window closes, and log limits
* **Updates and about** - version, update checks and the data folder
* **Integrations** - Discord notifications and your CurseForge key

## Discord notifications

![Discord notifications in Settings, under Integrations](../.gitbook/assets/discord.png)

**New in v0.5.0.** Adit can post what happens to your servers in a Discord channel.

1. In Discord, open the channel's settings, then **Integrations**, **Webhooks** and **New Webhook**, and press **Copy Webhook URL**.
2. In Adit, open **Settings**, then **Integrations**, and press **Add webhook**. Give it a name, paste the link and press **Send test** to check it, then **Save webhook**.

Under **What to send**, turn each event on or off:

* **Server online** and **Server stopped**
* **Crashed or did not start**, with what Adit recognised and whether it is restarting the server
* **Player joined** and **Player left**, with how many are online
* **Backup failed**

Online, crashes and failed backups are on to begin with. The button beside each event chooses which webhooks receive it, so you can, for example, send crashes to an admins channel and joins to everyone. A webhook's switch pauses it, and its menu renames it, replaces its link or removes it. If Discord stops accepting a webhook, for example because it was deleted, the reason shows under its name.

Messages are sent while the background service is running, one at a time.

## Background service

A service in the background runs your servers, schedules and backups. The window only shows and controls it.

* **Keep servers running when the window closes**
* **Start Adit in the tray when I sign in to Windows**
* **Start servers again if Adit stopped unexpectedly**

It runs as your Windows user, with no administrator rights. A sudden power loss can still cost the last few minutes of world data.
