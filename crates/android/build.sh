#!/usr/bin/env bash
# Builds mishrip as an app for Android phones.
#
#   crates/android/build.sh           for phones
#   crates/android/build.sh x86_64    for the emulator on a PC, open to a look into its files
#
# It needs Rust, a JDK and the Android SDK with its NDK, and says so if one of them is missing.
# The app is signed with the key in MISHRIP_KEYSTORE. Without one it gets the debug key that
# Android Studio uses as well, which this makes if there is none yet.
set -euo pipefail

cd "$(dirname "$0")/../.."
package=crates/android

fail() {
    echo "$1" >&2
    exit 1
}

# The last one in the order of versions.
newest() {
    printf '%s\n' "$@" | sort --version-sort | tail -n 1
}

case "${1:-arm64}" in
    arm64) processor=arm64-v8a triple=aarch64-linux-android name=mishrip options=() ;;
    x86_64) processor=x86_64 triple=x86_64-linux-android name=mishrip-x86_64 options=(--debug-mode) ;;
    *) fail "usage: $0 [arm64|x86_64]" ;;
esac

# What is needed
command -v cargo > /dev/null || fail "Install Rust first, see https://rustup.rs."
[[ -d "$(rustc --print target-libdir --target "$triple")" ]] ||
    fail "Rust cannot build for Android yet: run 'rustup target add $triple'."
for tool in java jar keytool; do
    command -v "$tool" > /dev/null || fail "Install a JDK, version 17 or later: '$tool' is missing."
done
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
[[ -d "$sdk" ]] ||
    fail "There is no Android SDK in $sdk: install Android Studio, or set ANDROID_HOME to where it is."
ndk=$(newest "$sdk"/ndk/*)
compilers=$(newest "$ndk"/toolchains/llvm/prebuilt/*/bin)
[[ -d "$compilers" ]] ||
    fail "The Android SDK has no NDK: install 'NDK (Side by side)' in the SDK Manager of Android Studio."
tools=$(newest "$sdk"/build-tools/*)
[[ -x "$tools/aapt2" ]] ||
    fail "The Android SDK has no build tools: install 'Android SDK Build-Tools' in the SDK Manager of Android Studio."
platform=$(newest "$sdk"/platforms/android-*)
[[ -f "$platform/android.jar" ]] ||
    fail "The Android SDK has no platform: install 'Android SDK Platform 35' in the SDK Manager of Android Studio."
[[ -z "${MISHRIP_KEYSTORE:-}" || -f "$MISHRIP_KEYSTORE" ]] ||
    fail "There is no key in $MISHRIP_KEYSTORE, which MISHRIP_KEYSTORE names."

manifest() {
    sed -n "s/.*android:$1=\"\([^\"]*\)\".*/\1/p" "$package/AndroidManifest.xml"
}
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
IFS=. read -r major minor patch <<< "$version"

# The game itself. New phones load memory in pages of 16 KB, and libraries have to fit that.
compiler=$compilers/${triple}$(manifest minSdkVersion)-clang
environment=${triple//-/_}
export "CC_$environment=$compiler" "AR_$environment=$compilers/llvm-ar"
export "CARGO_TARGET_${environment^^}_LINKER=$compiler"
cargo rustc --release --package mishrip-android --lib --target "$triple" -- \
    -C strip=symbols -C link-arg=-Wl,-z,max-page-size=16384

# The package around it
target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
out=$target/android
work=$out/$processor
mkdir -p "$work/lib/$processor"
cp "$target/$triple/release/libmishrip_android.so" "$work/lib/$processor/"
"$tools/aapt2" compile --dir "$package/res" -o "$work/resources.zip"
"$tools/aapt2" link -I "$platform/android.jar" --manifest "$package/AndroidManifest.xml" \
    --version-name "$version" --version-code $((10000 * major + 100 * minor + patch)) \
    "${options[@]}" -o "$work/unaligned.apk" "$work/resources.zip"
# Not compressed, so that Android can use the library right where it is.
jar --update --no-compress --no-manifest --file "$work/unaligned.apk" -C "$work" "lib/$processor"
"$tools/zipalign" -f -P 16 4 "$work/unaligned.apk" "$work/unsigned.apk"

if [[ -n "${MISHRIP_KEYSTORE:-}" ]]; then
    key=(--ks "$MISHRIP_KEYSTORE")
else
    keys=${ANDROID_USER_HOME:-$HOME/.android}
    key=(--ks "$keys/debug.keystore" --ks-pass pass:android --ks-key-alias androiddebugkey)
    if [[ ! -f "$keys/debug.keystore" ]]; then
        mkdir -p "$keys"
        keytool -genkeypair -keystore "$keys/debug.keystore" -alias androiddebugkey \
            -storepass android -keypass android -keyalg RSA -keysize 2048 -validity 10950 \
            -dname "CN=Android Debug,O=Android,C=US"
    fi
fi
"$tools/apksigner" sign "${key[@]}" --v4-signing-enabled false --out "$out/$name.apk" "$work/unsigned.apk"

echo "$out/$name.apk ($(du --apparent-size --block-size=MB "$out/$name.apk" | cut -f 1))"
