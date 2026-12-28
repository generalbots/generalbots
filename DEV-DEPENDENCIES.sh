#!/bin/bash
# DEV-DEPENDENCIES.sh - Build dependencies for General Bots
#
# Superset of DEPENDENCIES.sh: it installs the runtime libraries first (by
# calling that script) and then adds what is only needed to COMPILE:
# compiler/linker (clang, lld, mold), -dev headers, protobuf, Rust, and the
# cargo audit tools. User mode is web-only and never requires GTK/WebKitGTK.
#
# Running bots from a published binary? DEPENDENCIES.sh alone is enough.
# Usage: sudo ./DEV-DEPENDENCIES.sh            # system-wide setup
#        ./DEV-DEPENDENCIES.sh --user         # no-root setup
#        ./DEV-DEPENDENCIES.sh --user --desktop-check  # Debian 13, cargo check only
set -eo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
USER_MODE=0
if [ "${1:-}" = "--user" ]; then USER_MODE=1; shift; fi
DESKTOP_CHECK=0
if [ "$USER_MODE" = 1 ] && [ "${1:-}" = "--desktop-check" ]; then DESKTOP_CHECK=1; shift; fi
if [ "$#" != 0 ]; then echo "Usage: $0 [--user [--desktop-check]]" >&2; exit 2; fi
if [ "$USER_MODE" -eq 0 ] && [ "$EUID" -ne 0 ]; then
  echo "Run as root (use sudo), or use: $0 --user" >&2
  exit 1
fi

if [ "$USER_MODE" -eq 1 ]; then
  umask 077
  # Keep every writable install inside the checkout; never write /usr, $HOME,
  # or system package databases in user mode.
  LOCAL_PREFIX="$(realpath -m "${GB_LOCAL_PREFIX:-$SCRIPT_DIR/.local}")"
  export CARGO_HOME="${CARGO_HOME:-$LOCAL_PREFIX/cargo}"
  export RUSTUP_HOME="${RUSTUP_HOME:-$LOCAL_PREFIX/rustup}"
  export PATH="$CARGO_HOME/bin:$LOCAL_PREFIX/bin:$PATH"
  mkdir -p "$LOCAL_PREFIX/bin"
  echo "User mode: local prefix $LOCAL_PREFIX"
fi

