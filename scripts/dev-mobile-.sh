#!/usr/bin/env bash
# Prepare BotApp for Android on Linux without changing the generated Gradle project.
set -euo pipefail
umask 077

usage() {
    cat <<'HELP'
Usage: scripts/dev-mobile-.sh [--doctor] [--check] [--emulator]
  No flags     Install missing SDK/NDK packages and both Android Rust targets.
  --doctor     Show prerequisites, free space and KVM access without installing.
  --check      Prepare and check BotApp for arm64 and x86_64, one at a time.
  --emulator   Prepare and start a headless API 35 x86_64 device. By itself
               this skips the NDK and Rust. Combine with --check to do both.

Needs Linux x86_64, Java 17+, curl/unzip for first setup, and rustup + Cargo
for compilation. Review any SDK license prompts interactively. The emulator
does not build or install an APK. Use GB_ANDROID_PORT (even, default 5554)
and GB_ANDROID_BOOT_TIMEOUT (seconds, default 600) to tune startup.
HELP
}

fail() { echo "Android setup failed. $*" >&2; exit 1; }
doctor=0 check=0 emulator=0
for arg in "$@"; do
    case "$arg" in
        --doctor) doctor=1 ;;
        --check) check=1 ;;
        --emulator) emulator=1 ;;
        -h|--help) usage; exit 0 ;;
        *) usage >&2; exit 2 ;;
    esac
done

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
prefix=$(realpath -m "${GB_LOCAL_PREFIX:-$root/.local}")
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
if [[ -z "$sdk" && -d "$HOME/Android/Sdk" ]]; then sdk="$HOME/Android/Sdk"; fi
sdk=$(realpath -m "${sdk:-$prefix/android/sdk}")
export ANDROID_HOME="$sdk" ANDROID_SDK_ROOT="$sdk"
export ANDROID_USER_HOME="${ANDROID_USER_HOME:-$prefix/android/user}"
export ANDROID_AVD_HOME="$prefix/android/avd"
if [[ -n "${JAVA_HOME:-}" ]]; then export PATH="$JAVA_HOME/bin:$PATH"; fi
if [[ -x "$prefix/cargo/bin/rustup" ]] && ! command -v rustup >/dev/null; then
    export RUSTUP_HOME="${RUSTUP_HOME:-$prefix/rustup}" CARGO_HOME="${CARGO_HOME:-$prefix/cargo}"
    export PATH="$CARGO_HOME/bin:$prefix/bin:$PATH"
fi

