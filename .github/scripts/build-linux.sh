#!/bin/sh
set -eu

case "$TARGET" in
  *-unknown-linux-musl)
    apk add --no-cache build-base ffmpeg portaudio python3
    # Dynamic musl linkage lets Gloam load Alpine's PortAudio shared library.
    export RUSTFLAGS="-C target-feature=-crt-static"
    ;;
  armv7-unknown-linux-gnueabihf)
    apt-get update
    apt-get install -y --no-install-recommends gcc libc6-dev ffmpeg libportaudio2 python3
    ;;
  *)
    echo "Unsupported container build target: $TARGET" >&2
    exit 1
    ;;
esac

export CARGO_TARGET_DIR=/tmp/gloam-target
cargo test --locked --target "$TARGET"
cargo build --locked --release --target "$TARGET"
binary="$CARGO_TARGET_DIR/$TARGET/release/gloam"
test "$("$binary" --version)" = "gloam $VERSION"
"$binary" --list-mods | grep -F carrier-rate-b
python3 .github/scripts/smoke-playback.py "$binary" PortAudio
install -m755 "$binary" /output/gloam
