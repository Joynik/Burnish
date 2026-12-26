# ![Burnish icon](docs/brand/readme.svg) Burnish

**Check your changes before you commit.** Run stricter checks without editing your project’s
settings.

[Download for Apple Silicon](https://github.com/Joynik/Burnish/releases/latest) ·
[Guide](docs/GUIDE.md) · [CLI](docs/CLI.md)

## What you can check

A stricter linter can flag hundreds of issues in an existing project. Burnish lets you save a
baseline, check your changes and see which problems you introduced or fixed.

- Preview which tools will run for your project, languages and check level.
- Check a whole project, Git changes, staged files or just the lines you changed.
- Set limits on new errors and warnings. Inspect the affected code and open it in your editor.
- [Replay a check](docs/DESKTOP.md#replay-a-check) with current or saved settings. Expand rule
  changes to see which codes were added or removed.
- [Test a custom tool](docs/TOOLS.md#saved-tests) with saved output, including errors and timeouts.
- Reopen past checks by project or share a filtered report with a coding agent.

Burnish runs locally on macOS. It uses tools you already have, such as Ruff, ty and Clippy. It does
not install checkers or apply fixes.

The native desktop and bundled CLI share profiles, history and exclusions.

## Install

On an Apple Silicon Mac with [Homebrew](https://brew.sh), run

```sh
brew install --cask joynik/tap/burnish
```

The app is ad hoc signed and not notarized by Apple. The cask removes the quarantine flag from
Burnish.app. Use it only if you trust this publisher.

Prefer a manual install? [Download the DMG](https://github.com/Joynik/Burnish/releases/latest) and
drag Burnish to Applications.

## Your first check

1. Open a trusted project folder. Choose **Standard** and review the planned tools.
2. Open **Scope** to narrow the check, then select **Run check** (⌘Return).
3. Select a finding to see the code. Select the total time to review steps or pin a baseline.

The [desktop guide](docs/DESKTOP.md) covers the GPUI interface introduced in Burnish 0.3.0. See
[Build on macOS](docs/GUIDE.md#build-on-macos) to run Burnish from source.

[Tool setup](docs/TOOLS.md) · [Isolation limits](docs/ISOLATION.md) ·
[Release notes](CHANGELOG.md)
