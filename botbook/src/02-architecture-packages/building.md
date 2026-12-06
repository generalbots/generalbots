# Building from Source 🟡 BETA

This guide covers building botserver from source, including dependencies, feature flags, and platform-specific considerations.

## Table of Contents

- [Quick Start](#quick-start)
- [Prerequisites](#prerequisites)
  - [System Requirements](#system-requirements)
  - [Install Git](#install-git)
  - [Install Rust](#install-rust)
  - [System Dependencies](#system-dependencies)
- [Clone Repository](#clone-repository)
- [Build Cache with sccache](#build-cache-with-sccache)
  - [Installation & Configuration](#installation--configuration)
  - [Ephemeral vs. Persistent Environments](#ephemeral-vs-persistent-environments)
  - [Monitoring and Maintenance](#monitoring-and-maintenance)
- [Build Configurations](#build-configurations)
  - [Minimal Build (Recommended for Server)](#minimal-build-recommended-for-server)
  - [Standard Build (Requires Desktop GUI Dependencies)](#standard-build-requires-desktop-gui-dependencies)
  - [Feature-Specific Builds](#feature-specific-builds)
- [Feature Flags](#feature-flags)
  - [Feature Details](#feature-details)
- [Build Profiles](#build-profiles)
  - [Debug Build](#debug-build)
  - [Release Build](#release-build)
- [Platform-Specific Builds](#platform-specific-builds)
  - [Linux](#linux)
  - [macOS](#macos)
  - [Windows](#windows)
- [Cross-Compilation](#cross-compilation)
  - [Install Cross-Compilation Tools](#install-cross-compilation-tools)
  - [Build for Linux from macOS/Windows](#build-for-linux-from-macoswindows)
  - [Build for Windows from Linux/macOS](#build-for-windows-from-linuxmacos)
- [Troubleshooting](#troubleshooting)
  - [Linker Errors (Linux)](#linker-errors-linux)
  - [OpenSSL Errors](#openssl-errors)
  - [libsoup-3.0 Dependency Warning](#libsoup-30-dependency-warning)
  - [PostgreSQL Library Errors](#postgresql-library-errors)
  - [Out of Memory During Build](#out-of-memory-during-build)
  - [Linker Errors](#linker-errors)
- [Common Build Errors](#common-build-errors)
  - [Error: `linker 'clang' not found`](#error-linker-clang-not-found)
  - [Error: `could not find native library pq`](#error-could-not-find-native-library-pq)
  - [Error: `openssl-sys` build failures](#error-openssl-sys-build-failures)
  - [Error: Out of memory during build](#error-out-of-memory-during-build)
  - [Error: Submodule references not found](#error-submodule-references-not-found)
  - [Error: `#[derive(RustEmbed)] folder '$CARGO_MANIFEST_DIR/ui' does not exist`](#error-deriverustembed-folder-cargo_manifest_dirui-does-not-exist)
  - [Warning: `ignoring invalid dependency 'botserver' which is missing a lib target`](#warning-ignoring-invalid-dependency-botserver-which-is-missing-a-lib-target)
- [Verify Build](#verify-build)
- [Development Builds](#development-builds)
  - [Watch Mode](#watch-mode)
  - [Check Without Building](#check-without-building)
- [Testing](#testing)
  - [Run All Tests](#run-all-tests)
  - [Run Tests for Specific Module](#run-tests-for-specific-module)
  - [Run Integration Tests](#run-integration-tests)
- [Code Quality](#code-quality)
  - [Format Code](#format-code)
  - [Lint Code](#lint-code)
  - [Check Dependencies](#check-dependencies)
  - [Security Audit](#security-audit)
  - [Quick Build Check](#quick-build-check)
- [Build Artifacts](#build-artifacts)
- [Size Optimization](#size-optimization)
  - [Strip Binary Manually](#strip-binary-manually)
  - [Use UPX Compression](#use-upx-compression)
- [Clean Build](#clean-build)
- [CI/CD Builds](#cicd-builds)
  - [GitHub Actions](#github-actions)
  - [Incus Build](#incus-build)
- [Installation](#installation)
- [Quick Reference](#quick-reference)
- [Next Steps](#next-steps)

## Quick Start

**For server deployment (no desktop GUI):**

```bash
cargo build --release --no-default-features
```

**For desktop application development (requires GTK libraries):**

```bash
sudo apt install -y libglib2.0-dev libgtk-3-dev libgdk-pixbuf-2.0-dev libcairo2-dev libpango1.0-dev libatk1.0-dev libxkbcommon-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev
cargo build --release
```

## Prerequisites

### System Requirements

- **Operating System**: Linux, macOS, or Windows
- **Rust**: 1.90 or later (2021 edition)
- **Memory**: 4GB RAM minimum (8GB recommended)
- **Disk Space**: 8GB for development environment

### Install Git

Git is required to clone the repository and manage submodules.

#### Linux

```bash
sudo apt install git
```

#### macOS

```bash
brew install git
```

#### Windows

Download and install from: https://git-scm.com/download/win

Or use winget:

```powershell
winget install Git.Git
```

### Install Rust

If you don't have Rust installed:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env
```

Verify installation:

```bash
rustc --version
cargo --version
```

### System Dependencies

#### Linux (Ubuntu/Debian)

**Base dependencies** (required for all builds):

```bash
sudo apt update
sudo apt install -y \
    clang \
    lld \
    mold \
    build-essential \
    pkg-config \
    libssl-dev \
    libpq-dev \
    cmake \
    git
```

**Desktop GUI dependencies** (required for Tauri/desktop builds):

```bash
sudo apt install -y \
    libglib2.0-dev \
    libgtk-3-dev \
    libwebkit2gtk-4.1-dev \
    libjavascriptcoregtk-4.1-dev \
    libayatana-appindicator3-dev \
    librsvg2-dev \
    libsoup-3.0-dev
```

**Note:** The webkit2gtk library must be version 4.1, not 4.0. Using the wrong version will cause build failures with error: `error: failed to run custom build command for webkit2gtk-sys v2.0.2`

**Note:** Desktop GUI dependencies are only needed if building with `--features desktop`. For minimal builds without desktop GUI, these libraries are not required.

Configure Rust to use clang as the linker:

```bash
mkdir -p ~/.cargo
cat >> ~/.cargo/config.toml << EOF
[target.x86_64-unknown-linux-gnu]
linker = "clang"
rustflags = ["-C", "link-arg=-fuse-ld=mold"] # or "lld"
EOF
```

#### Linux (Fedora/RHEL)

**Base dependencies** (required for all builds):

```bash
sudo dnf install -y \
    clang \
    lld \
    mold \
    gcc \
    gcc-c++ \
    make \
    pkg-config \
    openssl-devel \
    postgresql-devel \
    cmake \
    git
```

**Desktop GUI dependencies** (required for Tauri/desktop builds):

```bash
sudo dnf install -y \
    glib2-devel \
    gobject-introspection-devel \
    gtk3-devel \
    webkit2gtk3-devel \
    javascriptcore-gtk-devel \
    libappindicator-gtk3-devel \
    librsvg2-devel \
    libsoup3-devel
```

**Note:** Desktop GUI dependencies are only needed if building with `--features desktop`. For minimal builds without desktop GUI, these libraries are not required.

Configure Rust to use clang as the linker:

```bash
mkdir -p ~/.cargo
cat >> ~/.cargo/config.toml << EOF
[target.x86_64-unknown-linux-gnu]
linker = "clang"
rustflags = ["-C", "link-arg=-fuse-ld=mold"] # or "lld"
EOF
```

#### macOS

```bash
brew install postgresql openssl cmake git
xcode-select --install
```

#### Windows

Install Visual Studio Build Tools with C++ support from:
https://visualstudio.microsoft.com/downloads/

Select "Desktop development with C++" workload during installation.

Then install PostgreSQL manually from:
https://www.postgresql.org/download/windows/

## Clone Repository

```bash
git clone --recursive https://github.com/GeneralBots/generalbots.git
cd gb
```

If you cloned without `--recursive`, initialize submodules:

```bash
git submodule update --init --recursive
```

## Build Cache with sccache

sccache (Shared Compilation Cache) caches compilation artifacts to accelerate rebuilds across different environments.

### Installation & Configuration

```bash
cargo install sccache
mkdir -p ~/.cargo
echo '[build]
compiler = "sccache"' >> ~/.cargo/config.toml
export RUSTC_WRAPPER=sccache
```

### Ephemeral vs. Persistent Environments

The decision to use `sccache` depends heavily on your build environment:

#### 1. When to use sccache (Ephemeral/Clean CI)
Use `sccache` in environments that start with a **clean disk** for every build (e.g., standard GitHub Actions, cloud-based CI). Since the `target/` directory is lost between runs, `sccache` allows you to recover compiled artifacts from a remote bucket (S3/GCS) or global persistent cache, saving hours of dependency recompilation.

#### 2. When to avoid sccache (Persistent/Self-hosted)
If you are using a **self-hosted runner** with a **persistent `target/` directory** (like the standard General Bots production setup), Cargo's native incremental logic is usually faster than `sccache`.
- **Reason**: Cargo native incrementalism only checks file timestamps and metadata. `sccache` must calculate cryptographic hashes of every source file, which adds overhead.
- **Recommendation**: For persistent runners, rely on `CARGO_INCREMENTAL=1` and a fast linker like `mold` or `lld`.

### Monitoring and Maintenance

Verify cache hits:
```bash
sccache --show-stats
```

Clear cache if needed:
```bash
sccache --zero-stats
```

## Build Configurations

### Minimal Build (Recommended for Server)

Build without desktop GUI dependencies:

```bash
cargo build --release --no-default-features
```

This excludes:
- Desktop GUI (Tauri) - No GTK libraries required
- Vector database (Qdrant)
- Email integration (IMAP)

**Use this for:** Server deployments, Docker containers, CI/CD, or when GTK libraries are not available.

### Standard Build (Requires Desktop GUI Dependencies)

Build with default features (includes desktop support):

```bash
cargo build --release
```

**Requires:** GTK development libraries (see "Desktop GUI dependencies" in prerequisites).

**Use this for:** Desktop application development or when you need native GUI features.

### Feature-Specific Builds

#### With Vector Database

Enable Qdrant vector database support:

```bash
cargo build --release --features vectordb
```

#### With Email Support

Enable IMAP email integration:

```bash
cargo build --release --features email
```

#### Desktop Application

Build as desktop app with Tauri (default):

```bash
cargo build --release --features desktop
```

#### All Features

Build with all optional features:

```bash
cargo build --release --all-features
```

## Feature Flags

botserver supports the following features defined in `Cargo.toml`:

```toml
[features]
default = ["desktop"]
vectordb = ["qdrant-client"]
email = ["imap"]
desktop = ["dep:tauri", "dep:tauri-plugin-dialog", "dep:tauri-plugin-opener"]
```

### Feature Details

| Feature | Dependencies | Purpose |
|---------|--------------|---------|
| `desktop` | tauri, tauri-plugin-dialog, tauri-plugin-opener | Native desktop application with system integration |
| `vectordb` | qdrant-client | Semantic search with Qdrant vector database |
| `email` | imap | IMAP email integration for reading emails |

## Build Profiles

### Debug Build

For development with debug symbols and no optimizations:

```bash
cargo build
```

Binary location: `target/debug/botserver`

### Release Build

Optimized for production with LTO and size optimization:

```bash
cargo build --release
```

Binary location: `target/release/botserver`

The release profile in `Cargo.toml` uses aggressive optimization:

```toml
[profile.release]
lto = true              # Link-time optimization
opt-level = "z"         # Optimize for size
strip = true            # Strip symbols
panic = "abort"         # Abort on panic (smaller binary)
codegen-units = 1       # Better optimization (slower build)
```

## Platform-Specific Builds

### Linux

Standard build works on most distributions:

```bash
cargo build --release
```

For static linking (portable binary):

```bash
RUSTFLAGS='-C target-feature=+crt-static' cargo build --release --target x86_64-unknown-linux-gnu
```

### macOS

Build for current architecture:

```bash
cargo build --release
```

Build universal binary (Intel + Apple Silicon):

```bash
rustup target add x86_64-apple-darwin aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
lipo -create \
    target/x86_64-apple-darwin/release/botserver \
    target/aarch64-apple-darwin/release/botserver \
    -output botserver-universal
```

#### macOS desktop bundle (.dmg)

The desktop edition is built on an Apple Silicon host. Stage the Mach-O
sidecar with the name Tauri expects, then pass both bundle overrides:

```bash
cargo build -p botserver --release --no-default-features --features desktop-local
cargo build -p botui --release
cargo build -p botapp --release --features desktop-local,custom-protocol
desktop/macos/stage-sidecar.sh aarch64-apple-darwin
cd botapp
cargo tauri build \
    --features desktop-local,custom-protocol \
    --config tauri.desktop-local.conf.json \
    --config tauri.macos.conf.json \
    --bundles dmg,app
```

The second `--config` wins on arrays, so `tauri.macos.conf.json` narrows the
output to `app`/`dmg` while `tauri.desktop-local.conf.json` still supplies
`externalBin` and the resources. The artifact is unsigned; signing and
notarization are future work (see `desktop/macos/README.md`). The Linux service
stack and Incus agent have no native darwin builds, so run them in a Linux VM
or on a remote Incus host.

### Windows

Build with MSVC toolchain:

```bash
cargo build --release
```

Binary location: `target\release\botserver.exe`

## Cross-Compilation

### Install Cross-Compilation Tools

```bash
cargo install cross
```

### Build for Linux from macOS/Windows

```bash
cross build --release --target x86_64-unknown-linux-gnu
```

### Build for Windows from Linux/macOS

```bash
cross build --release --target x86_64-pc-windows-gnu
```

## Troubleshooting

### Linker Errors (Linux)

**Error: `linker 'clang' not found`**

This occurs when clang/lld is not installed:

```bash
sudo apt install clang lld
```

Then configure Rust to use clang:

```bash
mkdir -p ~/.cargo
cat >> ~/.cargo/config.toml << EOF
[target.x86_64-unknown-linux-gnu]
linker = "clang"
rustflags = ["-C", "link-arg=-fuse-ld=lld"]
EOF
```

### OpenSSL Errors

If you encounter OpenSSL linking errors:

**Linux:**
```bash
sudo apt install libssl-dev
```

**macOS:**
```bash
export OPENSSL_DIR=$(brew --prefix openssl)
cargo build --release
```

**Windows:**
```powershell
# Use vcpkg
vcpkg install openssl:x64-windows
$env:OPENSSL_DIR="C:\vcpkg\installed\x64-windows"
cargo build --release
```

### libsoup-3.0 Dependency Warning

**Warning:** `pkg-config exited with status code 1` when searching for `libsoup-3.0`

This occurs when the libsoup-3.0 development library is missing but is required by a transitive dependency for desktop features.

**Solution (Linux):**

```bash
sudo apt install libsoup-3.0-dev
```

**Solution (Fedora/RHEL):**

```bash
sudo dnf install libsoup3-devel
```

**Solution (macOS):**

```bash
brew install libsoup
export PKG_CONFIG_PATH=$(brew --prefix libsoup)/lib/pkgconfig:$PKG_CONFIG_PATH
```

**Note:** This library is only needed for desktop/Tauri builds with GTK dependencies. If building with `--no-default-features` for server-only deployments, this library is not required and the warning can be safely ignored.

### PostgreSQL Library Errors

If libpq is not found:

**Linux:**
```bash
sudo apt install libpq-dev
```

**macOS:**
```bash
brew install postgresql
export PQ_LIB_DIR=$(brew --prefix postgresql)/lib
```

**Windows:**
```powershell
# Ensure PostgreSQL is in PATH
$env:PQ_LIB_DIR="C:\Program Files\PostgreSQL\15\lib"
```

### Out of Memory During Build

The project default is **6 jobs**, set in `.cargo/config.toml`. Only reduce it
on a host that cannot fit the default (see the memory note below).

Use sccache to cache compilations (helps avoid recompilation in ephemeral CI, but does not reduce peak memory of a single crate):

```bash
cargo install sccache
export RUSTC_WRAPPER=sccache
cargo build --release
```

If `rustc` is SIGKILLed (the process reports "Killed"), reduce parallel jobs for
that host only:

```bash
cargo build --release -j 2
# or
CARGO_BUILD_JOBS=2 cargo build --release
```

On a very tight host (for example the 4.5 GiB dev container building the
`botserver` graph), use `CARGO_BUILD_JOBS=1`; the default of 6 does not fit
there. This is an environment-specific exception, not the project default.

### Linker Errors

Ensure you have a C/C++ compiler:

**Linux:**
```bash
sudo apt install build-essential
```

**macOS:**
```bash
xcode-select --install
```

**Windows:**
Install Visual Studio Build Tools with C++ support.

## Common Build Errors

### Error: `linker 'clang' not found`

**Cause:** The C/C++ toolchain is missing or not configured.

**Solution (Linux):**

1. Install clang and lld:
```bash
sudo apt update
sudo apt install -y clang lld build-essential
```

2. Configure Rust to use clang:
```bash
mkdir -p ~/.cargo
cat > ~/.cargo/config.toml << 'EOF'
[build]
rustflags = ["-C", "linker=clang", "-C", "link-arg=-fuse-ld=lld"]

[target.x86_64-unknown-linux-gnu]
linker = "clang"
EOF
```

3. Clean and rebuild:
```bash
cargo clean
cargo build --release
```

**Solution (macOS):**

```bash
xcode-select --install
```

**Solution (Windows):**

Install Visual Studio Build Tools with "Desktop development with C++" workload.

### Error: `could not find native library pq`

**Cause:** PostgreSQL development libraries are missing.

**Solution:**

**Linux:**
```bash
sudo apt install libpq-dev
```

**macOS:**
```bash
brew install postgresql
export PQ_LIB_DIR=$(brew --prefix postgresql)/lib
```

**Windows:** Install PostgreSQL from postgresql.org

### Error: `openssl-sys` build failures

**Cause:** OpenSSL headers are missing.

**Solution:**

**Linux:**
```bash
sudo apt install libssl-dev pkg-config
```

**macOS:**
```bash
brew install openssl
export OPENSSL_DIR=$(brew --prefix openssl)
export OPENSSL_LIB_DIR=$(brew --prefix openssl)/lib
export OPENSSL_INCLUDE_DIR=$(brew --prefix openssl)/include
```

### Error: Out of memory during build

**Cause:** Too many parallel compilation jobs for the host's memory.

**Solution:**

The default is 6 jobs (`.cargo/config.toml`). Reduce it only on a low-memory host:

```bash
CARGO_BUILD_JOBS=2 cargo build --release
# very tight host (rustc SIGKILLed):
CARGO_BUILD_JOBS=1 cargo build --release
```

Or limit memory:
```bash
ulimit -v 4000000  # Limit to 4GB
cargo build --release
```

### Error: Submodule references not found

**Cause:** Submodules not initialized.

**Solution:**

```bash
git submodule update --init --recursive
```

Or re-clone with submodules:
```bash
git clone --recursive https://github.com/GeneralBots/generalbots.git
```

### Error: `#[derive(RustEmbed)] folder '$CARGO_MANIFEST_DIR/ui' does not exist`

**Cause:** The `rust-embed` crate cannot expand the `$CARGO_MANIFEST_DIR` variable without the `interpolate-folder-path` feature enabled.

**Solution:**

Ensure the workspace `Cargo.toml` has the feature enabled:

```toml
rust-embed = { version = "8.5", features = ["interpolate-folder-path"] }
```

This feature allows rust-embed to expand cargo environment variables like `$CARGO_MANIFEST_DIR` in the folder path attribute.

### Warning: `ignoring invalid dependency 'botserver' which is missing a lib target`

**Cause:** The `bottest` crate incorrectly specifies `botserver` as a dependency, but `botserver` is a binary-only crate with no library target.

**Solution:**

Remove the invalid dependency from `bottest/Cargo.toml`:

```toml
[dependencies]
# Note: botserver is a binary-only crate, tested by spawning the process
botlib = { path = "../botlib", features = ["database"] }
```

Integration tests should spawn the botserver binary as a separate process rather than linking against it as a library.

## Verify Build

After building, verify the binary works:

```bash
./target/release/botserver --version
```

Expected output: `botserver 7.1.2` or similar.

## Development Builds

### Watch Mode

Auto-rebuild on file changes:

```bash
cargo install cargo-watch
cargo watch -x 'build --release'
```

### Check Without Building

Fast syntax and type checking:

```bash
cargo check
```

With specific features:

```bash
cargo check --features vectordb,email
```

## Testing

### Run All Tests

```bash
cargo test
```

### Run Tests for Specific Module

```bash
cargo test --package botserver --lib bootstrap::tests
```

### Run Integration Tests

```bash
cargo test --test '*'
```

## Code Quality

### Format Code

```bash
cargo fmt
```

### Lint Code

```bash
cargo clippy -- -D warnings
```

### Check Dependencies

```bash
cargo tree
```

Find duplicate dependencies:

```bash
cargo tree --duplicates
```

### Security Audit

Run security audit to check for known vulnerabilities in dependencies:

```bash
cargo install cargo-audit
cargo audit
```

This should be run regularly during development to ensure dependencies are secure.

### Quick Build Check

Check if everything compiles without building:

```bash
cargo check --all-features
```

This is much faster than a full build and catches most errors.

## Build Artifacts

After a successful release build, you'll have:

- `target/release/botserver` - Main executable
- `target/release/build/` - Build script outputs
- `target/release/deps/` - Compiled dependencies

## Size Optimization

The release profile already optimizes for size. To further reduce:

### Strip Binary Manually

```bash
strip target/release/botserver
```

### Use UPX Compression

```bash
upx --best --lzma target/release/botserver
```

Note: UPX may cause issues with some systems. Test thoroughly.

## Clean Build

Remove all build artifacts:

```bash
cargo clean
```

## CI/CD Builds

For automated builds in CI/CD pipelines:

### GitHub Actions

```yaml
name: Build

on: [push, pull_request]

jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          submodules: recursive
      
      - name: Install Rust
        uses: dtolnay/rust-toolchain@stable
      
      - name: Install Dependencies
        run: |
          sudo apt update
          sudo apt install -y clang lld build-essential pkg-config libssl-dev libpq-dev cmake
      
      - name: Cache sccache
        uses: actions/cache@v3
        with:
          path: ~/.cache/sccache
          key: ${{ runner.os }}-sccache-${{ hashFiles('**/Cargo.lock') }}
      
      - name: Build
        run: cargo build --release --all-features
```

### Incus Build

Build inside Incus container:

```bash
# Create build container
incus launch images:ubuntu/22.04 botserver-build

# Configure container with build resources
incus config set botserver-build limits.memory 4GiB
incus config set botserver-build limits.cpu 4

# Install build dependencies
incus exec botserver-build -- bash -c "
apt-get update
apt-get install -y clang lld build-essential pkg-config libssl-dev libpq-dev cmake curl git
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source \$HOME/.cargo/env
"

# Build botserver
incus exec botserver-build -- bash -c "
git clone --recursive https://github.com/GeneralBots/generalbots.git /build
cd /build
source \$HOME/.cargo/env
cargo build --release --no-default-features
"

# Copy binary from container
incus exec botserver-build -- cat /build/target/release/botserver > /usr/local/bin/botserver
chmod +x /usr/local/bin/botserver
```

## Installation

After building, install system-wide:

```bash
sudo install -m 755 target/release/botserver /usr/local/bin/
```

Or create a symlink:

```bash
ln -s $(pwd)/target/release/botserver ~/.local/bin/botserver
```

Verify installation:

```bash
botserver --version
```

Expected output: `botserver 7.1.2` or similar.

## Quick Reference

| Command | Purpose |
|---------|---------|
| `cargo build --release` | Optimized production build (6 jobs by default) |
| `cargo build --release -j 2` | Build with limited parallelism (low-memory host) |
| `cargo check` | Fast syntax/type checking |
| `cargo test` | Run all tests |
| `cargo clippy` | Lint code |
| `cargo clean` | Remove build artifacts |
| `CARGO_BUILD_JOBS=2 cargo build` | Limit build jobs (low-memory host) |
| `RUSTC_WRAPPER=sccache cargo build` | Use compilation cache |

## Next Steps

After building:

1. Run the bootstrap process to install dependencies
2. Configure `.env` file with database credentials
3. Start botserver and access web interface
4. Create your first bot from templates

See [Chapter 01: Run and Talk](../01-getting-started/) for next steps.

## Related

- [Installation](../01-getting-started/installation.md) — installing the binary instead of building it
- [Hardware and scaling](../11-hardware-scaling/) — resources a debug build needs
- [Cargo tools](./cargo-tools.md) — the workspace tooling
