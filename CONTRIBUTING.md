# Contributing to RASTRO

Thanks for taking the time to contribute! This guide covers how we work, so your pull request
can land quickly.

## Ground rules

- **Be kind.** Everyone taking part is expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).
- **Never commit personal media or library data.** That includes photos, videos, catalogs
  (`*.sqlite`, `*.db`), thumbnails, exports and anything copied from a real camera roll. The
  `.gitignore` blocks common media formats; please don't force-add around it. Tests use small
  synthetic fixtures.
- **Originals are sacred.** Any code path that could write to, move or delete a source file must
  be explicit, opt-in and called out in the pull request description.
- **Secrets stay out of the repo.** API keys belong in the OS keychain or your environment,
  never in code, config files, logs or test fixtures.

## Workflow

1. For anything bigger than a small fix, open or find an issue first so we can agree on the
   approach.
2. Branch from `main` using `<type>/<scope>-<short-description>`, for example
   `feat/macos-iphone-import` or `fix/core-exif-timezone`.
3. Keep each pull request to **one deliverable**. Several small PRs beat one large one.
4. Give the pull request a [Conventional Commits](https://www.conventionalcommits.org) title,
   such as `feat(core): add trip discovery`.
5. Pull requests are **squash-merged**. The PR title becomes the commit on `main`, which keeps
   history linear and readable, so make the title count.

`main` is protected. Nobody pushes to it directly, maintainers included. Changes land only
through pull requests whose **CI passed** and **Conventional PR title** checks are green.
CI runs on every pull request: repository hygiene (no media, catalogs or env files), workflow
and shell linting, and the Swift, Rust and frontend checks for whichever of those parts exist.

## Commit messages

We follow [Conventional Commits 1.0](https://www.conventionalcommits.org/en/v1.0.0/):

```text
<type>(<scope>): <summary in the imperative, lower case, no trailing period>

<optional body: what changed and why>

<optional footers, e.g. BREAKING CHANGE: ..., Refs: #12>
```

| Types | Use for |
| --- | --- |
| `feat` | A user-facing capability |
| `fix` | A bug fix |
| `docs` | Documentation only |
| `refactor` | Code change with no behavior change |
| `perf` | Performance improvement |
| `test` | Adding or fixing tests |
| `build` | Build system or dependencies |
| `ci` | CI configuration |
| `chore` | Maintenance that fits nowhere else |

Common scopes: `core`, `macos`, `app`, `studio`, `ai`, `docs`, `ci`, `deps`.

Mark breaking changes with `!` after the type or scope (`feat(core)!: ...`) or with a
`BREAKING CHANGE:` footer.

## AI-assisted contributions

Using AI coding tools is welcome. A few rules apply:

- **You are the author.** You must have read, understood and tested every line you submit, and
  be able to explain it in review. "The AI wrote it" is not an answer to a review comment.
- **Agents follow [AGENTS.md](AGENTS.md).** Point your tool at it. It covers the data-safety
  rules, workflow and conventions agents tend to miss.
- **No AI attribution lines.** Don't add `Co-Authored-By` trailers for AI tools or
  "Generated with ..." footers to commits or pull requests.
- **Don't feed it private data.** Never paste personal photos, metadata, catalogs or credentials
  into an AI service while working on RASTRO.

## Architecture decisions

Decisions that are expensive to reverse, such as a new dependency, storage format, platform
API or privacy boundary, get an Architecture Decision Record in `docs/adr/`. Copy the template,
take the next number and open it in the same pull request as the change.

## Code style

- **Rust:** `cargo fmt` and `cargo clippy --all-targets -- -D warnings` must pass.
- **TypeScript:** the repository's ESLint and Prettier configuration.
- **Swift:** the Swift API Design Guidelines; keep platform helpers small and dumb.
- Identifiers, comments, docs and commit messages are written in English.

## Reporting bugs and requesting features

Use the issue templates. For bugs, include your OS version, the source device (for example
"iPhone 15, iOS 26.2") and logs with any personal paths or names removed. **Do not attach
personal photos.** If a specific file triggers the bug, describe its format, size and metadata
instead.

## Security and privacy issues

Please report these privately. See [SECURITY.md](SECURITY.md).
