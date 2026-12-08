---
description: Let players join by a name you own, with no port.
---

# Your own domain

Players can type something like `mc.example.com`. Add an SRV record where you manage your domain's DNS:

| Field | Value |
| --- | --- |
| Type | `SRV` |
| Name | `_minecraft._tcp.mc` |
| Priority | `0` |
| Weight | `5` |
| Port | your tunnel's port, for example `12345` |
| Target | your tunnel's host, for example `your-playit-host.playit.gg` |

Enter your domain under **Your own domain** on the **Public access** page. Adit shows the exact values to copy, and **Check the record** confirms it works. New records can take a few minutes to appear.

On Cloudflare, keep the proxy off (a grey cloud) on anything the record points to.

If your tunnel address changes, update the record, then press **I updated the record**.

## Cloudflare Tunnel (advanced)

This hides your home address, but every player has to run `cloudflared` on their own PC, so it is rarely worth it. The steps are on the **Public access** page under **Advanced: Cloudflare Tunnel**.
