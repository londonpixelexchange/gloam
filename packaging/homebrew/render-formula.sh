#!/usr/bin/env bash
set -euo pipefail

tag=${1:?supply the release tag}
assets=${2:?supply the directory containing the release archives}
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Invalid release tag: $tag" >&2; exit 1; }

checksum() {
  local digest
  digest=$(shasum -a 256 "$assets/gloam-$tag-$1.tar.gz")
  printf '%s' "${digest%% *}"
}

darwin_arm=$(checksum aarch64-apple-darwin)
darwin_intel=$(checksum x86_64-apple-darwin)
linux_arm=$(checksum aarch64-unknown-linux-gnu)
linux_intel=$(checksum x86_64-unknown-linux-gnu)
sed -e "s/@VERSION@/${tag#v}/g" \
    -e "s/@DARWIN_ARM@/$darwin_arm/g" \
    -e "s/@DARWIN_INTEL@/$darwin_intel/g" \
    -e "s/@LINUX_ARM@/$linux_arm/g" \
    -e "s/@LINUX_INTEL@/$linux_intel/g" \
    "$(dirname "$0")/gloam.rb.in"
