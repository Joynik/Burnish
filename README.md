# ![Burnish icon](docs/brand/readme.svg) Burnish

**Check your changes before you commit.** Run stricter checks without editing your project’s
settings.

[Download for Apple Silicon](https://github.com/Joynik/Burnish/releases/latest) ·
[Guide](docs/GUIDE.md) · [CLI](docs/CLI.md)

## What changed?

A stricter linter can flag hundreds of issues in an existing project. Burnish lets you save a
baseline, check your changes and see which problems you introduced or fixed.

- **Choose the scope.** Check a whole project, changed files or just what you staged.
- **Set the bar.** Preview a preset and limit new errors or warnings before committing.
- **Review the results.** Compare against Git, inspect a finding and open it in your editor.
- **Work with a coding agent.** Use the same profiles from the bundled CLI and request numbered
  findings with a byte limit.

Burnish runs locally on macOS. It uses tools you already have, such as Ruff, ty and Clippy. It does
not install checkers or apply fixes.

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

1. Open **Projects** and add your project folder.
2. In **Check**, select the languages and a level.
3. Run the check. Review the findings and save a baseline for your next run.

[Desktop](docs/DESKTOP.md) · [Tool setup](docs/TOOLS.md) · [Isolation limits](docs/ISOLATION.md) ·
[Release notes](CHANGELOG.md)
