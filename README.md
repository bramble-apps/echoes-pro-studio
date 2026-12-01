# Echoes Pro Studio

By Bramble Apps. Opens your Logic Pro and GarageBand projects on Linux, Windows and Mac.

**Alpha (0.1.1).** Expect rough edges. Downloads are on the [releases page](https://github.com/bramble-apps/echoes-pro-studio/releases).

## Build

Needs Rust (stable). On Linux, install the development packages for ALSA, X11, Wayland, xkbcommon, GTK 3 and D-Bus first.

```
cargo build --release -p lg-app --bin bramble-studio
```

The binary is `target/release/bramble-studio`.

## Notes

- The sampled instruments and loops (2.1 GB) download inside the app the first time it opens (pause, resume, "Download later"; Logic Pro ▸ Sound Library ▸ Download Sounds… later). They are release assets in two parts with a sha256 manifest, each checked; `crates/lg-sounds/fetch.sh` does the same from a shell.
- Apple's own project templates are not in this source tree. New .logicx projects and new tracks are written by Studio's own code (`crates/lg-core/src/genproj.rs`); they read back in Studio, but the plug-in state and the Song's body are not decoded and are left empty, so check a new project in Logic before relying on it there.
- `suite/` holds the shared UI code from the Bramble Office suite.

## Licence

GPL-3.0-only. Third-party assets and their licences: `LICENSES-BUNDLED.md` and `THIRD-PARTY.md`.
