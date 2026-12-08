# Git Commit Auto for OpenIDEA

Generate commit messages from the changes checked in OpenIDEA's Commit panel. Built with Rust and the official OpenIDEA SDK, based on the author's original IDEA plugin.

## Standard OpenIDEA

Version 0.3.0 targets **official OpenIDEA 0.1.58, plugin API 1.21**. No modified application or host patch is required.

- A three-part panel: global iteration tags, editable message without a tag, and preview with the selected tag.
- Custom OpenAI-compatible Chat Completions endpoints only. Configure a URL, API key and model; no vendor presets or local AI process.
- A separate settings dialog preserves the IDEA layout. Open it with the panel's **Settings** text button or **Git Commit Auto: Open settings** in Find Action. Configuration is global across projects.
- New configurations remain drafts until validation succeeds. Failed validation never creates a profile or replaces the saved key. Keys stay in the operating system keychain.
- Panel and settings UI follow the IDE language. Commit-message output language is independently selectable. Missing translations fall back to English.
- Actual SSE output, cancellation and draft revision protection. No simulated character animation. Supported Aliyun and DeepSeek endpoints receive their protocol's thinking-disable parameter; other APIs receive standard Chat Completions fields.

**Submit fills the commit message only.** If Commit is hidden, open it manually using your configured shortcut. The plugin never commits, pushes, stages changes, formats files or changes checkbox selection. Standard OpenIDEA 0.1.58 has no universal plugin action that only opens Commit without other side effects.

The plugin never opens its panel during startup; OpenIDEA itself controls restoration of previously open tool windows.

## Installation

Install a signed `.oiplugin` using **Settings → Plugins → Install Plugin from Package File…**, or the marketplace once its listing is approved. Grant the requested capabilities, open a Git project and use **Settings** to add and validate an API configuration.

Only checked files and checked hunks from `pending_commit` are analyzed. Unchecked repository changes are not sent. Review generated text before committing in OpenIDEA.

## Permissions and data

| Capability | Purpose |
| --- | --- |
| `project.read` | Identify the project and read local HEAD reflog evidence for completion cleanup. |
| `vcs.read` | Read the checked commit diff and verify commit history for result cleanup. |
| `vcs.write` | Fill the native commit message using revision checks; no commit or staging operations. |
| `storage` | Global settings, tags and selection; per-project generated message and ownership metadata. |
| `events` | Generation timers, closed-project cancellation and VCS changes. |
| `clipboard` | Copy generated text when requested or enabled. |
| `secrets` (optional) | Store API keys in the OS keychain and insert them into authorized request headers. |
| `net:ask` (optional) | Ask the IDE to allow the API domain the user configured. Send only prompts and checked diffs. |
| `events.input` (optional) | Optional generation when a Commit action is invoked. |

No process permission, telemetry, feedback sender or Codex credential access. API endpoints must use HTTPS, except loopback HTTP. URLs with credentials, queries or fragments are rejected. API validation sends only a small connection test, without project content.

Up to 128 named configurations use 256 predefined secure credential slots. Key rotations retain earlier slots to protect in-flight requests; unused keys can be removed using the host's secret management. A full credential pool fails clearly rather than overwriting an active key.

## Draft and completion behavior

User edits, Amend changes or a changed selection stop automatic draft replacement. Global tag changes update only a draft still owned by the plugin. Generated output remains project-specific.

The optional **Clear Git Commit Auto preview after a successful commit** check records the result before committing. Cleanup requires matching history and branch, exactly one new on-disk HEAD reflog entry proving a commit, no remaining checked changes, and unchanged message text and Amend state. The native message is cleared with a revision check, then the matching plugin preview is cleared. A failed revision check preserves the preview.

Missing or rotated reflogs, linked worktrees, multi-root commits, changed hook messages, commits taking over a minute, disabled checks and newer plugin results retain the preview. The standard SDK cannot distinguish a newly recreated draft with identical text and an empty selection from the just-committed draft.

## Upgrade from the experimental companion-host version

Versions through 0.2.5 used a modified OpenIDEA application. Version 0.3.0 uses standard APIs and a different global settings store. Existing tag and generated-message records are retained. Old host configuration and keychain items are not erased. API profiles must be migrated and validated before use; arbitrary old dynamic key names cannot be accessed by a standard plugin. Never copy an API key into a settings JSON file.

## Build and verify

Requires Rust stable, `wasm32-wasip2`, and Python 3.11+ (or Python 3.9+ with `tomli`).

```sh
rustup target add wasm32-wasip2
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
bash scripts/build.sh
```

The vendored official SDK is unchanged; `UPSTREAM.json` pins its Git blob hashes. The local build produces `dist/plugin.wasm` and an unsigned development package. A public release is signed using the official publisher tool:

```sh
openidea-plugin check .
openidea-plugin pack . --key /secure/path/zhanghl.key --publisher zhanghl --out dist/zhanghl.git-commit-tool-0.3.0.oiplugin
```

The signing key is not part of the project. Marketplace acceptance additionally requires the official registry's checks and maintainer review.
