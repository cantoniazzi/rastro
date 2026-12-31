# AGENTS.md

Directives for AI coding agents (and the humans driving them) working on RASTRO. Read this
before making any change. [CONTRIBUTING.md](CONTRIBUTING.md) still applies in full; this file
adds what an agent needs to know on top of it.

## What RASTRO is

A local-first desktop app that imports photos and videos from phones, drives and folders,
catalogs them, finds trips, ranks the best shots and exports edited carousels. It is
macOS-first and built to go cross-platform.

| Layer | Tech | Location |
| --- | --- | --- |
| Desktop UI | Tauri 2, React, TypeScript, Vite | `apps/desktop/` |
| Portable core | Rust: catalog (SQLite), import, discovery, ranking, edit recipes, render, AI providers | `crates/rastro-core/` |
| Dev CLI | Rust | `crates/rastro-cli/` |
| macOS adapter | Rust crate that runs the Swift helper and maps its records to core types | `crates/rastro-macos/` |
| macOS helper | Swift CLI for ImageCaptureCore (iPhone) and ImageIO, emitting JSON lines; built by `rastro-macos`'s `build.rs` | `platform/macos/rastro-mac-helper/` |
| Decisions | Architecture Decision Records | `docs/adr/` |

This is the target layout. Some directories land in upcoming pull requests; check what exists
before assuming.

## Non-negotiable rules

These protect user data. A change that breaks one of them is wrong, however well it works.

1. **Originals are read-only.** Never write, move, rename or delete a source file or anything
   on a source device. Never pass `ICDeleteAfterSuccessfulDownload` or an equivalent. Any
   future write path to a source must be explicit, opt-in, confirmed in the UI and described in
   an ADR.
2. **No personal media in the repository.** Never commit photos, videos, thumbnails, catalogs,
   exports or real metadata dumps, and never force-add files the `.gitignore` blocks. Tests use
   small synthetic fixtures under `tests/fixtures/`.
3. **Nothing leaves the machine without consent.** Network calls with user content happen only
   in features the user turned on, and only after per-request approval. Send downscaled
   derivatives with metadata stripped, never originals, and record each send in the local
   ledger.
4. **Secrets never touch disk in plain text.** API keys live in the OS keychain or the
   environment. They never appear in the catalog, config files, logs, crash reports, fixtures
   or test output.
5. **Logs stay private.** Don't log file names, paths under the user's home, GPS coordinates,
   place names or device identifiers at `info` level or above. Use counts and internal IDs.

## Working with the user's real data

- Don't run commands against a real photo library, a connected phone or `~/Pictures` unless
  the user asked for it in this session.
- Don't read or display the contents of personal media or metadata beyond what the task needs.
- Never upload media, metadata or catalog contents to any external service while developing,
  including pastebins, issue trackers and AI services.

## Workflow

- **Never commit to `main`.** It's protected anyway. Work on a branch named
  `<type>/<scope>-<short-description>`.
- **Run the checks CI runs before pushing** (`.github/workflows/ci.yml`): `shellcheck` on
  scripts, `swift format lint --strict`, `./build.sh` and `tests/run.sh` for the Swift helper,
  `cargo fmt --check`, `clippy -D warnings` and `cargo test` for Rust, and lint, typecheck and
  test for the desktop UI.
- **One deliverable per pull request**, with a Conventional Commits title. PRs are
  squash-merged, so the title becomes the commit on `main`.
- **Agents open pull requests; the maintainer merges them.** Don't merge, approve or close PRs
  yourself.
- When work depends on an unmerged PR, stack the branch on it and set that branch as the PR
  base. Rebase onto `main` once the base is merged.
- Don't force-push a branch someone else may have pulled, and never force-push `main`, unless
  the maintainer asks.
- **No AI attribution.** Don't add `Co-Authored-By` trailers for AI tools, "Generated with ..."
  footers or similar lines to commits or pull requests. The human who submits the change is
  its author and is accountable for it.
- Commit or push only when the user asks you to.

## Engineering conventions

- **English everywhere:** identifiers, comments, docs, commit messages and UI copy. The user
  interface gets translated later through i18n, never by hard-coding another language.
- **Ports and adapters.** The core defines traits (sources, media engine, embedding runtime,
  generative provider, platform services); OS-specific code lives in adapters. No
  `#[cfg(target_os)]` in core business logic.
- **Metadata is parsed once, in the core.** Platform engines decode pixels; they don't decide
  what a date or location means.
- **Synchronous core, async at the edges.** Keep `rastro-core` free of a runtime dependency
  where possible; adapters and the app shell own async I/O.
- **Rust:** `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, typed errors with
  `thiserror` in libraries, `anyhow` only in binaries. No `unwrap()` or `expect()` on data that
  comes from files, devices or the network.
- **SQLite:** bundled via `rusqlite`. Every schema change is a numbered, forward-only migration.
- **Swift helpers stay small and dumb:** they wrap Apple APIs and print JSON lines. Product
  logic belongs in the core.
- **Verify APIs before using them.** Check SDK headers, official docs or the crate source.
  Don't guess function names, options or signatures.
- **Dependencies:** prefer well-maintained crates and packages with permissive licenses (MIT,
  Apache-2.0, BSD). Flag GPL or AGPL code, research-only model licenses or patent-encumbered
  codecs to the user before adding them.

## Definition of done

- It builds, and the relevant tests pass: `cargo test`, the desktop UI tests and the Swift build.
- Formatters and linters are clean.
- New behavior has tests built on synthetic fixtures.
- The PR description explains what changed, why and how to test it, and fills in the
  checklist.
- Docs are updated, and an ADR is added when a decision is expensive to reverse: a new
  dependency, storage format, platform API, model or privacy boundary.

## When to stop and ask

- The change would touch originals, send data off the machine or handle credentials.
- You're about to add a heavy dependency, a native library, an ML model or a paid API.
- The requirement is ambiguous and the options lead to different architectures.
- A test or check fails and the fix isn't clearly within the task's scope.
