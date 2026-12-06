# Agent instructions

## Product principle: keep it simple for the person using it

Adit is meant to be a simple app. The person using it should not have to understand networking, DNS or tunnels to get a server online.

- Handle things automatically by default. Detect, choose and fill in values for the person instead of asking them to type or copy them.
- Anything technical or advanced (a custom address or domain, ports, overrides) belongs behind an explicit setting that is off by default. Where the person does not switch it on, Adit manages the value itself.
- Never show a field on a main screen (for example the Overview) that asks for something Adit can work out.
- When a choice is needed, offer the existing options first (for example tunnels already on the account) and only create something new on request.
- Keep wording short and plain. Raw API errors are for the logs, not for the person.
