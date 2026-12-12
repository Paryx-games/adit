# Agent instructions

Adit is a Windows 10/11 panel for running Minecraft servers: a Rust core (`adit_core`), a Tauri shell
(`src-tauri`) and a plain JavaScript interface (`src`). See `CONTRIBUTING.md` for the layout and checks.
Do not add code paths for other platforms unless asked.

## Releases

**Do not release until I say so.** No version bump, tag, release workflow run or published release, even
when the changelog and checks are ready. Being asked to commit or push is not being asked to release.

Change the version only with `bump-version.bat`, or `node scripts/version.cjs set X.Y.Z`, never by hand.

## Custom servers

A custom server, either added with "Run a server" or imported as "Custom", is not managed by Adit. It is
run, with its console, files, scripts and backups, plus public access, playit and the player list read
from the console. No RCON, so no TPS or tick time, and no add-on, world or game settings pages. Use
`Server::unmanaged` (`unmanaged` in the interface) to tell them apart. Removing one never deletes files.

On screen, a server added with "Run a server" is **Script** and an imported unmanaged one is **Custom**.
Each explains itself on hover without mentioning the other. Say that removing one keeps its files; do not
call it a danger zone.

## Scripts and running programs

- Programs Adit starts run hidden and are listed under Running programs. A terminal window is a choice per
  program, off by default.
- A hidden program has piped input, so commands that need a keyboard, such as `timeout`, fail.
- An idle older background service is replaced without asking. While it is running servers, ask first.

## Notices

- A server's banners come from `banners()` in `src/js/core.js`. The shell pins them to the top of all of
  that server's pages, so pages do not draw their own.
- App-wide strips, such as a lost service, stay above everything, dialogs included.
- Banners and strips float over the page and never push or shrink it. One that can outlast the moment needs
  a way to dismiss it.
- The startup screen shows nothing around it but the window buttons.
- Buttons match their notice: red in errors, orange in warnings, green only for success and progress.
- Anything to type or run goes in backticks and is drawn with `coded()`, so a click copies it.
- A failure Adit can recognise gets its own problem in `diagnose.rs`: a plain title, what to do, a fix
  button where there is one, and a matching fault in `faults.rs`.

## Where code goes

- `adit_core`: everything that is not a window. A new feature is a function reached through
  `adit_core::api::call`.
- `src-tauri`: the window, the tray and the few things that need a desktop. No business logic.
- `src`: presentation only. Surface errors where the person can see them, never only in the console.
- Never block async work on disk, process or Win32 calls, and never hold a lock across an `.await`.
- After an `.await`, assume state changed: check the server still exists and is still in the same state.
- Every background task needs an owner and a way to stop.

## Files, secrets and outside services

- Write Adit's own state with `util::write_atomic`. New settings need a serde default so older files load.
- Do not change on-disk formats or paths without a migration.
- Never log or return keys, tokens or passwords. Add new secret names to the redaction in `devlog.rs`.
- Treat downloads, API replies, imported folders and anything the interface sends as untrusted.
- APIs change: check the status before parsing, tolerate missing fields and unknown values, and verify a
  response shape against the real service or its documentation, not memory.
- Prefer existing dependencies. A new one needs a concrete reason.

## Working on a change

- Small, targeted changes. No drive-by refactors.
- New behaviour gets a test with made-up data.
- Any new button, banner, dialog, notification or other component goes on the developer page
  (`src/js/pages/developer.js`) in the same commit, with made-up data. Build it in one place that both the
  real screen and the developer page call, so the preview cannot drift.
- Anything a person would notice goes in `CHANGELOG.md` in the same commit, under the pending
  `## vX.Y.Z` section, or `## Unreleased` once that version is published. It goes in `docs/` too, with a
  screenshot where one helps: see Documentation site.
- Within a changelog section, group entries under `### Added`, `### Changed`, `### Fixed` and
  `### Security`, always in that order. Leave out a heading with nothing under it.
- Check the diff, not just that the build passes.
- Try changes in the app with `ADIT_DATA_DIR` set to a throwaway folder, never against real servers, and
  never stop a background service you did not start.
- Before calling it done, trace the failure paths: double clicks, closing the window mid-task, partial
  success, a failed save, timeouts and broken replies.
- Say what was verified, what was not, and what you noticed but left alone.

## Documentation site

`docs/` is the source of the GitBook documentation site, written for the people who use Adit.

- Every new feature, fix or other change in behaviour goes into `docs/` in the same commit as the code, as
  well as `CHANGELOG.md`. Check that no page still describes the old behaviour.
- Edit the page that already covers the subject. Add a page only for a new subject, and list it in
  `docs/SUMMARY.md`.
