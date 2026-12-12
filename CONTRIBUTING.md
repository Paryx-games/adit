# Contributing

Thanks for helping. Adit is a Windows desktop app: a Rust core (`adit_core`), a thin Tauri shell
(`src-tauri`) and a plain JavaScript interface with no build step (`src`).

## Setup

- [Rust](https://rustup.rs). `rust-toolchain.toml` pins the exact version and rustup installs it.
- The Tauri CLI for running and packaging: `cargo install tauri-cli --version "^2" --locked`
- [Node.js](https://nodejs.org) 22 or newer, only for the CI scripts and the contrast check

```sh
cd src-tauri
cargo tauri dev
```

Set `ADIT_DATA_DIR` to a scratch folder so development never touches your real servers.

## Layout

| Path | What lives there |
|------|------------------|
| `adit_core/` | Everything that is not a window: servers, backups, schedules, recovery, the service and its protocol |
| `src-tauri/` | The window, the connection to the service and the few commands that need a desktop |
| `src/` | The interface: `js/` modules, `styles.css`, `app.css`, `motion.css` |
| `scripts/` | Release packaging, version and contrast checks |
| `.github/` | Workflows and their tests |

The same executable is both halves. `adit.exe --service` runs the service with no window; without the
flag it is the interface, which starts the service if one is not already running. Anything the interface
asks for goes through `adit_core::api::call`, so a new feature is a function there, not a Tauri command.

## Git hooks

Enable the commit message check (conventional commits) and the pre-push sanity checks once per clone:

```sh
git config core.hooksPath .githooks
```

## Before opening a pull request

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
node --test .github/scripts/*.test.cjs
node scripts/contrast.cjs
```

CI runs only the checks that your changed files need, and a final job fails if anything it selected did
not pass. Add a line to `## Unreleased` in `CHANGELOG.md` for anything a user would notice, under
`### Added`, `### Changed`, `### Fixed` or `### Security`. Keep the headings in that order and leave out
empty ones.

## Documentation

`docs/` is the GitBook site for people who use Adit, and a change is not finished until it is up to date.
A pull request that changes what a person sees or does must update it in the same commit as the code:

- Edit the page that covers the subject, and read the other pages that mention it so none describes the old
  behaviour. Add a page only for a new subject, and list it in `docs/SUMMARY.md`.
- Mark what is not yet released with **New in vX.Y.Z**.
- Add a screenshot for a new screen or feature, and retake any that your change made out of date. Pictures
  go in `docs/.gitbook/assets/`. Use made-up data in a throwaway data folder (`ADIT_DATA_DIR`), the Dark
  theme, a PNG about 1560 pixels wide, cropped to what the text describes.
- Say what the person sees and does, using the names on screen. No code or internals.

## Interface guidelines

- Every control needs an accessible name, and a state that is only shown by colour needs text as well.
- Move focus and announce a change when something replaces the page or opens a dialog.
- Keep text at 4.5:1 contrast in every theme; `node scripts/contrast.cjs` checks the palettes.
- Build markup with the escaping `html` tag in `src/js/core.js`, never string concatenation.

## Releases

One version number lives in `[workspace.package]` in `Cargo.toml`. To change it, run this from the
repository root and answer the two questions:

```powershell
.\bump-version.bat
```

It needs Node.js and Cargo, and updates `Cargo.toml` and `Cargo.lock` together; if anything fails, both are
put back. It does not commit, tag or push. To skip the questions, use `node scripts/version.cjs set X.Y.Z`,
and use `node scripts/version.cjs check` to confirm that everything agrees. Add `--pause` to the batch file
to keep its window open when you start it by double clicking.

Versions are `MAJOR.MINOR.PATCH`, optionally followed by `-alpha.N`, `-beta.N` or `-rc.N`, with no `v`.

Then add a `## vX.Y.Z` section to the changelog, merge to `main`, wait for CI to
pass, and push the tag `vX.Y.Z`. The release workflow checks all of this, builds on the validated commit,
signs the build provenance, scans with VirusTotal and publishes a draft only once everything has passed.
Tags with `-alpha.N`, `-beta.N` or `-rc.N` are published as prereleases.
