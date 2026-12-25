# Native macOS isolation experiment

Burnish has a Rust probe for synthetic projects. It uses the system sandbox-exec utility. It
requires no container engine, downloaded image, background service or third-party Rust crate. Apple
marks this utility as deprecated in its local manual. Treat it as a replaceable experiment. The CLI
and desktop do not yet launch checks.

## What the probe does

1. Resolve project and work directories and reject overlapping roots.
2. Start a trusted absolute executable with a clean environment and a private work directory.
3. Apply a default-deny profile. Permit file reads, process creation, sysctl reads and writes to the
   work directory and /dev/null. Direct scratch data and tool caches outside the project.
4. Return the child status and captured streams. Never retry without the profile.

The caller owns the fresh work directory and cleanup. Do not pass a shared or populated directory.
The profile permits broad reads. It does not protect user secrets against untrusted code. An actual
runner still needs a read policy, descriptor control, bounded output, timeouts, descendant cleanup
and crash recovery. Network tests cover a direct TCP connection to a local listener. They do not
establish that every indirect communication channel is blocked.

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

All callers use `sandbox::run`. The shared module validates roots, clears the inherited environment,
sets external cache paths and captures output. A private backend constructs the protected launch.
Only the macOS adapter depends on sandbox-exec and the embedded profile. Unsupported platforms
return an error before workspace setup. A failed launcher can also return a nonzero status. Callers
must not retry the command directly.
