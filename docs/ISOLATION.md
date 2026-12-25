# macOS isolation

The desktop and CLI use the same Rust launcher. It requires the deprecated macOS sandbox-exec
utility. No Docker image or background service is required.

1. Resolve the project, temporary workspace and cache. Reject overlapping project storage.
2. Clear the inherited environment and use a private home and temporary directory.
3. Allow reads, subprocesses and writes to the workspace, leased tool cache and /dev/null.
4. Capture stdout and stderr. Enforce a timeout and a shared 16 MiB limit. Stop the process group on
   cancellation. Never retry without isolation.

Only check trusted projects and executables. The profile allows broad reads. A tool can include
private file contents in diagnostics. Direct network access is denied. Tests cover a loopback TCP
connection and child processes. They cannot establish that all indirect channels are blocked. A
detached process can outlive a crash. The next check cleans abandoned workspaces in the same
temporary root. Remove unused caches from Settings. Cargo uses a temporary home with links to
existing local dependency trees. The sandbox restricts writes to these trees. Repository build
scripts may execute inside the sandbox.

## Reproduce

Run the Rust integration tests on macOS from a regular terminal with Rust installed via rustup and
the native linker available. A parent sandbox may prevent applying another sandbox profile.

```sh
cargo test --manifest-path src-tauri/Cargo.toml --test isolation
```

The fixtures exercise creation, deletion, symlink writes, external cache writes, failure cleanup and
an offline Cargo build script. The script tests a live loopback listener and launches a child
process. The test harness removes only its own synthetic directories.

## Decision

Continue the native prototype on supported hosts. Investigate a signed
[App Sandbox helper](https://developer.apple.com/documentation/xcode/embedding-a-helper-tool-in-a-sandboxed-app)
before shipping. Verify the helper can launch the required toolchains under the selected policy. If
the platform cannot apply the policy, report the failure. Never silently run outside it. The
proposed one-run filesystem exception is only viable if offline enforcement remains available.

A virtual machine would require a guest toolchain and persistent disk management. Docker is outside
the current implementation. If added later, reuse one prebuilt image pinned by digest, disable pulls
during checks, remove ephemeral containers on exit, mount source read-only and use bounded temporary
storage. Never prune unrelated images, volumes or build caches.

## Platform boundary

Callers use `sandbox::run` or `sandbox::cached`. The shared module validates roots, clears the
inherited environment, sets external cache paths and captures output. A private backend constructs
the protected launch. Only the macOS adapter depends on sandbox-exec and the embedded profile.
Unsupported platforms return an error before workspace setup. A failed launcher can also return a
nonzero status. Callers must not retry the command directly.
