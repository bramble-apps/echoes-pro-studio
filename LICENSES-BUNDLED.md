# Bundled third-party assets

Everything Echoes Pro Studio ships or fetches that is not our own code. Full texts and per-item
credits live beside the assets (paths below); `THIRD-PARTY.md` and `crates/lg-sounds/LICENSES.md`
hold the detail. Studio itself is GPL-3.0-only.

## Sounds (fetched at build/run time: `crates/lg-sounds/fetch.sh`, archive `bramble-sounds-<ver>.tar`, release asset `sounds-v<ver>` of github.com/bramble-apps/echoes-pro-studio; SFZ maps in `crates/lg-sounds/sfz/` are ours)

| # | Name | Instruments | Licence | Source | Copyright / credit |
|---|---|---|---|---|---|
| 1 | DRSKit 2.1 | drums-modern, drums-brush | CC-BY 4.0 | https://drumgizmo.org/wiki/doku.php?id=kits:drskit | DrumGizmo team (Lars Muldjord, Bent Bisballe Nyeng, Deva), Jes Eiler / DRSDrums |
| 2 | Virtuosity Drums 0.925 | drums-vintage, hand percussion | CC0 1.0 | https://versilian-studios.com/virtuosity-drums/ | Versilian Studios, Karoryfer Samples |
| 3 | Salamander Grand Piano V3 | piano-grand | CC-BY 3.0 | https://archive.org/details/SalamanderGrandPianoV3 | Alexander Holm |
| 4 | VS Chamber Orchestra 2: Community Edition | strings, brass, woodwinds, harp, timpani | CC0 1.0 | https://github.com/sgossner/VSCO-2-CE | Sam Gossner, Simon Dalzell, Elan Hickler; Versilian Studios |
| 5 | Versilian Community Sample Library (VCSL) | mallets, tenor sax, claps, cajon | CC0 1.0 | https://github.com/sgossner/VCSL | Versilian Studios and contributors |
| 6 | Emilyguitar 1.001 | guitar-electric | CC0 1.0 | https://github.com/sfzinstruments/karoryfer.emilyguitar | Karoryfer Samples (D. Smolken) |
| 7 | Fashionbass 1.001 | bass-electric | CC0 1.0 | https://github.com/sfzinstruments/karoryfer.fashionbass | Karoryfer Samples (D. Smolken) |
| 8 | Meatbass 1.001 (pizzicato) | bass-upright | CC0 1.0 | https://github.com/sfzinstruments/karoryfer.meatbass | Karoryfer Samples; recorded by Ludwik Zamenhof |
| 9 | FreePats Spanish Classical Guitar 2019-06-18 | guitar-nylon | CC0 1.0 | https://freepats.zenvoid.org/Guitar/acoustic-guitar.html | roberto@zenvoid.org, FreePats |
| 10 | FreePats FSS Steel-String Acoustic Guitar 2020-05-21 | guitar-steel | GPL-3.0-or-later with the FreePats exception | https://freepats.zenvoid.org/Guitar/steel-acoustic-guitar.html | 2008 Gary Campion (FlameStudios); modified by roberto@zenvoid.org |

## Loops (same archive, `loops/`; credits shipped as `loops/CREDITS.md`, source file `crates/lg-sounds/LOOP-CREDITS.md`)

| # | Name | Licence | Source | Copyright / credit |
|---|---|---|---|---|
| 11 | Groove MIDI Dataset v1.0.0 (MIDI drum loops) | CC-BY 4.0 | https://magenta.tensorflow.org/datasets/groove | Google Magenta (Gillick, Roberts, Engel, Eck, Bamman) |
| 12 | Sonic Pi `etc/samples` loops | CC0 1.0 | https://github.com/sonic-pi-net/sonic-pi | Freesound uploaders / arovane (donated) |
| 13 | Freesound Loop Dataset FSL10K (only CC0 or CC-BY 3.0 loops) | per loop: CC0 1.0 or CC-BY 3.0 (dataset CC-BY 4.0) | Zenodo 3967852 | each author, listed in LOOP-CREDITS.md (7,800 lines) |
| 14 | Tidal Clean-Samples packs (Cello Bowed/Plucked, Fretless Bass, Wavetable Stab, Ukulele, Speech) | CC0 1.0 | https://github.com/tidalcycles/Clean-Samples | Trevor Exter, Bernard Gray, Zach Lannes, Thomas Grund, Alex McLean, Alexandra Cardenas |
| 15 | TR-808 sample set | CC0 1.0 | https://github.com/tidalcycles/sounds-tr808-fischer | Michael Fischer |

