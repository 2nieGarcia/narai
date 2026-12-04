# Contributing to Narai

Thanks for helping. Narai keeps people's habits, tasks and focus time as plain Markdown files in
a folder they own, so the main job of every change is not to damage those files.

## Prerequisites

- Rust (stable). On Windows use the MSVC toolchain with the Visual Studio C++ Build Tools.
- Node.js.
- Windows: WebView2 (already present on Windows 11).
- Linux: webkit2gtk and friends, for example on Debian/Ubuntu
  `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev
  build-essential`.

## Build and run

```bash
cd apps/desktop
npm install
npm run tauri dev
```

## Tests

Run all of these before opening a PR. CI runs the same checks on Ubuntu and Windows.

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cd apps/desktop && npm run build
```

## Rules that keep users' files safe

- Every write is a one-line splice. An edit changes the line it targets and nothing else. The
  property tests guard this; keep them passing.
- `crates/keel-core` stays pure: no disk, network or clock. `crates/keel-core/tests/purity.rs`
  enforces it. Disk code lives in `crates/keel-fs`.
- Spec first. [spec/FORMAT.md](spec/FORMAT.md) is normative. If you change the file format,
  change the spec in the same PR and explain why. If the spec and the code disagree, the code is
  the bug.
- Write a failing test first, then the code that makes it pass. Bug fixes need a test that
  fails without the fix.
- Design decisions are recorded in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). Read it before
  proposing something that reverses one.

## Dependencies

Pin exact versions, and only use versions that were released at least two weeks ago. Do not add
a dependency for something a few lines can do.

## Pull requests

- Open an issue first for anything bigger than a small fix, so we agree on the direction before
  you spend time on it.
- Keep a PR to one change. Fill in the template and link the issue with `Closes #N`.
- CI must be green. The maintainer reviews every PR; expect questions about how a change
  affects users' files. Small, focused PRs get reviewed fastest.
- Update the README, CHANGELOG or spec when behavior or format changes.

## Voting and the roadmap

Issues are the roadmap. React with 👍 on the issues you want. Open issues sorted by votes:

`is:issue is:open sort:reactions-+1-desc`

Votes inform priority; they do not guarantee anything. Rough ideas that are not ready to be an
issue go to Discussions, in the Ideas category.

## Conduct

By taking part you agree to the [Code of Conduct](CODE_OF_CONDUCT.md).