# Match the Gradle compileSdk, and the NDK and Clang API in mobile-android-check.
api=$(awk '$1 == "compileSdk" {print $3; exit}' botapp/gen/android/app/build.gradle.kts)
[[ "$api" =~ ^[0-9]+$ ]] || fail "Cannot read compileSdk from BotApp."
ndk_version=26.3.11579264
ndk=$(realpath -m "${NDK_HOME:-${ANDROID_NDK_HOME:-$sdk/ndk/$ndk_version}}")
toolchain="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
targets=(aarch64-linux-android x86_64-linux-android)
image='system-images;android-35;default;x86_64'
image_dir=${image//;//}
avd=gb-api35-x86_64
port=${GB_ANDROID_PORT:-5554}
boot_timeout=${GB_ANDROID_BOOT_TIMEOUT:-600}
if ((emulator)); then
    [[ "$port" =~ ^5[0-9]{3}$ ]] && ((port >= 5554 && port <= 5682 && port % 2 == 0)) ||
        fail "GB_ANDROID_PORT must be an even port from 5554 through 5682."
    [[ "$boot_timeout" =~ ^[1-9][0-9]{0,5}$ ]] || fail "Invalid GB_ANDROID_BOOT_TIMEOUT."
fi

tools="$sdk/cmdline-tools/latest/bin"
if [[ ! -x "$tools/sdkmanager" ]]; then
    for manager in "$sdk"/cmdline-tools/*/bin/sdkmanager "$(command -v sdkmanager || :)"; do
        if [[ -x "$manager" ]]; then tools=$(dirname "$(realpath "$manager")"); break; fi
    done
fi
java_version=$(java -version 2>&1 | awk -F'"' '/version "/ {split($2,v,"."); print v[1]}' || :)
accel=off
if [[ -r /dev/kvm && -w /dev/kvm ]]; then accel=on; fi

# Group estimated extra space by filesystem, including when SDK and targets share one.
declare -A need=() paths=()
reserve() {
    local path device
    path=$(realpath -m "$1")
    while [[ ! -e "$path" ]]; do path=$(dirname "$path"); done
    device=$(stat -c %d "$path")
    paths[$device]="$path"
    need[$device]=$(( ${need[$device]:-0} + $2 ))
}

packages=()
package() {
    if [[ ! -f "$sdk/$2" ]]; then packages+=("$1"); reserve "$sdk" "$3"; fi
}
reserve "$sdk" 128
[[ -x "$tools/sdkmanager" ]] || reserve "$sdk" 512
package platform-tools platform-tools/adb 64
if ((check || !emulator)); then
    package "platforms;android-$api" "platforms/android-$api/android.jar" 512
    package "build-tools;$api.0.0" "build-tools/$api.0.0/aapt2" 256
    if [[ ! -x "$toolchain/llvm-ar" ]]; then
        [[ "$ndk" == "$sdk/ndk/$ndk_version" ]] || fail "Check NDK_HOME or ANDROID_NDK_HOME."
        package "ndk;$ndk_version" "ndk/$ndk_version/source.properties" 4096
    fi
    reserve "${RUSTUP_HOME:-$HOME/.rustup}" 256
    if ((check)); then reserve "${CARGO_TARGET_DIR:-$root/target}" 3072; fi
fi
if ((emulator)); then
    package emulator emulator/emulator 1024
    package "$image" "$image_dir/system.img" 4096
    reserve "$ANDROID_AVD_HOME" 2048
fi

echo "Host $(uname -sm), Java ${java_version:-missing}, KVM access $accel"
echo "SDK $sdk, compileSdk $api, NDK $ndk"
echo "Missing packages: ${packages[*]:-none}"
low=0
for device in "${!need[@]}"; do
    free=$(df -Pm "${paths[$device]}" | awk 'NR==2 {print $4}')
    echo "${paths[$device]} has $free MiB free, estimated extra space ${need[$device]} MiB."
    if ((free < need[$device])); then low=1; fi
done
if ((doctor)); then
    for cmd in curl unzip sha256sum rustup cargo; do
        echo "$cmd $(command -v "$cmd" || echo missing)"
    done
    if [[ -x "$tools/sdkmanager" ]]; then echo "sdkmanager $tools/sdkmanager"; else echo "sdkmanager missing"; fi
    if ((low)); then echo "Warning: estimated extra space exceeds available storage."; fi
    exit 0
fi
[[ "$(uname -sm)" == "Linux x86_64" ]] || fail "Use a Linux x86_64 host."
[[ "$java_version" =~ ^[0-9]+$ && "$java_version" -ge 17 ]] || fail "Set JAVA_HOME to Java 17 or later."
((!low)) || fail "Free space or use a larger volume for GB_LOCAL_PREFIX, ANDROID_HOME or CARGO_TARGET_DIR."
if ((check || !emulator)); then
    command -v rustup >/dev/null && command -v cargo >/dev/null ||
        fail "Install Rust with rustup or run ./DEV-DEPENDENCIES.sh --user."
fi
if ((check)) && pgrep -x 'cargo|rustc' >/dev/null; then fail "Wait for the active Rust build to finish."; fi

install_tools() (
    local zip=commandlinetools-linux-13114758_latest.zip
    local digest=7ec965280a073311c339e571cd5de778b9975026cfcbe79f2b1cdcb1e15317ee
    local stage
    [[ ! -e "$sdk/cmdline-tools/latest" ]] || fail "Check the existing cmdline-tools/latest installation."
    mkdir -p "$sdk/cmdline-tools"
    stage=$(mktemp -d "$sdk/cmdline-tools/.gb-XXXXXX")
    trap 'rm -rf -- "$stage"' EXIT
    curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 --max-time 600 \
        "https://dl.google.com/android/repository/$zip" -o "$stage/tools.zip"
    printf '%s  %s\n' "$digest" "$stage/tools.zip" | sha256sum -c -
    unzip -q "$stage/tools.zip" -d "$stage"
    mv -T "$stage/cmdline-tools" "$sdk/cmdline-tools/latest"
)
mkdir -p "$ANDROID_USER_HOME"
if [[ ! -x "$tools/sdkmanager" ]]; then install_tools; fi
if ((${#packages[@]})); then
    "$tools/sdkmanager" --sdk_root="$sdk" --install "${packages[@]}"
fi
adb="$sdk/platform-tools/adb"
[[ -x "$adb" ]] || fail "Missing adb. Check the SDK installation and license prompts."

if ((check || !emulator)); then
    [[ -f "$sdk/platforms/android-$api/android.jar" && -x "$sdk/build-tools/$api.0.0/aapt2" ]] ||
        fail "Android platform or build tools missing. Check the SDK license prompts."
    export NDK_HOME="$ndk" ANDROID_NDK_HOME="$ndk"
    for target in "${targets[@]}"; do
        clang="$toolchain/${target}34-clang"
        [[ -x "$clang" && -x "$toolchain/llvm-ar" ]] || fail "Missing NDK tools for $target."
        key=${target//-/_}
        export "CC_$key=$clang" "AR_$key=$toolchain/llvm-ar" "CARGO_TARGET_${key^^}_LINKER=$clang"
    done
    rustup target add "${targets[@]}"
    echo 'Android build tools and Rust targets are ready.'
fi
if ((check)); then
    for target in "${targets[@]}"; do
        log=$(mktemp "/tmp/gb-$target-XXXXXX.log")
        echo "Checking $target. Log $log"
        CARGO_BUILD_JOBS=1 cargo check --locked -p botapp --no-default-features \
            --features mobile,thin-client,custom-protocol --target "$target" >"$log" 2>&1 &
        pid=$!
        if ! wait "$pid"; then tail -n 80 "$log" >&2; fail "Check failed for $target."; fi
        tail -n 1 "$log"
    done
fi
if ((!emulator)); then exit 0; fi

binary="$sdk/emulator/emulator"
[[ -x "$binary" && -x "$tools/avdmanager" ]] || fail "Missing emulator or avdmanager."
[[ -f "$sdk/$image_dir/system.img" ]] || fail "Missing system image. Check the SDK license prompts."
serial="emulator-$port"
devices=$(timeout 15 "$adb" devices)
if grep -q "^$serial[[:space:]]" <<<"$devices"; then fail "$serial is in use. Choose another GB_ANDROID_PORT."; fi
mkdir -p "$ANDROID_AVD_HOME"
if [[ ! -f "$ANDROID_AVD_HOME/$avd.ini" ]]; then
    [[ ! -e "$ANDROID_AVD_HOME/$avd.avd" ]] || fail "Existing AVD directory has no matching .ini file."
    "$tools/avdmanager" create avd -n "$avd" -k "$image" -p "$ANDROID_AVD_HOME/$avd.avd" <<<no
fi
if [[ "$accel" == off ]] || ! "$binary" -accel-check >/dev/null 2>&1; then
    accel=off
    export ANDROID_I_WANT_MY_TCG=yes
    echo 'No usable KVM. Software emulation can be very slow and may time out.' >&2
fi
log=$(mktemp /tmp/gb-emulator-XXXXXX.log)
echo "Starting $serial. Log $log"
nohup "$binary" -avd "$avd" -port "$port" -no-window -no-snapshot -no-audio \
    -no-boot-anim -gpu software -accel "$accel" >"$log" 2>&1 </dev/null &
pid=$!
trap 'kill "$pid" 2>/dev/null || :' EXIT
deadline=$((SECONDS + boot_timeout))
while ((SECONDS < deadline)); do
    kill -0 "$pid" 2>/dev/null || fail "Emulator exited. See $log."
    booted=$(timeout 5 "$adb" -s "$serial" shell getprop sys.boot_completed 2>/dev/null || :)
    if [[ "${booted//$'\r'/}" == 1 ]]; then
        trap - EXIT
        echo "$serial booted. To stop it, run \"$adb\" -s $serial emu kill"
        exit 0
    fi
    sleep 2
done
fail "$serial did not boot in $boot_timeout seconds. See $log."
