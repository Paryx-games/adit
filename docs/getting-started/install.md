---
description: Get Adit and check that the download is genuine.
---

# Download and install

Download `adit-vX.Y.Z-windows-x64-setup.exe` from the [releases page](https://github.com/Paryx-games/adit/releases/latest) and run it. A portable `adit-vX.Y.Z-windows-x64.exe` is published too.

## What you need

* Windows 10 or 11, x64
* The WebView2 Runtime for the portable build. Windows 11 includes it, and the installer handles it.
* Enough free memory for the servers you run

You do not need to install Java. Adit finds the one you have, or downloads a Temurin runtime when none fits.

## Check the download (optional)

Every release lists SHA256 checksums, carries a GitHub build provenance attestation and links a VirusTotal scan.

Compare the file's hash with its entry in `SHA256SUMS.txt`:

```powershell
Get-FileHash -Algorithm SHA256 .\adit-vX.Y.Z-windows-x64-setup.exe
```

Verify the build provenance with the [GitHub CLI](https://cli.github.com/):

```powershell
gh attestation verify .\adit-vX.Y.Z-windows-x64-setup.exe --repo Paryx-games/adit
```

A matching hash shows the file is the published one. Neither check proves that software is harmless.
