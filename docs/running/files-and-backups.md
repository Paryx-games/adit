---
description: Edit server files and keep copies of them.
---

# Files and backups

## Files

Browse, edit, add, rename and delete files on the **Files** page. The editor colours the formats Minecraft uses. Deleted files go to the Recycle Bin. Names Windows keeps for devices, such as `NUL` or `COM1`, cannot be used.

## Make and restore a backup

Press **Create backup** and choose the whole server or only its worlds.

To restore, stop the server and press **Restore**. Adit makes a safety copy of the current files first.

**New in v0.4.1.** If a restore cannot finish, for example because another program has a file open, Adit puts the server's files back as they were. Anything it cannot put back stays in the `.adit-old` folder inside the server folder, and Adit will not restore again until you have moved back what you need and deleted that folder.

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
