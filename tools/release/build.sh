#!/usr/bin/env bash
# Builds one platform's release file into target/dist.
#
#   tools/release/build.sh linux|windows|macos|android|ios
#
# Each desktop platform has to be built on that platform (Windows from Git Bash), iOS on a Mac,
# and Android anywhere that has the Android SDK and NDK. Needs jq. Run `npm ci` first.
#
# Android files are signed with the key in ANDROID_KEYSTORE_BASE64 (a PKCS #12 or JKS keystore)
# and ANDROID_KEYSTORE_PASSWORD. Without them a throwaway key is used, unless RELEASE=true.
set -euo pipefail
cd "$(dirname "$0")/../.."

platform=${1:-}
version=$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[0].version')
version=${version%$'\r'} # jq ends lines the Windows way there
dist=$PWD/target/dist
gen=src-tauri/gen
temp=$(mktemp -d)
trap 'rm -rf "${temp:?}"' EXIT
mkdir -p "$dist"

# The mobile builds don't read the version from Cargo.toml by themselves.
config="{\"version\":\"$version\"}"

tauri() { npx --no-install tauri "$@"; }

# Fails unless a finished mobile package has the right version: check_version ACTUAL
check_version() {
  [[ $1 == "$version" ]] || { echo "the package has version '$1', not $version" >&2; exit 1; }
}

# Packs a desktop program with its settings and scenarios: pack NAME PROGRAM
pack() {
  local name=chess-trainer-v$version-$1 program=$2
  local folder=$temp/$name
  mkdir "$folder"
  cp -R "$program" LICENSE tools/release/settings.toml scenarios "$folder/"
  if [[ $platform == windows ]]; then
    # Windows' own tar can write zip files; the one in Git Bash can't.
    (cd "$temp" && "$(cygpath "$SYSTEMROOT")/System32/tar.exe" -a -cf "$name.zip" "$name")
    mv "$temp/$name.zip" "$dist/"
  else
    tar -C "$temp" -czf "$dist/$name.tar.gz" "$name"
  fi
}

# Creates the native project if needed, with the app's icon instead of Tauri's.
prepare_mobile() {
  local os=$1 project=$2
  [[ -d $gen/$project ]] || tauri "$os" init --ci --config "$config"
  # Tauri finds the native projects relative to this directory, so it has to be in src-tauri.
  tauri icon src-tauri/icon.svg --output src-tauri/icons-mobile
}

# Signs an APK: sign_apk UNSIGNED SIGNED
sign_apk() {
  local tools key=$temp/key.p12
  # The highest stable version.
  tools=$(printf '%s\n' "$ANDROID_HOME"/build-tools/* | grep -E '/[0-9.]+$' | sort -V | tail -n 1)
  if [[ -n ${ANDROID_KEYSTORE_BASE64:-} ]]; then
    base64 --decode <<<"$ANDROID_KEYSTORE_BASE64" >"$key"
  elif [[ ${RELEASE:-} == true ]]; then
    echo "no Android signing key; see tools/release/README.md" >&2
    exit 1
  else
    echo "signing with a throwaway key: a release can't update this APK" >&2
    export ANDROID_KEYSTORE_PASSWORD=throwaway
    keytool -genkeypair -keystore "$key" -storetype PKCS12 -storepass "$ANDROID_KEYSTORE_PASSWORD" \
      -alias throwaway -keyalg RSA -keysize 2048 -validity 30 -dname CN=throwaway
  fi
  # Signing also writes an .idsig file next to its output, which isn't needed.
  "$tools/apksigner" sign --ks "$key" --ks-pass env:ANDROID_KEYSTORE_PASSWORD \
    --out "$temp/signed.apk" "$1"
  "$tools/apksigner" verify "$temp/signed.apk"
  check_version "$("$tools/aapt2" dump badging "$temp/signed.apk" |
    sed -n "s/^package:.* versionName='\([^']*\)'.*/\1/p")"
  mv "$temp/signed.apk" "$2"
}

case $platform in
  linux)
    tauri build --no-bundle --config "$config" -- --locked
    pack "linux-$(uname -m)" target/release/chess-trainer
    ;;
  windows)
    tauri build --no-bundle --config "$config" -- --locked
    pack windows-x86_64 target/release/chess-trainer.exe
    ;;
  macos)
    rustup target add aarch64-apple-darwin x86_64-apple-darwin
    tauri build --target universal-apple-darwin --bundles app --config "$config" -- --locked
    pack macos-universal "target/universal-apple-darwin/release/bundle/macos/Chess Trainer.app"
    ;;
  android)
    export NDK_HOME=${NDK_HOME:-${ANDROID_NDK_HOME:?set this to the NDK directory}}
    prepare_mobile android android
    tauri android build --ci --apk --target aarch64 armv7 x86_64 --config "$config" -- --locked
    sign_apk "$gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk" \
      "$dist/chess-trainer-v$version-android.apk"
    ;;
  ios)
    prepare_mobile ios apple
    tauri ios build --ci --no-sign --target aarch64 --config "$config" -- --locked
    unzip -q "$gen"/apple/build/arm64/*.ipa -d "$temp/ipa"
    check_version "$(plutil -extract CFBundleShortVersionString raw "$temp"/ipa/Payload/*.app/Info.plist)"
    cp "$gen"/apple/build/arm64/*.ipa "$dist/chess-trainer-v$version-ios-unsigned.ipa"
    ;;
  *)
    sed -n '2,/^set /{/^set /d;s/^# \{0,1\}//;p;}' "$0"
    exit 2
    ;;
esac
ls -l "$dist"
