# Burnish

Burnish runs offline code checks on macOS. The desktop and bundled CLI share profiles, a project
queue, diagnostic history and exclusions. Burnish does not install tools or apply fixes.

## First check

1. Install the tools you want to run. Use only trusted tools and projects.
2. Open Burnish and add a project. Check the detected languages in Projects.
3. Select a level. Use the information button to inspect the planned steps.
4. Run the check. Review individual findings or compare with a previous run.

| Language | Light | Standard | Strict |
| --- | --- | --- | --- |
| Python | Basic Ruff rules | Ruff and ty | More Ruff rules and stricter ty |
| Rust | Cargo check | Cargo check and Clippy | Adds Clippy pedantic |
| JavaScript and TypeScript | Bun lint errors | Bun lint with warnings | Adds Bun format check |

Choose a single language when a project uses multiple toolchains. Set the working directory in a
preset for nested manifests. Cargo requires a current lockfile and locally available dependencies.
Bun and Cargo can read project settings. Review [isolation limits](docs/ISOLATION.md) before use.

## Local data

Burnish stores its settings, logs, database and caches under `~/.config/.burnish` by default. The
database includes raw tool output. It can contain source fragments and private paths. Do not publish
it. The optional manual Git workflow uses a dedicated trusted repository and includes only level
mappings, global profiles and presets in `burnish.toml`. Review the file before sending.

## Build on macOS

Use Rust, Apple command line tools, Bun and mise. Install frontend dependencies with
`bun install --frozen-lockfile`. Run `mise run app:build`. The local bundle is
`src-tauri/target/release/bundle/macos/Burnish.app`. Run `mise run test` from a terminal that can
start sandbox-exec. Integration tests require Ruff, ty, Bun and a rustup toolchain with Clippy.

## Guides

- [CLI and exit codes](docs/CLI.md)
- [Custom tools](docs/TOOLS.md)
- [Parser templates](docs/PARSERS.md)
- [Offline catalogs](docs/CATALOGS.md)

## Move history

Use Settings → Paths → Database. Choose a folder without an existing `runs.sqlite`. Finish all
checks before confirming. Burnish verifies the new copy before switching and keeps the original. If
an external database is unavailable, reconnect the volume. Burnish will not create a replacement.
