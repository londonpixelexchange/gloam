![gif](gif.gif)

# gloam

An internet radio and music player for the terminal, with a visualiser based on the animated background of [lpx.org.uk](https://lpx.org.uk).

It plays internet radio (Icecast, SHOUTcast and HLS streams, `.pls` and `.m3u` links) and any local audio file ffmpeg can read, and draws a shader in the terminal that reacts to the sound.

## Quick start

### Homebrew (macOS or Linux)

```sh
brew install londonpixelexchange/tap/gloam
gloam https://ice1.somafm.com/groovesalad-128-mp3
```

Homebrew handles ffmpeg, NumPy and the audio dependencies; no setup or environment
activation is needed.

### From source

Install Python 3.8+ and ffmpeg, then run setup once from this directory:

```sh
brew install python ffmpeg  # macOS; on Debian/Ubuntu: sudo apt install python3 python3-venv ffmpeg
./setup
./gloam https://ice1.somafm.com/groovesalad-128-mp3
```

Setup installs the Python dependencies in `.venv` inside this directory. Afterward,
just run `./gloam URL_OR_FILE`: it uses that environment automatically, with no
activation needed. You can launch it by its full path from any directory, too.
Run `./setup` again to update dependencies or retry an interrupted installation.
To choose a particular Python version for initial setup, use e.g. `python3.12 setup`.

## Requirements

- Python 3.8 or later
- [numpy](https://numpy.org)
- [ffmpeg](https://ffmpeg.org)
- macOS or Linux

Optional:

- [sounddevice](https://python-sounddevice.readthedocs.io) for sound, and the closest sync between picture and sound. Without it, gloam falls back to ffmpeg's macOS audio output, ffplay, paplay, pw-cat, aplay or SoX's `play`.
- [certifi](https://pypi.org/project/certifi/) to read song titles from https streams on Python builds without system certificates.

If you prefer to manage your own Python environment instead of using `./setup`:

```sh
python3 -m pip install numpy sounddevice certifi
```

## Usage

```
./gloam https://ice1.somafm.com/groovesalad-128-mp3
./gloam https://somafm.com/groovesalad.pls
./gloam song.flac other.mp3          # several sources: n / b to move between them
./gloam stations.m3u                 # a playlist of stations or files
./gloam URL --shader sphere          # Chromatic sphere from LPX Shader Lab
./gloam URL --palette ember --hold
./gloam URL --react wild             # off, subtle, gentle, normal, lively, strong, wild, extreme, unhinged, or 0 to 10
./gloam URL --ahead 180              # run the picture 180 ms ahead of the sound (default 130)
./gloam URL --volume 60
./gloam URL --no-sound               # the picture only
./gloam URL --fps 15                 # cap redraws at 15 frames per second (default 30)
./gloam URL --vignette               # fade all edges into your terminal's background
./gloam URL --vignette 0.7           # a wider fade (0 to 1; default 0.45 when enabled)
./gloam URL --vignette --background '#1e2030'  # use an explicit background colour
./gloam URL --settings              # start with a panel of current settings
./gloam URL --no-now-playing        # hide the track display
```

Display options include `--full`, `--mini [C]`, `--num` and `--chunky` (cell layouts), `--256`, `--nocolour`, `--fps`, `--speed`, `--size WxH`, `--hue`, `--brightness`, `--colour` and `--white`. Run `./gloam --help` for the full list.

Use `--shader` to choose `default`, `sphere`, `sodium-fog`,
`aurora-curtain` or `violet-glass`. Press `g` or `G` to cycle through
shaders while listening.
Switching shaders restarts the animation and restores its starting palette.
The lab presets hold their starting palette, which is Powder by default. Use
`p` and `P` to try other palettes, or `h` to resume automatic palette changes.

Start with `./gloam URL --shader sphere`. Bass bunches the bands and briefly
slows their movement, mids sweep them across the sphere, and treble shifts
their direction and pulls the blue bands apart. The outline stays steady.
Use `r` and `R` to turn the reaction up or down. Slowing the sphere also
softens its response to individual hits. Sodium Fog, Aurora Curtain and
Violet Glass follow the audio with gentle changes in pace.

For frequency-driven colours, use `--react-effect colour`. Bass boosts red,
mids boost green, and treble boosts blue. Press `e` to cycle reaction effects
while listening.

`phase` slides the bands through the image, `warp` bends them, and
`band-frequency` varies the spacing between them. For example, use
`--react-effect band-frequency --react-band bass` to bunch the bands on bass.

### Presets

Press Right or Left during playback to browse the bundled presets. Press `l`
to load a preset by path, or load one when starting Gloam.

```sh
./gloam song.flac --preset presets/ultrasphere.json
```

| Preset | Look |
| --- | --- |
| [Ultrasphere](presets/ultrasphere.json) | A slow cyan and magenta sphere that bends inward on bass hits |
| [Afterglow](presets/afterglow.json) | Amber ribbons that slide sideways with the bass |
| [Ionosphere](presets/ionosphere.json) | Blue and green curtains that bunch up with the bass and ripple with the mids |
| [Blacklight](presets/blacklight.json) | Saturated violet and pink folds that bend on bass hits |

<details>
<summary>Advanced reaction controls and custom mappings</summary>

Use `--react-band` to choose `all`, `bass`, `mids` or `treble`. Use
`--react-effect` to choose `all`, `zoom`, `colour`, `speed`, `phase`,
`warp` or `band-frequency`. In Colour mode the band choice limits which RGB
channel is boosted. `speed` changes how fast the shader animates. Both settings
default to `all`. Press `a` or `A` to cycle bands, and `e` or `E` to cycle
effects. Add `--react off` for the preset's original motion.

To drive individual Shader Lab parameters, repeat `--mod PARAM=SOURCE:DEPTH`:

```sh
./gloam song.flac --shader sphere \
  --mod angle=bass:65 \
  --mod twist=mids:1.4 \
  --mod curvature=beat:0.2 \
  --mod carrier-rate-b=treble-hit:1.2
```

The example sweeps the bands across the sphere, bends them with the mids,
pulses the radial lighting on beats, and changes the blue carrier on treble
attacks. Depth is a signed change from the preset value in the parameter's own
units. Mappings to the same parameter add together, within its supported range.
Use `--list-mods` for geometry, lighting, image, motion and per-channel wave
parameters, plus the available audio sources.

Custom mappings take over the reaction on lab shaders. With `--mod` and no
explicit shader, Gloam starts on `sphere`. Press `s` to see the active
mappings, and use `r` or `R` to scale their strength together.

While a lab shader is playing, press `u` to open the mapping editor over the
live visualiser. It shows the built-in mappings or suggests Phase as a starting
point. Editing a mapping creates a custom copy. Use `j` or `k` to select a
mapping, `p` or `P` to change its shader parameter, and `a` or `A` to change
its audio source. Use `[` and `]` to adjust
the selected parameter's base value, `0` to restore it, and `+` or `-` to
adjust how far the music moves it. The editor shows the base and the source's
input level. Use `r` or `R` to
adjust the overall reaction strength. The source keys also work
with the editor closed on the last selected mapping. Press Enter
to edit the whole mapping, `n` to add one or `d` to remove it. In the text
field, Enter applies the mapping, Ctrl-U clears it and Ctrl-G cancels the
edit. Press `q` to close the overlay.

Press `w` while playing, type a filename or path, and press Enter to save
the current visualiser settings. Press `l`, type the preset's path, and
press Enter to load it while playback continues. Paths can include spaces
and a leading `~`. Press Ctrl-G to cancel either prompt. You can also use
`--save-preset FILE` to save the final settings on exit, or load a preset
at startup:

```sh
./gloam another-track.flac --preset gloam-sphere.json
```

The file includes the shader, audio mappings, base levels, palette and visual adjustments.
Command-line options can override saved settings. Additional `--mod` flags
are added to the saved mappings.

</details>

Gloam uses synchronized terminal updates by default to reduce horizontal tearing
(a visible seam between parts of different frames) in supporting terminals.
Use `--no-sync` if your terminal has trouble with this. A lower `--fps`, such as
15, also reduces terminal traffic; it accepts any finite number greater than zero.
Visible colour steps and the grid of terminal cells are separate from tearing;
changing the frame rate does not increase colour or cell resolution.

`--vignette` softens the edges into the terminal background, detected using an
OSC 11 query. The sphere and Aurora Curtain start with a
radial vignette. The width is a fraction of the radius for these shaders and
of each half of the picture for the rectangular vignette. Larger values bring
the fade farther inward, and `--vignette 0` switches it off. If your terminal
does not report its background, the fade uses black. Supply
`--background '#RRGGBB'` to match your theme.
Press `v` to toggle the vignette, keeping its last width. `(` and `)` narrow or
widen it by 0.05 and enable it if needed. The current setting appears briefly in
the status line. Gloam remembers your adjustments when you switch shaders
during playback.

The startup status line shows `?` for keyboard help and `s` for current
settings. Both pagers wrap to the window width. Space or `f` advances a page,
`b` goes back, and `q` or `x` returns to the visualiser. Pressing `?` or
`s` again closes its pager. Music continues and settings update live. Changes briefly show the
adjusted value first, keeping it visible in narrow windows. Press `t` to show or
hide the now-playing track; `--no-now-playing` starts with it hidden. Adjustment
feedback and the panels remain available while the track display is hidden.

## Keys

| Key | Action |
| --- | --- |
| `n` / `b` | next / previous source |
| up / down (or `0` / `9`) | louder / quieter |
| `m` | mute |
| `r` / `R` | react more / less |
| `a` / `A` | next / previous audio band or selected mapping source |
| `e` / `E` | next / previous reaction effect |
| `u` | edit audio mappings for the lab shader |
| `w` / `l` | name and save a preset / load a preset by path |
| `{` / `}` | picture earlier / later against the sound, 10 ms a press |
| `g` / `G` | next / previous shader |
| Right / Left | next / previous bundled preset in the visualiser |
| Right / Left | raise / lower the base value in the mapping editor. Turn pages in Help and Settings |
| `p` / `P` | next / previous palette now |
| `h` | hold the palette / let it change |
| `v` | toggle vignette, remembering its width |
| `(` / `)` | narrower / wider vignette, 0.05 a press |
| `+` / `-` | turn the colours round the colour wheel |
| `[` / `]` | darker / brighter |
| `<` / `>` (or `,` / `.`) | colours move slower / faster |
| `i` | show where the sound is going |
| `?` | toggle keyboard help |
| `s` | toggle current settings |
| Space / `f` / `b` | next / next / previous page in a pager |
| `t` | show / hide now playing |
| `q` / `x` | close pager. `q` quits from the visualiser |

## Licence

MIT. See [LICENSE](LICENSE).
