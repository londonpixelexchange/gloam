<h1><img src="docs/media/gloam-logo.png" alt="Gloam" width="340"></h1>

Gloam plays internet radio and local audio in the terminal. Its procedural shader visualiser reacts to the music in real time and is configurable.

![Gloam’s Orb preset reacting to audio](docs/media/orb.webp)

> [!TIP]
> Need a terminal that supports 24-bit Truecolor? Try [Moth](https://getmoth.dev/).

## Install

### macOS and Linux with Homebrew

On macOS 13 or later, or on 64-bit glibc Linux with Homebrew already installed:

```sh
brew install londonpixelexchange/tap/gloam
gloam --version
```

To upgrade an existing installation:

```sh
brew update
brew upgrade londonpixelexchange/tap/gloam
```

### Precompiled binaries

Download the matching `.tar.gz` from the [releases page](https://github.com/londonpixelexchange/gloam/releases). Available archives vary by release. On Debian-based ARM systems, `dpkg --print-architecture` reports `armhf` for a 32-bit installation and `arm64` for a 64-bit one.

| System | Architecture | Archive suffix before `.tar.gz` |
| --- | --- | --- |
| macOS 13 or later | Apple Silicon | `aarch64-apple-darwin` |
| macOS 13 or later | Intel | `x86_64-apple-darwin` |
| Debian, Ubuntu, Fedora and other Linux systems with glibc 2.35 or later | 64-bit ARM | `aarch64-unknown-linux-gnu` |
| Debian, Ubuntu, Fedora and other Linux systems with glibc 2.35 or later | 64-bit Intel or AMD | `x86_64-unknown-linux-gnu` |
| Alpine Linux 3.22 or later | 64-bit ARM | `aarch64-unknown-linux-musl` |
| Alpine Linux 3.22 or later | 64-bit Intel or AMD | `x86_64-unknown-linux-musl` |
| 32-bit Debian 12 or later or Raspberry Pi OS based on it | ARMv7 (`armhf`) | `armv7-unknown-linux-gnueabihf` |

Open a terminal in the download directory, then extract the archive and install the executable. Here is an example for x86-64 Linux. Substitute the name of the archive you downloaded.

```sh
archive=gloam-v1.3.0-x86_64-unknown-linux-gnu.tar.gz
tar -xzf "$archive"
mkdir -p "$HOME/.local/bin"
install -m 755 "${archive%.tar.gz}/gloam" "$HOME/.local/bin/gloam"
"$HOME/.local/bin/gloam" --version
```

If `~/.local/bin` is on your `PATH`, run `gloam` from any directory. Otherwise, run `~/.local/bin/gloam` directly.

## Play something

```sh
gloam 'https://ice1.somafm.com/groovesalad-128-mp3'
gloam 'https://somafm.com/groovesalad.pls'
gloam 'A track.flac' 'Another track.mp3'
gloam stations.m3u
```

Gloam plays Icecast, SHOUTcast and HLS streams, and local audio files that FFmpeg can decode. Local PLS and M3U playlists add their entries to the playback queue. A remote PLS or M3U link uses the first entry. HLS playlists play as a single stream.

Press `n` or `b` to move through the queue. Local tracks advance automatically. Gloam retries a stream if it disconnects. Press `?` for keyboard help, `s` for current settings, or `q` to quit.

## Presets

A preset stores the shader, palette, audio reaction, custom mappings and visual settings. Load a bundled preset by name.

```sh
gloam --preset orb song.flac
```

![Orb, Stripe-a-delic, Magma, Ultrasphere, Ionosphere and Wormhole in sequence](docs/media/preset-switching.webp)

Both animations combine direct shader renders from a live Gloam session with the title bar captured from Moth’s Underwood Static window.

| Name | Look |
| --- | --- |
| [`afterglow`](presets/afterglow.json) | Amber ribbons that slide with the bass |
| [`blacklight`](presets/blacklight.json) | Violet and pink folds that bend on bass hits |
| [`ionosphere`](presets/ionosphere.json) | Blue and green curtains that bunch up on bass hits and ripple with the mids |
| [`magma`](presets/magma.json) | Aurora Curtain with the Slate palette and bass-driven rotation |
| [`orb`](presets/orb.json) | A slow sphere with the Mist palette and bands that swing on bass hits |
| [`squash-sphere`](presets/squash-sphere.json) | A fast, colour-cycling sphere whose bands bunch up on bass hits |
| [`stripe-a-delic`](presets/stripe-a-delic.json) | Sodium Fog stripes that swing on bass hits |
| [`ultrasphere`](presets/ultrasphere.json) | A slow cyan and magenta sphere that bends inward on bass hits |
| [`wormhole`](presets/wormhole.json) | A faster, more reactive take on the default shader with the Powder palette held |

### Save and load during playback

1. Press `w` to save. Enter a new filename such as `my-preset.json`, then press Enter.
2. Press `l` to load. Enter a bundled name such as `orb` or the path to a saved preset, then press Enter. Audio keeps playing while the visual settings change.

Relative paths resolve from the directory where Gloam was started. Use `./orb` to load a local file called `orb`. The prompts accept spaces and a leading `~/`. Press Ctrl+G to cancel. Saving requires a new filename so existing presets are protected.

Use `--save-preset FILE` to save the final settings when Gloam exits. Command-line options override the corresponding settings in a preset. Additional `--mod` flags are appended to its mappings.

```sh
gloam song.flac --preset my-preset.json --hue 60 --save-preset warm.json
```

## Shape the visualiser

### Shaders and palettes

| Shader | Appearance |
| --- | --- |
| `default` | The original LPX pattern with cycling palettes |
| `sphere` | Chromatic bands moving inside a steady circular outline |
| `sodium-fog` | Soft, warped ribbons |
| `aurora-curtain` | Rippling curtains with a radial fade |
| `violet-glass` | Saturated folds with a slow reverse motion |

Use `--shader sphere` to choose a shader at startup or `g` and `G` to cycle through shaders while listening. A shader change restarts its animation and restores its starting palette. The four Shader Lab shaders start with the Powder palette held unless the preset or command line specifies otherwise. Use `p` and `P` to change palettes, or `h` to toggle automatic palette changes.

```sh
gloam song.flac --shader sphere --palette ember --hold
```

### Audio reaction

Use `r` and `R` to increase or decrease the reaction strength. The startup option `--react` accepts a number from 0 to 10 or one of these levels, in order of strength: `off`, `subtle`, `gentle`, `normal`, `lively`, `strong`, `wild`, `extreme`, `unhinged`. Use `--react off` for the shader's original motion.

By default, Gloam uses every audio band. Use `--react-band` to choose `bass`, `mids` or `treble`, or press `a` and `A` to switch bands during playback. Use `--react-effect` or press `e` and `E` to choose what the sound changes.

| Effect | What changes |
| --- | --- |
| `all` | The shader's built-in reaction |
| `zoom` | The scale of the image |
| `colour` | Bass boosts red, mids boost green and treble boosts blue |
| `speed` | Animation speed |
| `phase` | The position of the bands |
| `warp` | How much the bands bend |
| `band-frequency` | The spacing between bands |

```sh
gloam song.flac --react wild --react-effect band-frequency --react-band bass
```

### Custom audio mappings

On Shader Lab shaders, custom mappings replace the built-in reaction. Each mapping takes the form `PARAM=SOURCE:DEPTH`. The source can be `all`, `bass`, `mids`, `treble`, `bass-hit`, `mids-hit`, `treble-hit` or `beat`. Depth is a signed change in the parameter's own units. Multiple mappings for the same parameter add together within its supported range.

```sh
gloam song.flac --shader sphere \
  --mod angle=bass:65 \
  --mod twist=mids:1.4 \
  --mod curvature=beat:0.2
```

Bass rotates the bands, mids twist the image and beats pulse the lighting. Run `gloam --list-mods` for the complete list of parameters and ranges. Supplying `--mod` without choosing a shader starts Gloam on Sphere.

Press `u` on a Shader Lab shader to open the mapping editor. It shows the current mappings, their base values and their live input levels.

| Editor key | Action |
| --- | --- |
| `j` / `k` or Down / Up | Select the next or previous mapping |
| `p` / `P` | Change the selected parameter |
| `a` / `A` | Change the audio source |
| Right / Left or `]` / `[` | Increase or decrease the base value |
| `0` | Restore the parameter's base value |
| `+` / `-` | Increase or decrease the mapping depth |
| `r` / `R` | Increase or decrease overall reaction strength |
| Enter | Edit the complete mapping |
| `n` / `d` | Add a mapping or delete the selected one |
| `w` / `l` | Save or load a preset |
| `q`, `x` or `u` | Close the editor |

In a mapping text field, Enter applies the edit, Ctrl+U clears the field and Ctrl+G cancels. With custom mappings active and the editor closed, `a` and `A` change the source of the last selected mapping.

## Display and sound

| Option | Purpose |
| --- | --- |
| `--fps 15` | Cap the frame rate at 15 FPS. The default is 30 FPS |
| `--size 80x24` | Fix the visualiser size in terminal columns and rows |
| `--full`, `--mini [C]`, `--chunky` | Choose a cell layout. `--mini` optionally takes a drawing character |
| `--num` | Show each cell's position in the colour cycle as a number from 0 to 99 |
| `--256` or `--nocolour` | Use 256 colours or plain ASCII |
| `--speed 0.5` | Run the animation at half speed |
| `--hue 60` | Rotate the colours by 60 degrees |
| `--brightness 80` | Set brightness to 80%. Supported range is 20–200% |
| `--colour 1.2` | Adjust colour richness. Supported range is 0–1.5 |
| `--white 0.5` | Set the amount of white in clipped highlights, from 0 to 1 |
| `--volume 60` | Set audio volume to 60%. Supported range is 0–200% |
| `--no-sound` | Keep the audio-reactive picture and mute audio output |
| `--ahead 180` | Run the picture 180 ms ahead of the audio. The default is 130 ms |
| `--latency MS` | Override the estimated audio output latency |
| `--settings` | Open the settings panel at startup |
| `--no-now-playing` | Hide the track title at startup |

### Edges and background

A vignette fades the picture into the terminal background. Sphere and Aurora Curtain start with a radial vignette. Use `--vignette` for a width of 0.45, `--vignette=0.7` for a wider fade, or `--vignette=0` to turn it off. Press `v` to toggle it and `(` or `)` to adjust the width while playing.

Gloam detects the terminal's background when the terminal supports the OSC 11 query. If no colour is reported, the fade uses black. Set an exact match with `--background '#1e2030'`.

### Playback and rendering problems

- **FFmpeg missing.** Gloam uses `ffmpeg` from your `PATH` to decode audio.
- **Silence.** Check that the source is playing and the status line does not show `muted`. Press `i` to see the audio output and estimated latency. Standalone builds can use PortAudio or an available player such as ffplay.
- **Picture late or early.** Press `}` to move the picture ahead or `{` to move it back, in 10 ms steps.
- **Slow redraws or flicker.** Try `--fps 15`. Gloam uses synchronised terminal updates where supported. Try `--no-sync` if your terminal has trouble rendering those updates.
- **Unexpected edge colour.** Set `--background` explicitly or turn the vignette off with `v`.

## Keyboard reference

These shortcuts apply in the main visualiser.

| Key | Action |
| --- | --- |
| `n` / `b` | Next or previous source |
| Up / Down or `0` / `9` | Increase or decrease volume |
| `m` | Toggle mute |
| `{` / `}` | Move the picture back or ahead by 10 ms |
| `g` / `G` | Next or previous shader |
| `p` / `P` | Next or previous palette |
| `h` | Toggle palette hold |
| `r` / `R` | Increase or decrease reaction strength |
| `a` / `A` | Next or previous reaction band or mapping source |
| `e` / `E` | Next or previous reaction effect |
| `u` | Open the mapping editor |
| `w` / `l` | Save or load a preset |
| `v` | Toggle the vignette |
| `(` / `)` | Narrow or widen the vignette |
| `+` / `-` | Rotate the hue forward or back |
| `[` / `]` | Decrease or increase brightness |
| `<` / `>` or `,` / `.` | Slow down or speed up the animation |
| `i` | Show audio output information |
| `t` | Toggle now playing |
| `?` / `s` | Open Help or Settings |
| `q` | Quit Gloam |

In Help and Settings, press Right, Space or `f` for the next page, or Left or `b` for the previous page. Press `q` or `x` to return to the visualiser. Audio continues while these panels are open.

## Licence

[MIT](LICENSE).
