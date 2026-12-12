---
description: Memory, Java, game settings and the message of the day.
---

# Server options

Pick a section on the left (**New in v0.4.0**), then press **Save changes** after editing. On a running server, changes apply after a restart.

* **General** - name, icon, starting with the service and your public address
* **Game settings** - the world, players, rules and performance, and **All properties** for the rest of `server.properties`
* **Message of the day** - a formatting toolbar and preview, with optional rotation between messages
* **Java and memory** - how much memory, which Java and extra JVM arguments, including Aikar's flags
* **Automation** - restarting after a crash, sleeping when nobody is online, and schedules
* **Files and version** - the server folder, changing the Minecraft version and duplicating the server. Adit backs up before a version change. Going back to an older version can corrupt a world.
* **Remove** - force kill a frozen server, or remove it

PvP and command blocks are offered only for Minecraft versions before 1.21.9.

Scripts and custom servers have fewer options.

## Game rules

![Game rules in Options](../.gitbook/assets/game-rules.png)

**New in v0.5.0.** Under **Game settings**, the **Game rules** card turns rules such as keep inventory, mob griefing, the day and night cycle, the weather, fall damage, phantoms and raids on or off, and sets how fast crops grow and how many players must sleep to skip the night. Each one says what it does.

Game rules belong to the world, so the server has to be running to show or change them. A change applies at once, without **Save changes** or a restart. Rules your Minecraft version does not have are not shown. Game rules are not available for Script and Custom servers.

## Removing a server

A server Adit created has its files moved to the Recycle Bin. For an imported server, the original folder is never touched. For a script or custom server, no files are deleted.