## Fonts

| # | Name | Where | Licence | Source | Copyright |
|---|---|---|---|---|---|
| 16 | Bravura 1.482 | `crates/lg-app/fonts/Bravura.otf` (+ Bravura-OFL.txt) | SIL OFL 1.1 | https://github.com/steinbergmedia/bravura | Steinberg Media Technologies GmbH |
| 17 | Pinyon Script | `crates/lg-app/assets/fonts/pinyonscript/` (OFL.txt) | SIL OFL 1.1 | https://github.com/google/fonts/tree/main/ofl/pinyonscript | Nicole Fally, Eben Sorkin |
| 18 | Michroma | `crates/lg-app/assets/fonts/michroma/` (OFL.txt) | SIL OFL 1.1 | https://github.com/google/fonts/tree/main/ofl/michroma | Vernon Adams |
| 19 | Marcellus SC | `crates/lg-app/assets/fonts/marcellussc/` (OFL.txt) | SIL OFL 1.1 | https://github.com/google/fonts/tree/main/ofl/marcellussc | Astigmatic (Brian J. Bonislawsky) |
| 20 | Sfera (Regular, Bold, Semibold), a matched font | included from `keynote-linux/crates/kn-render/fonts/matched/sfera/` (path outside this repo; `OFL.txt` in its folder) | SIL OFL 1.1 (per that folder) | see `matched-fonts/README.md` and `kn-render/fonts/matched/README.md` for the base font | base font's authors: see the matched-fonts README (not restated here) |
| 21 | Pedal lettering fonts (baked into pictures only, no font files): Inter, Baloo 2, Cinzel, Parisienne, Almendra, Bungee, Bungee Shade, Londrina Outline, Saira Stencil One, Rokkitt, Anton, Creepster, Russo One, Bangers, Racing Sans One, Shrikhand, Modak, Fredoka, Orbitron, Audiowide, Kaushan Script, Alfa Slab One, Righteous, Unbounded, Playball, Black Ops One, Big Shoulders Display, Chango, Fjalla One, Share Tech Mono, Barlow, Stardos Stencil, Limelight | `crates/lg-app/assets/pedals/bodies/*.jpg` | SIL OFL 1.1 | fonts.google.com | their authors |
| 22 | Yellowtail, Special Elite, Syncopate, Permanent Marker (same pedal art) | same | Apache 2.0 | fonts.google.com | their authors |

## Icons and art

| # | Name | Where | Licence | Source | Copyright |
|---|---|---|---|---|---|
| 23 | Phosphor Icons 2.1.1 (merged into BrambleIcons.ttf) | `crates/lg-app/data/icons/BrambleIcons.ttf`, `LICENSE-phosphor.txt` | MIT | https://github.com/phosphor-icons/core | 2023 Phosphor Icons |
| 24 | Tabler Icons 3.24.0 (merged into BrambleIcons.ttf) | same, `LICENSE-tabler.txt` | MIT | https://github.com/tabler/tabler-icons | 2020-2024 Pawel Kuna |
| 25 | "Bramble Monk" frames for the Monk instrument (replaces the MonkSynth "Smiley Face..." theme, removed 2026-11-30) | `crates/lg-app/data/monk-themes/bramble/` | own work (made by `tool/make_monk_strip.py`), same licence as Studio | — | 2026 Bramble Apps |
| 26 | Pedal enclosures, Smart Controls textures/knobs, app icon, Meow cats | `crates/lg-app/assets/`, `data/icons/studio-*.png` | our own drawings (`tool/pedals/`, `tool/smartcontrols/`, `tool/make_icon.py`) | n/a | Bramble Apps |

