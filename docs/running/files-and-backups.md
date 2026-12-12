---
description: Edit server files and keep copies of them.
---

# Files and backups

## Files

Browse, edit, add, rename and delete files on the **Files** page. The editor colours the formats Minecraft uses. Deleted files go to the Recycle Bin. Names Windows keeps for devices, such as `NUL` or `COM1`, cannot be used.

## Make and restore a backup

![The Backups page](../.gitbook/assets/backups.png)

Press **Create backup** and choose the whole server or only its worlds.

To restore, stop the server and press **Restore**. Adit makes a safety copy of the current files first.

**New in v0.5.0.** If a restore cannot finish, for example because another program has a file open, Adit puts the server's files back as they were. Anything it cannot put back stays in the `.adit-old` folder inside the server folder, and Adit will not restore again until you have moved back what you need and deleted that folder.

## Bring back only some files

**New in v0.5.0.** To undo one mistake without rolling back the whole server, press **Pick files** on a backup. Press a folder's arrow to open it, tick the files or folders you want back, and press **Restore**, which says how many you ticked. The server has to be stopped, and the window says so while it is running.

![Picking files from a backup](../.gitbook/assets/pick-files.png)

Adit names the files people usually look for. A player's file in `playerdata` shows whose inventory and position it holds, and a region file in `region` shows which blocks it covers, so you can bring back one player's things or one griefed area.

The ticked files replace the ones in the server. Files that are in the server now but not in the backup are kept. Adit first saves the files it is about to replace as a safety copy called **Before restoring files**, which you can restore to undo it.

## Automatic backups

On the **Backups** page, turn on **Automatic backups** and choose:

* How often, from every 5 minutes
* Which days and hours
* Whether players need to be online or offline
* Whether to skip a backup when nothing has changed
* Whether to back up after a clean stop
* How many to keep, and when to prune old ones

Backups run while the Adit service is running.

## A second copy

In **Settings**, turn on **Copy backups to a second folder**. A folder that syncs online keeps them safe if your PC fails.
