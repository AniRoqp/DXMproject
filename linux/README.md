# Rustblox Linux Preview

This is the experimental Linux launcher, kept separate from the Windows
Legacy application in the repository root. It does not replace or change the
Windows source or release.

## Requirements

- Linux x86_64 with a working graphics driver (Vulkan is preferred).
- A compatible `rustbucket-engine` installed at
  `~/.local/bin/rustbucket-engine`.
- A Roblox Android `.apk`, `.apkm`, `.xapk`, or `.zip` package containing
  `lib/x86_64/libroblox.so`. Roblox is not included.

The engine is not built or bundled by this launcher project. The
**Download Latest** action may not provide an x86_64 package; use **Manual
download** and **Import APK** with a package that contains the required
x86_64 library.

## Build and run the launcher

From the repository root:

```sh
cargo build --release --manifest-path linux/Cargo.toml
cargo run --release --manifest-path linux/Cargo.toml
```

Import an x86_64 Android package in the launcher, then choose **Launch Roblox**.
The launcher expects the engine at `~/.local/bin/rustbucket-engine`.

To run the CLI-only local diagnostic:

```sh
cargo run --release --manifest-path linux/Cargo.toml -- --speed-test
```

The speed test reports launcher-process startup age, CPU microbenchmark
throughput, CPU use during that benchmark, and resident memory. It does not
measure Roblox gameplay FPS or GPU performance.

## Status

This is a development preview, not a complete standalone Linux distribution.
The Windows Legacy build remains in the repository root and is not modified by
the Linux launcher.
