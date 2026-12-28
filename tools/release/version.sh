#!/usr/bin/env bash
# Prints the workspace version from Cargo.toml.
#
#   tools/release/version.sh            the version in the working directory
#   tools/release/version.sh check REV  fails unless it's higher than in REV and unreleased
set -euo pipefail
cd "$(dirname "$0")/../.."

read_version() {
  awk -F'"' '/^\[/ { in_section = ($0 ~ /^\[workspace\.package\]/) }
             in_section && /^version *=/ { print $2 }'
}
fail() { echo "${GITHUB_ACTIONS:+::error file=Cargo.toml::}$1" >&2; exit 1; }

version=$(read_version <Cargo.toml)
# Android, iOS and Windows only accept plain numbers.
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "the version must look like 1.2.3, not '$version'"

if [[ ${1:-} == check ]]; then
  old=$(git show "$2:Cargo.toml" | read_version)
  highest=$(printf '%s\n' "$old" "$version" | sort -V | tail -n 1)
  [[ $version != "$old" && $version == "$highest" ]] ||
    fail "raise the version in Cargo.toml: it's $version, and was already $old"
  tag=$(git ls-remote --tags origin "refs/tags/v$version")
  [[ -z $tag ]] || fail "v$version has already been released; raise the version in Cargo.toml"
fi
echo "$version"
