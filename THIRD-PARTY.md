# Third-party material

## Fonts in the pedal art (crates/lg-app/assets/pedals/bodies/)

The 35 stompbox enclosures are our own drawings (tool/pedals/: pedals.js, index.html,
render_pedal.py). Their printed words were set in these Google Fonts when the art was baked; only
the baked pictures are in the repo, no font files. All are free fonts from fonts.google.com:

- SIL Open Font License 1.1: Inter, Baloo 2, Cinzel, Parisienne, Almendra, Bungee, Bungee Shade,
  Londrina Outline, Saira Stencil One, Rokkitt, Anton, Creepster, Russo One, Bangers,
  Racing Sans One, Shrikhand, Modak, Fredoka, Orbitron, Audiowide, Kaushan Script, Alfa Slab One,
  Righteous, Unbounded, Playball, Black Ops One, Big Shoulders Display, Chango, Fjalla One,
  Share Tech Mono, Barlow, Stardos Stencil, Limelight.
- Apache License 2.0: Yellowtail, Special Elite, Syncopate, Permanent Marker.

To regenerate the art, see tool/pedals/bake_server.py (the page loads the fonts from Google Fonts).

## Fonts for the Smart Controls panels' lettering (crates/lg-app/assets/fonts/)

Bundled and used only for the Smart Controls panel labels (scpanel.rs), as the closest free faces to
Logic's panel lettering. All SIL Open Font License 1.1 (each folder holds its OFL.txt), from Google Fonts:

- Pinyon Script (PinyonScript-Regular.ttf): Nicole Fally, Eben Sorkin; https://github.com/SorkinType/Pinyon
  (https://github.com/google/fonts/tree/main/ofl/pinyonscript). The Generic Black / Generic Wood script labels.
- Michroma (Michroma-Regular.ttf): Vernon Adams; https://github.com/googlefonts/Michroma-font
  (https://github.com/google/fonts/tree/main/ofl/michroma). The Electric Piano layouts' wide capitals.
- Marcellus SC (MarcellusSC-Regular.ttf): Astigmatic (Brian J. Bonislawsky); https://github.com/google/fonts/tree/main/ofl/marcellussc.
  The Vintage B3 Organ layout's engraved capitals.

## MonkSynth (crates/lg-synth/src/monk.rs)

The Monk instrument is a Rust port of the DSP of MonkSynth (FOF formant synthesis, vowel spline,
vibrato, envelope, unison, stereo echo), https://github.com/JonET/monksynth, under the MIT License:

```
MIT License

Copyright (c) 2026 Jonathan Taylor

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## MonkSynth panel code (crates/lg-app/src/monkwin.rs)

Monk's panel layout, frame animation and the Delay Lama DLL import are ported from MonkSynth's
cpp/src (MIT, same licence as above). The bundled monk frames are Bramble's own ("Bramble Monk",
crates/lg-app/data/monk-themes/bramble, drawn by tool/make_monk_strip.py). The classic Delay Lama
artwork (AudioNerdz) is not included: Studio only extracts it from the user's own copy of the
freeware DLL.

## Meow (crates/lg-synth/src/meow.rs, crates/lg-app/src/meowwin.rs)

The Meow instrument is Studio's own implementation, inspired by the behaviour of Meowsynth and its
recreation nyasynth. It was written clean-room from a behavioural description only: no code, images,
fonts or other assets from either are used. The panel and its cats are drawn by Studio.

## ASIO SDK (Windows builds only)

The Windows build plays and records through ASIO when an ASIO driver is installed, using
Steinberg's ASIO SDK (fetched at build time by the asio-sys crate) under its GPLv3 licence
option. ASIO is a trademark and software of Steinberg Media Technologies GmbH.