install_desktop_headers() (
  # Tauri's sys crates probe the development metadata even for cargo check.
  # Download without installing or running package scripts on the host.
  . /etc/os-release
  if [ "$ID" != debian ] || [ "$VERSION_ID" != 13 ]; then
    echo "Rootless desktop checks currently require Debian 13." >&2
    exit 1
  fi
  local arch cache deb
  arch="$(cc -print-multiarch)"
  cache="$(mktemp -d "$LOCAL_PREFIX/desktop.XXXXXX")"
  trap 'rm -rf -- "$cache"' EXIT
  cd "$cache"
  mkdir -p lists/partial
  mkdir -p lists/partial "$LOCAL_PREFIX/native/root"
  local options=(-o "Dir::State::lists=$cache/lists")
  apt-get "${options[@]}" -o APT::Update::Error-Mode=any update
  local packages=(
    libglib2.0-dev libgio-2.0-dev libglib2.0-0t64 libdbus-1-dev libsystemd-dev
    libgtk-3-dev libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev
    libatk1.0-dev libatk-bridge2.0-dev libatspi2.0-dev libcloudproviders-dev
    libpango1.0-dev libcairo2-dev libgdk-pixbuf-2.0-dev libharfbuzz-dev
    libfontconfig-dev libfreetype-dev libpng-dev libpixman-1-dev libfribidi-dev
    libthai-dev libgraphite2-dev libdatrie-dev libmount-dev libblkid-dev
    libselinux1-dev libpcre2-dev libepoxy-dev libx11-dev libxrender-dev
    libxext-dev libxcb1-dev libxcb-render0-dev libxcb-shm0-dev libxau-dev
    libxdmcp-dev libbrotli-dev libsysprof-capture-4-dev libnghttp2-dev
    libpsl-dev libxml2-dev libffi-dev libsm-dev libice-dev libsepol-dev
    libzstd-dev libbz2-dev liblzma-dev zlib1g-dev libxfixes-dev libxi-dev
    libxtst-dev libxrandr-dev libxcursor-dev libxinerama-dev libxcomposite-dev
    libxdamage-dev libwayland-dev libxkbcommon-dev x11proto-dev xtrans-dev
    libxft-dev libjpeg62-turbo-dev libtiff-dev libsqlite3-dev libdeflate-dev
    libjbig-dev liblerc-dev libwebp-dev libsharpyuv-dev libegl-dev libgl-dev
    libglx-dev libglvnd-dev
  )
  apt-get "${options[@]}" download "${packages[@]}"
  for deb in ./*.deb; do dpkg-deb -x "$deb" "$LOCAL_PREFIX/native/root"; done
  cd "$LOCAL_PREFIX/native/root/usr"
  sed -i 's|^prefix=/usr$|prefix=${pcfiledir}/../../..|' "lib/$arch/pkgconfig/"*.pc
  sed -i 's|^prefix=/usr$|prefix=${pcfiledir}/../..|' share/pkgconfig/*.pc
  PKG_CONFIG_PATH="$PWD/lib/$arch/pkgconfig:$PWD/share/pkgconfig" \
    pkg-config --cflags glib-2.0 dbus-1 gtk+-3.0 webkit2gtk-4.1 >/dev/null
)

install_user_libpq() {
  local runtime package_dir deb bundled bundled_root
  runtime="$(cc -print-file-name=libpq.so.5)"
  bundled_root="${BOTSERVER_STACK_PATH:-$LOCAL_PREFIX/web-stack}/bin/tables"
  bundled="$bundled_root/lib/libpq.so.5.18"
  if [ ! -f "$runtime" ] && [ -f "$bundled" ]; then
    runtime="$bundled"
  fi
  if [ ! -f "$runtime" ]; then
    runtime="$LOCAL_PREFIX/sysroot/usr/lib/$(cc -print-multiarch)/libpq.so.5"
    if [ ! -f "$runtime" ]; then
      command -v apt-get >/dev/null && command -v dpkg-deb >/dev/null || {
        echo "libpq.so.5 is required. Install the PostgreSQL client library or make it visible to cc." >&2
        return 1
      }
      package_dir="$(mktemp -d "$LOCAL_PREFIX/libpq.XXXXXX")"
      (
        cd "$package_dir"
        mkdir -p lists/partial
        apt_options=(-o "Dir::State::lists=$package_dir/lists")
        apt-get "${apt_options[@]}" -o APT::Update::Error-Mode=any update &&
          apt-get "${apt_options[@]}" download libpq5
      )
      for deb in "$package_dir"/libpq5_*.deb; do
        dpkg-deb -x "$deb" "$LOCAL_PREFIX/sysroot"
      done
    fi
    [ -f "$runtime" ] || { echo "Could not locate the extracted libpq.so.5" >&2; return 1; }
    ln -sfn "$(realpath "$runtime")" "$LOCAL_PREFIX/lib/libpq.so.5"
    runtime="$LOCAL_PREFIX/lib/libpq.so.5"
  fi
  ln -sfn "$(realpath "$runtime")" "$LOCAL_PREFIX/lib/libpq.so"
  # pq-sys links `-lpq` when building tests and binaries. Keep the bundled
  # static archive visible to the rootless Cargo config as well; the runtime
  # .so alone is insufficient for rust-lld's library search.
  if [ -f "$bundled_root/lib/libpq.a" ]; then
    ln -sfn "$(realpath "$bundled_root/lib/libpq.a")" "$LOCAL_PREFIX/lib/libpq.a"
  fi
  echo "PostgreSQL client: $runtime"
}

cache_user_runtime() {
  local cache_dir="${BOTSERVER_INSTALLERS_PATH:-$LOCAL_PREFIX/installers}"
  local component url filename digest partial suffix=""
  case "$(uname -m)" in
    x86_64) ;;
    aarch64) suffix="_arm64" ;;
    *) return 0 ;;
  esac
  mkdir -p "$cache_dir"
  # Use the same pinned release files the BotServer package manager expects.
  local components=(openbao tables)
  if [ -z "$suffix" ]; then components+=(cache drive mc vector_db directory); fi
  for component in "${components[@]}"; do
    read -r url filename digest < <(awk -F '"' -v component="$component" -v suffix="$suffix" '
      /^\[/ { match_section = ($0 == "[components." component "]") }
      match_section && $1 == "url" suffix " = " { url = $2 }
      match_section && $1 == "filename" suffix " = " { filename = $2 }
      match_section && $1 == "sha256" suffix " = " { digest = $2 }
      END { if (url && filename && digest) print url, filename, digest }
    ' "$SCRIPT_DIR/botserver/3rdparty.toml")
    if [[ "$url" != https://* || ! "$filename" =~ ^[A-Za-z0-9._-]+$ || ! "$digest" =~ ^[a-f0-9]{64}$ ]]; then
      echo "Invalid runtime download metadata for $component." >&2
      return 1
    fi
    if [ -f "$cache_dir/$filename" ] && printf '%s  %s\n' "$digest" "$cache_dir/$filename" | sha256sum --check --status; then continue; fi
    partial="$(mktemp "$cache_dir/.download.XXXXXX")"
    if curl -fsSL --proto '=https' --proto-redir '=https' --max-time 300 "$url" -o "$partial" &&
      printf '%s  %s\n' "$digest" "$partial" | sha256sum -c -; then
      mv -f "$partial" "$cache_dir/$filename"
    else
      rm -f "$partial"
      echo "Unable to cache the verified runtime package for $component." >&2
      return 1
    fi
  done
}
# Runtime set first; a missing runtime package (for example incus on a distro
# that needs a third-party repository) must not abort the build toolchain.
if [ "$USER_MODE" -eq 0 ]; then
  bash "$SCRIPT_DIR/DEPENDENCIES.sh" --install || echo "WARNING: runtime dependencies incomplete; verify with ./PROD-DEPENDENCIES.sh --check"
else
  echo "User mode: skipping system-wide runtime installation."
fi
OS=$(grep -oP '(?<=^ID=).+' /etc/os-release 2>/dev/null | tr -d '"' || echo "unknown")
install_debian() { apt-get install -y -qq clang lld build-essential pkg-config libdbus-1-dev libssl-dev libpq-dev cmake git libglib2.0-dev libgtk-3-dev libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libsoup-3.0-dev curl wget file unzip jq protobuf-compiler libprotobuf-dev libsqlite3-dev libfontconfig1-dev libfreetype6-dev libexpat1-dev libonig-dev; }
install_fedora() { dnf install -y -q clang lld gcc gcc-c++ make pkg-config dbus-devel openssl-devel postgresql-devel cmake git glib2-devel gobject-introspection-devel gtk3-devel webkit2gtk3-devel javascriptcoregtk-devel libappindicator-gtk3-devel librsvg2-devel libsoup3-devel curl wget file unzip jq protobuf-compiler protobuf-devel sqlite-devel fontconfig-devel freetype-devel expat-devel oniguruma-devel; }
install_arch() { pacman -Sy --noconfirm clang lld gcc make pkg-config dbus openssl libpq cmake git glib2 gtk3 webkit2gtk4 javascriptcoregtk libappindicator librsvg libsoup curl wget file unzip jq protobuf sqlite fontconfig freetype2 expat oniguruma; }
if [ "$USER_MODE" -eq 0 ]; then
  case $OS in
  ubuntu|debian|linuxmint|pop) install_debian ;;
  fedora|rhel|centos|rocky|almalinux) install_fedora ;;
  arch|manjaro) install_arch ;;
  *) echo "Unsupported OS: $OS"; exit 1 ;;
  esac
fi

install_rust() {
  if command -v cargo &> /dev/null && cargo --version >/dev/null 2>&1; then
    echo "Rust/Cargo already installed: $(cargo --version)"
  else
    echo "Installing Rust via rustup..."
    if command -v rustup >/dev/null 2>&1; then
      rustup default stable
    else
      local profile=default
      if [ "$USER_MODE" = 1 ]; then profile=minimal; fi
      curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile "$profile" --default-toolchain stable
    fi
    . "${CARGO_HOME:-$HOME/.cargo}/env"
    echo "Rust installed: $(cargo --version), $(rustc --version)"
  fi
}


install_lightpanda() {
  local version="1.0.11" platform filename digest bin_dir target tmp
  platform="$(uname -s)-$(uname -m)"
  case "$platform" in
    Linux-x86_64)
      filename="lightpanda-x86_64-linux"
      digest="8734662871929c56651670a4ce382d5a08e8aa701db5cff333fff8296a1ec120"
      ;;
    Linux-aarch64|Linux-arm64)
      filename="lightpanda-aarch64-linux"
      digest="8b0f4797f8a9f90bcfa8e76b7bf05603395df282cd9fd171df0d522a792de43e"
      ;;
    *)
      echo "Lightpanda: skipping unsupported platform $platform"
      return 0
      ;;
  esac
  if [ "$USER_MODE" -eq 1 ]; then
    bin_dir="$LOCAL_PREFIX/bin"
  else
    bin_dir="/usr/local/bin"
  fi
  target="$bin_dir/lightpanda"
  if [ -x "$target" ] && printf '%s  %s\n' "$digest" "$target" | sha256sum --check --status; then
    echo "Lightpanda $version already installed: $target"
    return 0
  fi
  mkdir -p "$bin_dir"
  tmp="$(mktemp -d "${TMPDIR:-/tmp}/lightpanda.XXXXXX")"
  if curl -fsSL --proto '=https' --proto-redir '=https' --max-time 300 \
    "https://github.com/lightpanda-io/browser/releases/download/${version}/${filename}" \
    -o "$tmp/lightpanda" &&
    printf '%s  %s\n' "$digest" "$tmp/lightpanda" | sha256sum -c -; then
    install -m 755 "$tmp/lightpanda" "$target"
  else
    rm -rf -- "$tmp"
    echo "Unable to install verified Lightpanda $version ($filename)." >&2
    return 1
  fi
  rm -rf -- "$tmp"
  echo "Lightpanda $version installed: $target"
}

install_mold() {
  if command -v mold &> /dev/null; then
    echo "mold already installed: $(mold --version)"
  elif [ "$USER_MODE" -eq 1 ]; then
    local mold_root="$LOCAL_PREFIX/mold-2.4.0-x86_64-linux"
    local mold_bin="$LOCAL_PREFIX/bin/mold"
    if [ ! -x "$mold_bin" ]; then
      echo "Installing rootless mold under $LOCAL_PREFIX/bin..."
      mkdir -p "$LOCAL_PREFIX/bin" "$LOCAL_PREFIX/tmp"
      curl -fsSL --proto '=https' --proto-redir '=https' \
        "https://github.com/rui314/mold/releases/download/v2.4.0/mold-2.4.0-x86_64-linux.tar.gz" \
        -o "$LOCAL_PREFIX/tmp/mold.tar.gz"
      tar -xzf "$LOCAL_PREFIX/tmp/mold.tar.gz" -C "$LOCAL_PREFIX/tmp"
      install -m 755 "$LOCAL_PREFIX/tmp/mold-2.4.0-x86_64-linux/bin/mold" "$mold_bin"
      rm -rf "$LOCAL_PREFIX/tmp/mold-2.4.0-x86_64-linux" "$LOCAL_PREFIX/tmp/mold.tar.gz"
    fi
    echo "mold installed: $($mold_bin --version)"
  else
    echo "Installing mold..."
    curl -L "https://github.com/rui314/mold/releases/download/v2.4.0/mold-2.4.0-x86_64-linux.tar.gz" -o /tmp/mold.tar.gz
    tar -xzf /tmp/mold.tar.gz -C /tmp
    cp "/tmp/mold-2.4.0-x86_64-linux/bin/mold" /usr/bin/
    rm -rf /tmp/mold-2.4.0* /tmp/mold.tar.gz
    ldconfig
    echo "mold installed: $(mold --version)"
  fi
}

install_cargo_tools() {
  echo "Installing cargo dev tools..."
  nohup cargo install cargo-audit cargo-machete cargo-tree --quiet > /tmp/cargo_install.log 2>&1 &
  echo "cargo-audit, cargo-machete, cargo-tree installing in background (nohup /tmp/cargo_install.log)"
}

setup_cargo_config() {
  if [ "$USER_MODE" -eq 1 ]; then
    CARGO_DIR="${CARGO_HOME:-$HOME/.cargo}"
  else
    CARGO_DIR="$SCRIPT_DIR/.cargo"
  fi
  # A caller with an external toolchain and explicit flags owns its config.
  # Replacing it changes every build fingerprint and can overwrite user settings.
  if [ "$USER_MODE" = 1 ] && [ "$CARGO_DIR" != "$LOCAL_PREFIX/cargo" ] && [ -n "${RUSTFLAGS:-}" ]; then
    echo "Keeping the caller's Cargo configuration."
    return 0
  fi
  mkdir -p "$CARGO_DIR"
  # Keep the checked-in project defaults aligned with AGENTS.md. Machine-local
  # linker paths belong only in the user Cargo config below.
  mkdir -p "$SCRIPT_DIR/.cargo"
  cat > "$SCRIPT_DIR/.cargo/config.toml" <<'PROJECTCARGO'
[build]
# Shared development default: use all configured build slots on this host.
jobs = 10

[target.x86_64-unknown-linux-gnu]
# Fast debug iteration: line-level debug info and parallel code generation.
rustflags = ["-C", "debuginfo=1", "-C", "codegen-units=256"]

[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "link-arg=/LIBPATH:C:\\pgsql\\pgsql\\lib"]
PROJECTCARGO
  if [ "$USER_MODE" -eq 1 ]; then
    local rust_lld host_linker
    rust_lld="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | awk '/^host:/ {print $2}')/bin/rust-lld"
    [ -x "$rust_lld" ] || { echo "Rust's bundled rust-lld was not found: $rust_lld" >&2; return 1; }
    ln -sfn "$rust_lld" "$LOCAL_PREFIX/bin/ld"
    ln -sfn "$rust_lld" "$LOCAL_PREFIX/bin/ld.lld"
    ln -sfn "$LOCAL_PREFIX/bin/mold" "$LOCAL_PREFIX/bin/ld.mold"
    host_linker="$(command -v gcc || command -v cc)"
    [ -n "$host_linker" ] || { echo "A host C compiler (gcc or cc) is required." >&2; return 1; }
    cat > "$CARGO_DIR/config.toml" <<CARGOCONF
[build]
jobs = 10

[target.x86_64-unknown-linux-gnu]
linker = "$host_linker"
rustflags = ["-C", "link-arg=-B$LOCAL_PREFIX/bin/", "-C", "link-arg=-fuse-ld=mold", "-C", "debuginfo=1", "-C", "codegen-units=256", "-C", "link-arg=-L$LOCAL_PREFIX/lib"]
CARGOCONF
    local native="$LOCAL_PREFIX/native/root/usr" arch
    arch="$(cc -print-multiarch)"
    if [ -f "$native/lib/$arch/pkgconfig/glib-2.0.pc" ]; then
      printf '\n[env]\nPKG_CONFIG_PATH = "%s/lib/%s/pkgconfig:%s/share/pkgconfig"\n' \
        "$native" "$arch" "$native" >> "$CARGO_DIR/config.toml"
    fi
    echo "Created .cargo/config.toml with rootless gcc + mold, 10 jobs, line tables, and 256 codegen units"
  elif [ ! -f "$CARGO_DIR/config.toml" ]; then
    cat > "$CARGO_DIR/config.toml" <<CARGOCONF
[build]
jobs = 10

[target.x86_64-unknown-linux-gnu]
linker = "clang"
rustflags = ["-C", "link-arg=-fuse-ld=/usr/bin/mold", "-C", "debuginfo=1", "-C", "codegen-units=256"]
CARGOCONF
    echo "Created .cargo/config.toml with mold"
  else
    echo ".cargo/config.toml already exists, skipping"
  fi
}

install_rust
if [ "$USER_MODE" -eq 1 ]; then
  if ! command -v cc >/dev/null; then
    echo "A host C compiler (cc) is required for the web build." >&2
    exit 1
  fi
  mkdir -p "$LOCAL_PREFIX/lib"
  install_user_libpq
  if [ "$DESKTOP_CHECK" = 1 ]; then install_desktop_headers; fi
  if [ "$(uname -s)" = Linux ]; then
    cache_user_runtime
  fi
  install_mold
  install_lightpanda
  setup_cargo_config
  echo "Build and run the web services with: ./restart.sh --user"
  exit 0
fi
install_mold
install_lightpanda
install_cargo_tools
setup_cargo_config

echo ""
echo "✅ Dev environment ready:"
echo "   Rust:       $(rustc --version)"
echo "   Linker:     clang + lld + mold"
echo "   Browser:    $(lightpanda version 2>/dev/null || echo 'lightpanda missing')"
echo "   Audit:      cargo-audit, cargo-machete, cargo-tree"
echo "📦 .cargo/config.toml configured"
echo "⚡ Build: cargo build -p botgateway -p botrealtime-role -p botoffice -p botagents -p botinference -p botvibe-control -p botvibe-host -p botmail -p botscheduler -p botintegrationworker -p botui"
