# GunDuel

A 1v1 tactical voxel first-person shooter in the browser built with **Rust + WebAssembly**, **WebGL2**, and **serverless WebRTC P2P**. Combines symmetrical, identical per-round loadouts with a multi-phase receding Blue Zone.

## Features

- **3 Symmetric Arenas**
  - **Courtyard** — 3-lane stone-brick compound with central lantern shrine, wool mid-lane bunkers, crates, and oak trees.
  - **Urban Building** — Multi-room office/apartment building with 4 corner rooms (hardwood & carpet), 2 mid-flank rooms, peekable windows, open-air central atrium, street cover, and skyline backdrop.
  - **Jungle Ruins** — Thick mahogany tree trunks for hard cover, mossy stone ruins, fallen logs, and **24 layered hideable bush clusters** with dense foliage concealment and AI stealth mechanics.
- **Identical Preassigned Loadouts** — Rotating every round:
  1. **Rifleman**: AK-47 Tactical + P226 Sidearm + Frag Grenade
  2. **Breacher**: MP5-K + .357 Magnum + Flashbang
  3. **Marksman**: MK14 EBR + G18 Auto + Smoke Grenade
  4. **CQC**: M870 Breacher + Deagle .50 + Frag Grenade
- **Receding Blue Zone** — 4-phase shrinking world border (105s round timeline, `0 → 2 → 5 → 12 DPS`) that forces a final 1v1 showdown.
- **Game Modes**
  - **Player vs AI** (`Easy`, `Medium`, `Hard`) with obstacle-avoidance steering, zone awareness, utility usage, and jungle bush stealth detection.
  - **Serverless WebRTC P2P** (Host/Guest copy-paste Offer & Answer codes, zero backend required). Uses an unreliable DataChannel for 60Hz inputs/snapshots and a reliable DataChannel for RTT ping/pong and synchronized rematches. Host's selected Best-of-N and arena sync automatically to Guest.
  - **Solo Range** — Free practice mode with a respawning target dummy.
- **Procedural Assets & Audio** — Zero external asset dependencies: `16×16` procedural pixel-art atlas (`GL::NEAREST`), WebGL2 batched voxel rendering, articulated voxel characters, multi-part weapon viewmodels, and WebAudio synthesized SFX.

## Controls

| Key | Action |
| :--- | :--- |
| `W A S D` | Move |
| `Shift` | Sprint |
| `C` / `Ctrl` | Crouch |
| `Space` | Jump |
| `Mouse` | Look (click viewport for Pointer Lock) |
| `Left Click` | Fire |
| `Right Click` | Aim Down Sights (ADS) |
| `1` / `2` / `Scroll` | Switch Primary / Secondary |
| `G` / `3` | Throw Utility |
| `R` | Reload |
| `Tab` | Scoreboard & Active Loadout |

## Local Development

### Prerequisites
- Rust toolchain with `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`)
- [`wasm-pack`](https://wasm-bindgen.github.io/wasm-pack/installer/)
- Any static HTTP server (e.g. `python3 -m http.server`)

### Build & Run
```bash
./build.sh
python3 -m http.server 8080 --directory web
```
Open `http://localhost:8080` in a modern WebGL2-capable browser.

### Tests
```bash
cargo test
cargo check --target wasm32-unknown-unknown
node --check web/main.js
```

## Deployment

Pushes to `main` automatically build `web/pkg/` and deploy `web/` to **GitHub Pages** via [`.github/workflows/deploy.yml`](.github/workflows/deploy.yml). Enable **Settings → Pages → Source: GitHub Actions** once in the GitHub repository settings.

## Architecture

See [SPEC.md](SPEC.md) for the full design and technical specification.