## Vendored code

| # | Name | Where | Licence | Source | Copyright |
|---|---|---|---|---|---|
| 27 | MonkSynth DSP (Rust port) and panel layout | `crates/lg-synth/src/monk.rs`, `crates/lg-app/src/monkwin.rs` | MIT | https://github.com/JonET/monksynth | 2026 Jonathan Taylor |

Not third-party code: Meow is a clean-room implementation (no code or assets from Meowsynth or nyasynth). Cargo dependencies are
not vendored; their licences come from `Cargo.lock` (run cargo-about or cargo-license to list them).

## Logic-derived data: what ships and what does not (checked 2026-11-30)

- **Facts we decoded ourselves (ship):** `crates/lg-dsp/src/plugin_codes.txt`, `crates/lg-core/data/drummer-presets.tsv`, `crates/lg-app/data/{menus,context-menus,keys,commands}.txt`, `crates/lg-fx/tests/data/*.tsv`, `crates/lg-synth/tests/data/logic_maps_inst.tsv`: names, command ids, key assignments and parameter maps (no Apple prose, artwork, audio or file bytes).
- **Patch names** (`crates/lg-app/data/patches.txt`, `crates/lg-synth/src/patch_names.rs`): names only. Names with a third-party brand or trademark are shown under Studio's own generic names (`BRAND-NAMES-DONE.txt` in the private tree; `lg_synth::patches::PATCH_SHOWN`); Logic's names stay internal so .logicx/.band files still map. "Boss Battle" is an Apple patch name, not a user's song.
- **Apple's own bytes, left out of the public tree:** the full empty-project template (`crates/lg-core/assets/new-project/1-instrument/*`: ProjectData, DisplayState, DisplayStateArchive, MetaData), the new software-instrument channel strip (`assets/new-track/instrument.bin`), the default Compressor unit (`assets/plugins/compressor-default.bin`), and the Alchemy plug-in state blobs used by a test (`crates/lg-synth/tests/data/r11/`, test `logic_state_r11.rs`). The public build compiles without them (`lg-core` feature `embed-templates` is off); `lg_core::tpl` loads them from `$LG_TEMPLATES`, `~/.local/share/bramble-studio/templates` or `<exe dir>/templates` when a user supplies them, and creating a new .logicx project or adding a track to a saved .logicx reports that the template is missing. Opening, playing, editing and saving existing projects is unaffected.
- **Small record skeletons kept** (each under 2 KB: `assets/globals/*`, `assets/liveloops/new-midi-cell.bin`, `assets/new-aux/aux-send.bin`, `assets/new-project/region-model.bin`, `assets/new-track/{audio,logic13-sequence}.bin`, `src/takerec_tpl.bin`): chunk headers and default field values of Logic's file format, i.e. the format facts we decoded; not whole files, no artwork or audio.
- `crates/lg-core/src/aaf_metadict.bin` and `tests-data/pyaaf2.aaf`: made with pyaaf2 (MIT) from the AAF specification's standard definitions; not Apple data.
- **Sfera (row 20):** the three weights Studio uses (Regular, Bold, Semibold) and their `OFL.txt` are now inside this repo, `crates/lg-app/assets/fonts/sfera/` (SIL OFL 1.1; derived from Inter, copyright The Inter Project Authors).
- **Sound library URL:** `crates/lg-sounds/fetch.sh` pointed at a `sounds-v2` release of the suite repo that was never published (404). It now points at `https://github.com/bramble-apps/echoes-pro-studio/releases/download/sounds-v2/bramble-sounds-2.tar`; the archive (2.1 GB, over GitHub's 2 GiB asset limit) still has to be split or hosted before that download works. Until then the app runs without the sampled instruments and loops.
- **Suite UI code:** `kn-ui`, `kn-format`, `kn-model`, `kn-sync` (GPL-3.0-only, from the public bramble-office repo), the patched `winit` (Apache-2.0) and `smithay-client-toolkit` (MIT) and the Carlito font (OFL) are vendored under `suite/` in the public tree.
- The Smiley Face MonkSynth skin was removed earlier (commit 8269ff6).
