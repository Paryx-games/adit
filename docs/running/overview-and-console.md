---
description: Watch a server and send it commands.
---

# Overview and console

![A server's Overview with live stats, console and addresses](../.gitbook/assets/overview.png)

## Overview

The Overview shows players, TPS, memory, CPU, a performance chart, the console, the addresses to share and your latest backups.

TPS needs Minecraft 1.20.3 or newer, or Paper or Purpur. Where it cannot be read, it is greyed out and says why when you point at it.

## Console

![The Console, searching for "level"](../.gitbook/assets/console.png)

The **Console** page has the full log, filling the window. The bar above it picks the log, shows everything, warnings or errors, and searches the lines. The buttons at its end copy the lines shown, clear the console and open the logs folder. Type commands at the bottom, with command history and Tab completion. When you scroll up, the arrow button in the corner takes you back to the newest line.

**New in v0.5.0.** What you search for is highlighted. Beside the search box, Adit counts the warnings and errors shown and the arrow buttons jump to the previous or next one. **F8** and **Shift+F8** do the same, and **Ctrl F** goes to the search box.

**New in v0.5.0.** To read an earlier log, pick it from the list at the start of the bar. It holds the server's own log files, including the packed `.log.gz` ones, and Adit's own copy of the console. Search, filters and jumping work on it too. Press **Back to live** to return to the running console.

## Search and actions

**New in v0.5.0.** Press **Ctrl K**, or click the search box at the top, to find a server or do something without clicking through pages. Type part of a server's name to open it, or what you want to do, such as `start survival`, `back up` or `console`. Use the arrow keys and **Enter**, or click a result.

![Ctrl K with "back" typed](../.gitbook/assets/search.png)

With nothing typed, it lists your servers and the actions for the server you are on.

## What a server's status means

The status beside a server's name, on the Home page and at the top of its pages. Point at **Paused** or **Sleeping** to see what it means:

| Status | Meaning |
| --- | --- |
| Online | Running, and players can join |
| Starting | The server is loading |
| Stopping | Saving the world and shutting down |
| Offline | Not running |
| **Paused** (**New in v0.5.0**) | Minecraft has paused an empty server on its own. It still holds its memory and players can join at once. |
| **Sleeping** (**New in v0.5.0**) | Adit stopped an empty server to free its memory. It wakes when someone joins. See [Sleep when empty](schedules-and-recovery.md#sleep-when-empty). |

## Stopping

Adit asks before stopping or restarting while players are online. To be asked every time, turn on **Always confirm stop and restart** in Settings. **Force kill**, in Options, ends a frozen server without saving.
