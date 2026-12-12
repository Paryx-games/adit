---
description: Run your own programs alongside a server.
---

# Scripts

**New in v0.3.0.** Every server has a **Scripts** page for your own programs.

Press **Add script**, give it a name and a command or file, and choose when it runs:

* When the server starts, is ready for players, stops, crashes or restarts
* After a backup
* When a player joins or leaves
* Only when you run it

Scripts run in the server folder. Ones started with the server or for a player end when the server stops.

## Running programs

Programs Adit starts run hidden. The terminal button at the top, beside the theme button, lists what is running with its latest line. Open one to see its log, stop it or type into it.

![The list of running programs](../.gitbook/assets/programs.png)

To give a program its own terminal window, turn on **Show in a terminal window** for it.

{% hint style="warning" %}
A hidden program has no keyboard, so commands such as `timeout` fail. To wait 5 seconds, use `ping -n 6 127.0.0.1 >nul`.
{% endhint %}
