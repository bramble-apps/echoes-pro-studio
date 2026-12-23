<p align="center"><img src="docs/logo.png" alt="Echoes Pro Studio icon" width="128"></p>

<h1 align="center">Echoes Pro Studio</h1>

<p align="center"><b>Now that's logical.</b><br>A free music studio for Linux, Windows and Mac that opens, plays and saves your Logic Pro and GarageBand projects.</p>

<p align="center">
  <a href="https://github.com/bramble-apps/echoes-pro-studio/releases/latest"><img src="https://img.shields.io/github/v/release/bramble-apps/echoes-pro-studio?include_prereleases&label=download&color=2ea043" alt="Download"></a>
  <img src="https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20macOS-1f6feb" alt="Linux, Windows, macOS">
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="GPL-3.0">
  <img src="https://img.shields.io/badge/status-alpha-orange" alt="alpha">
</p>

<p align="center">
  <a href="https://bramble-apps.github.io/echoes.html">Website</a> •
  <a href="#download">Download</a> •
  <a href="#features">Features</a> •
  <a href="#feature-map">Feature map</a> •
  <a href="#planned">Planned</a> •
  <a href="#build">Build</a> •
  <a href="https://github.com/bramble-apps/echoes-pro-studio/discussions">Discussions</a> •
  <a href="https://discord.gg/rauFYYYDTp">Discord</a>
</p>

