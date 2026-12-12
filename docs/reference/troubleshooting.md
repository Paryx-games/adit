---
description: What common failures mean and how to fix them.
---

# Troubleshooting

When Adit recognises why a server failed, a banner says so and often offers a button that fixes it.

| Banner | What to do |
| --- | --- |
| The Minecraft EULA is not accepted | **Accept the EULA and start** |
| Wrong Java version | **Use Java** with the version it names, which Adit downloads |
| Too much memory asked for | Give the server less memory |
| It ran out of memory | Give it more memory, or remove mods and lower the view distance |
| Its port is taken | Use the free port it offers, or close the other program |
| The world is already open | Close the other copy of the server, then start again |
| Something it needs is missing | **Install and start** |
| A mod stopped the server | Turn the mod off and start |
| The world could not be loaded | Restore a backup |
| An earlier restore did not finish | Move back what you need from the `.adit-old` folder in the server folder, delete that folder, then restore again |
| The disk is full (**New in v0.5.0**) | Free some space, or move the server to another drive |
| The server file is missing or damaged (**New in v0.5.0**) | Reinstall the server software in **Options**, or check **Files** |
| Windows would not let it use a file (**New in v0.5.0**) | Close the program holding the file, often antivirus or a backup tool, or exclude the server folder from it |
| A plugin could not be loaded (**New in v0.5.0**) | Remove the plugin it names on the **Plugins** page |
| A plugin is too new for this server (**New in v0.5.0**) | Update the server, or use an older release of the plugin |
| server.properties is not valid (**New in v0.5.0**) | Fix the setting in **Options**, or delete the file to go back to the defaults |
| timeout does not work in this script | Replace `timeout` with `ping -n 6 127.0.0.1 >nul` |

## Notices that are not failures

* **Sleeping**: Adit stopped an empty server on purpose. Press **Wake now**, or join, to start it. See [Sleep when empty](../running/schedules-and-recovery.md#sleep-when-empty).
* **Paused**: Minecraft paused an empty server on its own. Joining wakes it at once.
* **An older Adit is still running your servers**: see [Updates](../running/updates.md).
* **Stop the server to restore files**: stop the server, then restore from a backup.

## Messages from Adit itself

* **Something went wrong: ...** (**New in v0.5.0**): Adit hit a problem it did not expect. The message is shown once and can be copied by clicking it, which helps when reporting it.
* **No internet connection** (**New in v0.5.0**): downloads, updates, Discord and tunnels wait until the connection returns, and **Back online** appears when it does.
* **Backups could not be read** (**New in v0.5.0**): shown on the Overview when the backups folder cannot be opened. Open **Backups** to see why.
* A failed playit start, the list of earlier logs, or the check of which add-ons support a new version now say so instead of failing quietly.

## Friends cannot join

Use **Check connection** and **Test from the internet** on the **Public access** page. If port forwarding will not work, try [playit.gg](../joining/playit.md).

## Still stuck

[Open a bug report](https://github.com/Paryx-games/adit/issues/new?template=bug_report.yml) with your Adit version, Windows build and the steps to repeat it.
