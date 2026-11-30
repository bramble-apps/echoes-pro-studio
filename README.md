# Echoes Pro Studio

By Bramble Apps. Opens your Logic Pro and GarageBand projects on Linux, Windows and Mac.

**Alpha (0.1.0).** Expect rough edges. Downloads are on the [releases page](https://github.com/bramble-apps/echoes-pro-studio/releases).

## Build

Needs Rust (stable). On Linux, install the development packages for ALSA, X11, Wayland, xkbcommon, GTK 3 and D-Bus first.

```
cargo build --release -p lg-app --bin bramble-studio
```

The binary is `target/release/bramble-studio`.

## Notes

- The sampled instruments and loops are a separate download (`crates/lg-sounds/fetch.sh`).
- Apple's own project templates are not in this source tree; creating a brand-new .logicx project from scratch reports that its template is missing. Opening, playing, editing and saving existing projects works. See `LICENSES-BUNDLED.md`.
- `suite/` holds the shared UI code from the Bramble Office suite.

## Licence

GPL-3.0-only. Third-party assets and their licences: `LICENSES-BUNDLED.md` and `THIRD-PARTY.md`.