![Echoes Pro Studio: Now that's logical](docs/banner.jpg)

> **Alpha (0.1.13).** Expect rough edges, and keep a copy of projects you care about. Bug reports are very welcome.

## Features

- **Your Logic and GarageBand projects.** Opens `.logicx` and `.band` projects with their tracks, regions, instruments and mix, and saves them so they open back in Logic. Effects Echoes adds that Logic can't take are kept in their own folder inside the project, which Logic ignores. Handy even if you stay on Logic or move to another app: Echoes can carry a project across.
- **Instruments.** Stand-ins for Logic's instruments: the Alchemist synth, Sampler and Quick Sampler, Sculpture, the ES synths, Retro Synth, drum machines and kits, vintage keys, and Studio Strings, Horns and Bass. A 2.1 GB sound library downloads inside the app.
- **Session Players.** Drummer, Bass Player and Keyboard Player that follow a chord track.
- **Guitar rigs.** Amps and a pedalboard of stompboxes.
- **Mixing.** Channel strips with inserts, sends and groups, Smart Controls, automation (Read, Touch, Latch, Write), surround and Spatial Audio, and a Mastering Assistant.
- **Editing.** Piano Roll, Score, Step Sequencer, Live Loops, Event List, Flex Time and Flex Pitch, Smart Tempo, takes and comping.
- **Plug-ins.** VST3, CLAP and LV2 instruments and effects, LADSPA effects, plus sound packs through the Sound Library.
- **Hydrogen.** Import Hydrogen songs and drum kits onto Drum Machine Designer tracks.
- **Export.** Bounce, stems, MIDI files, MusicXML and AAF.
- **Audio.** PipeWire, PulseAudio or ALSA on Linux, ASIO (or WASAPI) on Windows, Core Audio on Mac.

<table>
  <tr>
    <td><img src="docs/screenshots/hero.webp" alt="The Tracks area with drummer, bass, keyboard and drum-loop tracks; the bass player's notes in the Piano Roll"></td>
    <td><img src="docs/screenshots/mixer.webp" alt="A project open with the Mixer below the tracks: channel strips with inserts, sends and faders"></td>
  </tr>
  <tr>
    <td align="center">Tracks and Piano Roll</td>
    <td align="center">Mixer</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/alchemist.webp" alt="The Alchemist synth: four sources, filter, voices, an LFO, and the performance panel"></td>
    <td><img src="docs/screenshots/players-keys.webp" alt="The Keyboard Player's region over a chord track, with the Session Player editor below"></td>
  </tr>
  <tr>
    <td align="center">The Alchemist synth</td>
    <td align="center">Session Players</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/pedalboard.webp" alt="The Stomp Board with five pedals in a row and the Pedal Browser beside them"></td>
    <td><img src="docs/screenshots/amp.webp" alt="Amp Sculptor: a 2x12 cabinet above gain, EQ, tremolo, reverb and presence knobs"></td>
  </tr>
  <tr>
    <td align="center">Pedalboard</td>
    <td align="center">Amps</td>
  </tr>
</table>

## Download

| System | File |
|---|---|
| Debian, Ubuntu, Mint | `echoes-pro-studio_<version>_amd64.deb` from the [apt release](https://github.com/bramble-apps/echoes-pro-studio/releases/tag/apt): open it, or `sudo apt install ./echoes-pro-studio_*_amd64.deb`. New versions then come with system updates |
| Flatpak (any distro) | `flatpak install --user https://bramble-apps.github.io/echoes-pro-studio/echoes-pro-studio.flatpakref`, or open that file in your software centre. New versions then come with `flatpak update` and your software centre. It can use your Music, Documents and Downloads folders, sound and MIDI devices, the network, and (read-only) your plug-in folders and the system's; change that with Flatseal or `flatpak override`. Settings and the sound library are shared with the .deb and AppImage. Windows plug-ins through yabridge need the .deb or AppImage |
| Linux (any distro) | `Echoes-Pro-Studio-x86_64.AppImage`, or `Echoes-Pro-Studio-linux-x86_64.tar.gz` |
| Windows 10/11 | `Echoes-Pro-Studio-windows-x86_64.zip`: unzip and run |
| macOS (Apple Silicon) | `Echoes-Pro-Studio-macos-apple-silicon.zip` |

All on the [latest release](https://github.com/bramble-apps/echoes-pro-studio/releases/latest). The builds aren't code-signed yet, so Windows and macOS warn the first time you open them.

## Feature map

![Echoes Pro Studio feature map: the Logic Pro user guide's chapters, and its instruments and effects, by how much works in Echoes](docs/feature-map.svg)

Every page of the Logic Pro user guide, split into facts and each one tested in Echoes. Green works, amber partly, grey not yet; the hatched cells need a Mac (Apple's own online services) and are left out of the percentages.

## Planned

- Testing the Windows and Mac builds on real machines
- Direct PipeWire and JACK audio on Linux
- Smoother playback on big projects
- .rpm packages
- Third-party plug-ins in their own process, so one that crashes can't take Echoes down
- Audio Unit plug-ins on Mac, and a fuller Plug-in Manager
- More of Logic's projects opening as made: Sampler instruments in patches, MIDI FX slots, the rarer plug-ins
- The rest of the Alchemist
- Score Part box and staff styles, control-surface auto setup, Smart Controls and Remix FX gaps
- Optional neural stem splitting
- Editors in their own windows
- MPE and per-note expression in the Piano Roll
- Later: a live performance mode (MainStage-style)

Requests and bug reports are welcome in [Issues](https://github.com/bramble-apps/echoes-pro-studio/issues) and [Discussions](https://github.com/bramble-apps/echoes-pro-studio/discussions).

## Build

Needs Rust (stable). On Linux, install the development packages for ALSA, X11, Wayland, xkbcommon, GTK 3 and D-Bus first.

```
cargo build --release -p lg-app --bin bramble-studio
```

The binary is `target/release/bramble-studio`.

## Notes

- The first time the app opens without the sampled instruments and loops (2.1 GB), it asks whether to download them (pause, resume, "Download later", or Locate… a library you already have; Echoes Pro Studio ▸ Sound Library ▸ Download Sounds… later). They are release assets in two parts with a sha256 manifest, each checked; `crates/lg-sounds/fetch.sh` does the same from a shell.
- `suite/` holds the shared UI code from the Bramble Office suite.

## Licence

Echoes Pro Studio is part of [Bramble Apps](https://bramble-apps.github.io), alongside Bramble Office (Keydeck, Letters, Values) and Bramble Notes. It is not affiliated with Apple; Logic Pro and GarageBand are trademarks of Apple Inc. ASIO is a trademark and software of Steinberg Media Technologies GmbH.

GPL-3.0-only. Third-party assets and their licences: `LICENSES-BUNDLED.md` and `THIRD-PARTY.md`.
