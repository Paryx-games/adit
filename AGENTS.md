# Agent instructions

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
