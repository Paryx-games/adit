---
description: Restart on a timetable, after a crash, and sleep when nobody is on.
---

# Schedules and crash recovery

All three are in the server's **Options**, under **Automation** (**New in v0.4.0**).

## Schedules

Press **Add** to restart, start, stop, back up or run a console command every day, on certain days or every so often. Before a restart or stop, players can be warned in chat.

Times use your PC's time zone. A time that passes while the service is not running is skipped, not run late.

## Crash recovery

Off by default. Turn on **Restart after a crash** to start the server again when it stops without being asked to. Stopping it yourself never restarts it.

You can set the wait, the limit (3 restarts in 10 minutes by default), a longer wait after each crash and whether a clean exit counts too.

## Sleep when empty

![Sleep when empty, in Options under Automation](../.gitbook/assets/sleep.png)

**New in v0.5.0.** Turn on **Sleep when nobody is online** to stop the server after a set number of minutes with nobody on, 15 by default. This frees its memory and CPU for the rest of your PC.

While it sleeps, the server shows as **Sleeping**, with a notice at the top of each of its pages:

![The notice shown while a server sleeps](../.gitbook/assets/sleeping.png)

Adit keeps listening on its port, so it still appears in the Minecraft server list with "Sleeping, join to wake it". When someone joins, they are told to join again in a minute, and Adit starts the server. Press **Wake now** to start it yourself, or **Stay stopped** to stop listening and leave it off.

The background service has to be running for a server to wake, so leave it running when you close the window (Settings). A server that is asleep when the service stops stays stopped.

Sleep is available for servers Adit manages, not Script or Custom ones.

### Sleeping and Minecraft's own pause

Minecraft 1.21.2 and later pause a server on their own a minute after everyone leaves, unless its `pause-when-empty-seconds` property says otherwise. The **Sleep when empty** card tells you when the server does this. A paused server shows as **Paused**. It stops ticking, but keeps its memory, and people can join at once. Sleeping goes further and gives the memory back, at the cost of the wait while it starts. You can use both.
