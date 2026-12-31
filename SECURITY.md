# Security Policy

RASTRO handles some of the most personal data people have: their photos, videos, where they
were and who they were with. We take reports about it seriously.

## Supported versions

RASTRO is pre-alpha. Only the latest commit on `main` receives fixes.

## Reporting a vulnerability

**Please do not open a public issue.** Report privately through GitHub instead:

1. Go to the repository's **Security** tab.
2. Click **Report a vulnerability**.
3. Describe the issue, how to reproduce it and the impact you expect.

You can expect an acknowledgement within a few days. We will keep you updated as we work on a
fix and credit you in the release notes if you'd like.

## What we especially want to hear about

- Any way RASTRO could modify, move or delete an original without explicit user confirmation
- Media, thumbnails or metadata (location, faces, device identifiers) leaving the machine
  without consent, or more data being sent than the user approved
- API keys or other credentials ending up in the catalog, logs, crash reports or exports
- Location or other metadata surviving in files that RASTRO says it stripped
- Path traversal, or parsing bugs in image, video or metadata handling that could lead to code
  execution
