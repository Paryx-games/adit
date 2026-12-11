---
description: Let Adit start, stop and watch a server it does not manage.
---

# Run your own script

If you already start your server with a script or command, Adit can run it for you.

{% stepper %}
{% step %}
### Choose Run a server

Open **New server** and choose **Run a server**.
{% endstep %}

{% step %}
### Point at your script

Give it a name, a script (`.bat`, `.cmd`, `.ps1`, `.sh`, `.exe`) or command, and the folder to run it in.
{% endstep %}

{% step %}
### Set the stop command

This is typed into the server's console, `stop` by default. Leave it empty to end the process instead.
{% endstep %}
{% endstepper %}

In the app, a server added this way is labelled **Script**, and an imported one that Adit does not manage is labelled **Custom**.

## What you get

* Start, stop and restart, the console, files and [backups](../running/files-and-backups.md)
* [Scripts](../running/scripts.md), crash recovery and starting with the service
* The player list and [player history](../running/players-and-worlds.md#player-history), read from the console
* [Public access](../joining/port-forwarding.md), including your own playit program

There are no TPS readings and no mod, plugin, world or game settings pages. Adit changes the files only when you do, in **Files** or by restoring a backup. Removing the server only takes it off the list; its files and backups are kept.

{% hint style="warning" %}
Adit gives a script no keyboard, so commands such as `timeout` fail. To wait 5 seconds, use `ping -n 6 127.0.0.1 >nul`.
{% endhint %}
