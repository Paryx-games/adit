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
| timeout does not work in this script | Replace `timeout` with `ping -n 6 127.0.0.1 >nul` |

## Notices that are not failures

* **Sleeping**: Adit stopped an empty server on purpose. Press **Wake now**, or join, to start it. See [Sleep when empty](../running/schedules-and-recovery.md#sleep-when-empty).
* **Paused**: Minecraft paused an empty server on its own. Joining wakes it at once.
* **An older Adit is still running your servers**: see [Updates](../running/updates.md).
* **Stop the server to restore files**: stop the server, then restore from a backup.

## Friends cannot join

Use **Check connection** and **Test from the internet** on the **Public access** page. If port forwarding will not work, try [playit.gg](../joining/playit.md).

## Still stuck

[Open a bug report](https://github.com/Paryx-games/adit/issues/new?template=bug_report.yml) with your Adit version, Windows build and the steps to repeat it.
