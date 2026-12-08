---
description: Bring a server folder you already have into Adit.
---

# Import an existing server

Adit copies the folder and runs the copy, so your original stays as it is. Stop the server first if something else is running it, so the copy is complete.

{% stepper %}
{% step %}
### Choose the folder

Open **New server**, choose **Import existing**, then **Browse** to the folder that holds the server jar.
{% endstep %}

{% step %}
### Check what was found

Adit picks the server jar and software, and works out the Minecraft version where it can. Correct anything that is wrong.
{% endstep %}

{% step %}
### Add it

Press **Copy and add server**.
{% endstep %}
{% endstepper %}

## Keeping the original in step

Syncing is off unless you turn it on, when importing or later in **Options**:

* **Copy changes back after the server stops**, only after a clean stop
* **Pick up changes before the server starts**

You can also sync by hand. A sync only adds or replaces newer files and never deletes anything.

## Custom software

If you import a folder as **Custom**, Adit only runs it. See [what Adit does for scripts and custom servers](own-script.md#what-you-get).