- Mark something not yet released with **New in vX.Y.Z**.
- Pictures go in `docs/.gitbook/assets/`.
- Say what the person sees and does, using the names on screen. No code or internals.
- A change is not done until the docs are. Before committing, read every page that mentions the screen,
  setting or button you touched, fix whatever is now wrong, and check the links and anchors still resolve.
- Give every new page, screen or feature a screenshot, and retake any screenshot a change makes out of date,
  including the ones of screens whose look changed. The pictures are part of the page, not decoration.
- Take screenshots from a throwaway data folder (`ADIT_DATA_DIR`) with made-up server names, players and
  webhooks, never real ones. Use the Dark theme, about 1560 pixels wide, as PNG, cropped to what the text
  is about, with no dialogs left open by accident. Name the file for the screen (`game-rules.png`).
- Show a state the text describes, such as a ticked box, a search term or a sleeping server.

## Stop and ask first

Before removing a feature, a destructive migration, a large architectural change or weakening any
protection.

## Product principle: keep it simple for the person using it

Adit is meant to be a simple app. The person using it should not have to understand networking, DNS or tunnels to get a server online.

- Handle things automatically by default. Detect, choose and fill in values for the person instead of asking them to type or copy them.
- Anything technical or advanced (a custom address or domain, ports, overrides) belongs behind an explicit setting that is off by default. Where the person does not switch it on, Adit manages the value itself.
- Never show a field on a main screen (for example the Overview) that asks for something Adit can work out.
- When a choice is needed, offer the existing options first (for example tunnels already on the account) and only create something new on request.
- Keep wording short and plain. Raw API errors are for the logs, not for the person.

## Interface philosophy: show it first, then check it

- Do the animation on the client straight away, ask the service to do it, then validate against what the service reports. If it failed or does not match, move the interface back to what it was and say why.
- Use `optimistic()` in `src/js/core.js` for this. Give it `apply`, `request`, `verify` and `undo`, rather than waiting for the service before showing anything.
- Form controls are drawn by Adit, not the browser. Dropdowns, number boxes, time pickers, sliders and check boxes live in `src/js/ui.js` and apply on their own to plain `select`, `input[type=number]` and `input[type=time]`. Add new shared controls there, never a one-off in a page.
- Menus and pickers (dropdowns, time editors, theme and rate menus) stay open after something is applied. Default to not closing them. Close one only when that is clearly more convenient, for example a menu of one-off actions, an Enter or Escape press, or a click outside.

## Stop using

- Purple gradient
- Gradient text
- Glow
- Glossy blob
- Emoji in the nav
- Pill above headline
- Hype words
- Centred everything
- Fake reviews
- Pill corners
- Stat banner
- Tiny ALL CAPS
- Icon boxes
- Bouncing

## Preferences

- Brief, clear wording
- No redundant text
- No Inter
- No Instrument Serif
- Grainy gradients
- Use OKLCH
- Snappy animations

## Icons

A screen should feel full, not like a bare form. Add icons where they help someone find or tell things
apart: section lists, card headings, settings rows, field labels and dropdown options.

- A new screen or component is not done until it has them. Check its neighbours and match.
- Use each symbol once per screen, counting the rail, the server nav, section lists and card headings. Pick
  another one rather than repeat it. Only repeat what has to: breadcrumb arrows, icon-only buttons, file and
  folder types in the file list, and the plus and minus on number boxes.
- No icons in banners, stat tiles or server cards in a list. A text button whose label says it all needs
  none. A list row without a picture of its own shows nothing, not a placeholder.
- Use the symbols in `src/index.html` and the glyphs in `src/js/glyphs.js`. `mark()` in `src/js/settings-ui.js`
  takes either. Do not add names to `glyphs.js` for this: each one is also offered as a server picture.
- Build settings rows with `settingRow`, `switchRow`, `cardHead` and `fieldLabel` from `src/js/settings-ui.js`.
- Icons sit plain beside the text, in muted colour. No emoji and no icon boxes.

## Animations and miscellaneous

- Ease out for entrances
- Dropdowns at 150-250ms
- Stagger list rows by 30ms
- Scale buttons to 0.97 on press
- Stretch moving knobs 12%
- Stagger as details settle
- Arcs for object movement
- Pulse to confirm success
- Ease-in-out for moves
- Start popovers at 0.95
- Enter from the trigger, not from the centre
- Exit out to the trigger, not from the centre
- No bounce on everyday UI
- Don't tween while held
- Make exits 20% shorter than entrances
- Overlap old & new states
- Masks for reveals & colour
- Crossfade icons + blur
- Rubber band past bounds
- Reuse the same layoutId
