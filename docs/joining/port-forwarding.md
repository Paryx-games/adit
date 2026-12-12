---
description: The free and fast way to let friends join.
---

# Port forwarding

Open the server's **Public access** page. A short guide asks how friends should join, and **Skip to settings** shows every option. If you are not sure, press **Check my connection**.

![The Public access guide](../.gitbook/assets/access.png)

Port forwarding is the easiest way if you can sign in to your router.

{% stepper %}
{% step %}
### Try it automatically

Turn on **Open the port automatically**. This uses UPnP while the server runs. Many routers keep UPnP off.
{% endstep %}

{% step %}
### Or forward it by hand

In your router, add a TCP rule for your server's port to your PC. The app's guide shows the port and your PC's address. If Windows asks, allow Java through the firewall.
{% endstep %}

{% step %}
### Test it

Start the server and use **Test from the internet**. Friends join with your public address and the port.
{% endstep %}
{% endstepper %}

{% hint style="danger" %}
Never forward the RCON port (25575 and up).
{% endhint %}

If you cannot port forward, use [playit.gg](playit.md).
