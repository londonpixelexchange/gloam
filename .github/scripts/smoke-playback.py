"""Exercise FFmpeg decoding and an audio output backend in a pseudo-terminal."""

import os
from pathlib import Path
import pty
import select
import subprocess
import sys
import tempfile
import time
import wave


def expect(master, process, predicate):
    deadline = time.monotonic() + 12
    output = b""
    while time.monotonic() < deadline:
        if select.select([master], [], [], 0.2)[0]:
            try:
                chunk = os.read(master, 65536)
            except OSError:
                if process.poll() is not None:
                    break
                raise
            if not chunk:
                break
            output = (output + chunk)[-65536:]
            if predicate(output):
                return
        if process.poll() is not None:
            break
    raise RuntimeError(f"Unexpected playback output: {output[-500:]!r}")


def smoke_test(binary, backend):
    with tempfile.TemporaryDirectory(prefix="gloam-playback-") as temp:
        directory = Path(temp)
        audio = directory / "smoke.wav"
        with wave.open(str(audio), "wb") as track:
            track.setparams((1, 2, 44100, 0, "NONE", "not compressed"))
            track.writeframes(bytes(44100 * 2 * 20))
        alsa_config = directory / "asound.conf"
        alsa_config.write_text("pcm.!default { type null }\n")
        env = dict(os.environ, ALSA_CONFIG_PATH=str(alsa_config), SDL_AUDIODRIVER="dummy")

        master, slave = pty.openpty()
        try:
            with subprocess.Popen(
                [binary, "--size", "120x10", "--fps", "10", str(audio)],
                stdin=slave, stdout=slave, stderr=slave, env=env,
            ) as process:
                try:
                    expect(master, process, lambda output: b"\xe2\x99\xaa smoke.wav" in output)
                    os.write(master, b"i")
                    marker = f"sound: {backend},".encode()
                    expect(master, process, lambda output: marker in output and b"[playing]" in output)
                    os.write(master, b"q")
                    expect(master, process, lambda output: b"\x1b[?1049l" in output)
                    if process.wait(timeout=4) != 0:
                        raise RuntimeError(f"Gloam exited with status {process.returncode}")
                finally:
                    if process.poll() is None:
                        process.kill()
        finally:
            os.close(slave)
            os.close(master)

    print(f"Verified FFmpeg decoding and {backend} playback")


if __name__ == "__main__":
    smoke_test(*sys.argv[1:])
