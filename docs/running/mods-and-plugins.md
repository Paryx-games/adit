---
description: Install and update content from Modrinth and CurseForge.
---

# Mods and plugins

The page is called **Mods** or **Plugins**, after what your server takes. Vanilla servers take datapacks.

## Install

Choose **Browse**, pick Modrinth or CurseForge and press **Install**. Adit shows what else comes with it, and warns you if it clashes with something installed.

To add files you already have, use **Add file** or **Upload folder**.

## Update, turn off and remove

* **Check for updates**, then update one or all
* Switch a file off to keep it without loading it
* Deleted files go to the Recycle Bin

Stop the server before removing, disabling or updating mods and plugins. New files load on the next start.

## CurseForge key

CurseForge needs your own API key from the [CurseForge console](https://console.curseforge.com/). Paste it in **Settings** under **Integrations**.

## Send mods to your friends

**New in v0.3.0.** On a modded server, press **Export client mods**. Adit lists what players need, with dependencies, and saves a `.mrpack` or `.zip` to send them.

## Bedrock players

Paper, Purpur, Fabric and NeoForge servers can accept Bedrock players. Stop the server, open **Public access** and turn on **Let Bedrock players join**. This adds Geyser and Floodgate.

From the internet, the Bedrock port has to be forwarded for both TCP and UDP. A playit tunnel only carries Java players.
