#!/bin/bash
# Builds the Rust engine (engine/) for the Xcode configuration and regenerates its uniffi Swift
# bindings into Generated/. A generated file is replaced only when it changed, so an unchanged engine
# recompiles nothing on the Swift side.
#
# The engine is a workspace: the phonelink-engine package links every crate beneath it into one static
# library, and each crate that exports uniffi items has its own bindings (`<crate>.swift`,
# `<crate>FFI.h`). All of them compile into the one PhoneLinkEngine Swift module, and their modulemaps
# are joined into Generated/phonelink_engineFFI.modulemap, the one file the Swift flags name.
# BINDINGS lists the crates; the Xcode project compiles exactly these files, so a crate that starts
# or stops exporting uniffi items fails here until both lists change.
#
# Xcode runs this as the first build phase of the PhoneLinkEngine target with ENGINE_PROFILE set by the
# configuration (Debug: debug, Release: release) and ARCHS by the build: the run destination's
# architecture in Debug, arm64 and x86_64 in Release and archives. It also runs by hand from any
# directory, for this Mac's architecture.
#
# The package's manifest lists only the `lib` crate type, so `cargo test` and `cargo build` do not link a
# static library they do not use; this script asks for one with `cargo rustc --crate-type staticlib`,
# once per architecture (target/app/<rust target>/), and joins them with lipo into
# target/app/universal/<profile>/libphonelink_engine.a, the library the app links. That file is replaced
# only when it changed, so an unchanged engine relinks nothing. The bindgen binary builds in
# target/bindgen. Cargo names a static library without a hash, so a static library built with other
# features in the same target directory would replace the one the app links.
#
# Cargo runs with a clean environment: Xcode exports SDKROOT, MACOSX_DEPLOYMENT_TARGET, CC and friends,
# which would otherwise change the build with Xcode's settings.
set -euo pipefail

gui_dir="$(cd "$(dirname "$0")/.." && pwd)"
engine_dir="$(cd "$gui_dir/../../engine" && pwd)"
profile="${ENGINE_PROFILE:-debug}"
out_dir="$gui_dir/Generated"
BINDINGS=(
    phonelink_engine
    phonelink_core
    phonelink_features
    phonelink_phone_apps
    phonelink_device_status
    phonelink_bluetooth
    phonelink_hotspot
    phonelink_screen_mirroring
    phonelink_clipboard
    phonelink_connected_camera
    phonelink_messaging
    phonelink_remote_control
    phonelink_wallpaper
)

cargo_env=(env -i HOME="$HOME" USER="${USER:-}" PATH="$HOME/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin")
if ! "${cargo_env[@]}" which cargo >/dev/null; then
    echo "error: cargo is not on PATH or in ~/.cargo/bin" >&2
    exit 1
fi

case "$profile" in
    debug | release) ;;
    *)
        echo "error: ENGINE_PROFILE must be debug or release, not '$profile'" >&2
        exit 1
        ;;
esac

slices=()
for arch in ${ARCHS:-$(uname -m)}; do
    case "$arch" in
        arm64) triple=aarch64-apple-darwin ;;
        x86_64) triple=x86_64-apple-darwin ;;
        *)
            echo "error: the engine has no Rust target for the architecture '$arch'" >&2
            exit 1
            ;;
    esac

    cd "$engine_dir"
    if [ "$profile" = release ]; then
        "${cargo_env[@]}" cargo rustc -p phonelink-engine --lib --crate-type staticlib --release --target "$triple" --target-dir target/app
    else
        "${cargo_env[@]}" cargo rustc -p phonelink-engine --lib --crate-type staticlib --target "$triple" --target-dir target/app
    fi
    slices+=("target/app/$triple/$profile/libphonelink_engine.a")
done

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
lib_dir="target/app/universal/$profile"
mkdir -p "$lib_dir"
lipo -create "${slices[@]}" -output "$tmp/libphonelink_engine.a"
if ! cmp -s "$tmp/libphonelink_engine.a" "$lib_dir/libphonelink_engine.a"; then
    cp "$tmp/libphonelink_engine.a" "$lib_dir/libphonelink_engine.a"
fi

# Every slice exports the same uniffi items; the first one's are read.
"${cargo_env[@]}" cargo run --quiet -p phonelink-engine --target-dir target/bindgen --features bindgen-cli --bin uniffi-bindgen -- \
    generate --library "${slices[0]}" --language swift --out-dir "$tmp"

for written in "$tmp"/*.swift; do
    name="$(basename "$written" .swift)"
    if [[ ! " ${BINDINGS[*]} " == *" $name "* ]]; then
        echo "error: uniffi-bindgen wrote bindings for $name, which BINDINGS and the Xcode project do not list" >&2
        exit 1
    fi
done

joined="$tmp/joined.modulemap"
: >"$joined"
mkdir -p "$out_dir"
for name in "${BINDINGS[@]}"; do
    for f in "$name.swift" "${name}FFI.h" "${name}FFI.modulemap"; do
        if [ ! -f "$tmp/$f" ]; then
            echo "error: uniffi-bindgen did not write $f" >&2
            exit 1
        fi
    done
    cat "$tmp/${name}FFI.modulemap" >>"$joined"
    printf '\n' >>"$joined"
    for f in "$name.swift" "${name}FFI.h"; do
        if ! cmp -s "$tmp/$f" "$out_dir/$f"; then
            cp "$tmp/$f" "$out_dir/$f"
        fi
    done
done
if ! cmp -s "$joined" "$out_dir/phonelink_engineFFI.modulemap"; then
    cp "$joined" "$out_dir/phonelink_engineFFI.modulemap"
fi
