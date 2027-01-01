# GunDuel — Technical & Game Design Specification

**GunDuel** is a 1v1 tactical first-person shooter in the browser built with **Rust + WebAssembly** and **pure serverless WebRTC P2P**. It combines **Call of Duty: Modern Warfare Gunfight's** symmetrical, preassigned identical loadouts with **PUBG's** tense, receding final-circle showdown.

---

## 1. Core Pillars

1. **Identical Preassigned Loadouts**: Every round, both players are issued the exact same Primary, Secondary, and Utility (Frag, Smoke, or Flashbang). Pure skill and positioning decide the duel.
2. **Receding Blue Zone**: Longer tactical rounds (90–120s) with a multi-phase shrinking circle that forces players out of cover into a final 1v1 clutch.
3. **Pure Serverless P2P**: Zero backend required. Players connect directly via WebRTC `RTCDataChannel` using copy-paste Offer/Answer codes.
4. **Rust + WebAssembly Core**: Simulation, physics, hit-registration, receding zone logic, and WebGL2 3D rendering run in compiled Rust/WASM for high performance and deterministic behavior.

---

## 2. Match & Round Rules

### Match Format
- **Configurable in Lobby**: Players can choose **Best of N** (any odd number from `1` to `15`—e.g. `1`, `3`, `5`, `7`, `9`, `11`, or custom—defaulting to **Best of 5**, first to `ceil(N / 2)` round wins).
- **Loadout Rotation**: Same loadout for both players, rotating every round through curated tactical presets.

### Round Timeline (Tactical Pacing — 105s Max)
| Phase | Time | Circle Behavior | Zone Damage |
| :--- | :--- | :--- | :--- |
| **Freeze / Inspect** | `0s – 3s` | Players locked at symmetric spawns; inspect loadout & arena | `0 DPS` |
| **Phase 1 (Loot/Position)** | `3s – 35s` | Full arena open (`R = 40m`); next circle preview shown | `0 DPS` |
| **Phase 2 (First Shrink)** | `35s – 65s` | Circle shrinks smoothly from `40m` to `18m` | `2 DPS` |
| **Phase 3 (Tighten)** | `65s – 90s` | Circle shrinks smoothly from `18m` to `6m` | `5 DPS` |
| **Phase 4 (Final Collapse)** | `90s – 105s` | Circle collapses from `6m` to `0m` | `12 DPS` |

*Note: The final circle center is chosen within a small central offset each round (symmetric enough to be fair, varied enough to keep final fights fresh).*

### Health & Combat
- **100 HP**, no health regeneration (every hit matters).
- **Hitboxes**: Head (`2.0x` damage), Torso (`1.0x`), Limbs (`0.75x`).
- **Movement**: Walk, Sprint (raises weapon / disables ADS), Crouch (smaller hitbox, tighter spread, quieter), Jump.

---

## 3. Weapons & Utility

Each round assigns both players an identical kit from the rotation pool:

### Loadout Presets
1. **Rifleman**: Assault Rifle (`AK-style` or `M4-style`) + Tactical Pistol + Frag Grenade
2. **Breacher**: High-ROF SMG + Heavy Revolver + Flashbang
3. **Marksman**: Semi-Auto DMR + Machine Pistol + Smoke Grenade
4. **CQC**: Pump Shotgun + Desert-style Heavy Pistol + Frag Grenade

### Weapon Mechanics
- **ADS (Right-Click)**: Tightens spread, reduces FOV slightly, slows movement.
- **Recoil & Spread**: Per-weapon vertical/horizontal kick + movement inaccuracy penalty.
- **Reloading**: Magazine capacity, reload timer, audio/visual feedback.

### Utility (`G` or `3`)
- **Frag Grenade**: Physics-bouncing projectile with 2.2s fuse; deals up to 95 splash damage with distance falloff.
- **Smoke Grenade**: Bounces and deploys an expanding smoke volume for 14s that blocks sightlines.
- **Flashbang**: 1.4s fuse; blinds & deafens players based on distance and whether they are facing the detonation (whiteout overlay + decaying audio ring).

---

## 4. Arena Design

Three **symmetric `80m × 80m` arenas** selectable in the lobby (and synced from Host to Guest in the WebRTC Offer payload), each with its own sky gradient, horizon fog color, and mini-radar styling:

1. **Courtyard** (`MapId::Courtyard`):
   - **Center**: Low concrete/stone-brick barriers, crate clusters, and a central elevated lantern shrine platform (`0.44m` step-up).
   - **Flanks**: Red/blue wool mid-lane bunkers, warehouse pillars, and oak trees.
   - **Spawns**: Opposite ends with mirrored cover and stone-brick perimeter battlements with corner watchtowers.
2. **Urban Building** (`MapId::Urban`):
   - **Interior**: Multi-room symmetric building with 4 corner rooms (hardwood & slate-blue office carpet), 2 mid-flank rooms (tiled floors & counters), acoustic ceilings with glowing lights, wide doorways (`2.4m–5.0m`), and peekable windows (`y = 1.05..2.6m`).
   - **Atrium**: Open-air central atrium (`11.2m × 13m`) bringing daylight and vertical grenade arcs into the final circle.
   - **Exterior**: Asphalt streets, concrete sidewalks, Jersey barriers, parked voxel delivery vans, street lamps, and distant skyscraper silhouettes.
3. **Jungle Ruins** (`MapId::Jungle`):
   - **Hard Cover**: 20 symmetric thick colliding mahogany tree trunks (`1.35–1.6m` wide) with high overhead canopies, fallen mossy logs, broken mossy stone walls, and a central mossy stone shrine.
   - **Hideable Bushes**: 24 layered bush clusters (`collides: false`, `conceal: true`) rendered with dense seamless `16×16` foliage textures. Back-face culling lets players inside see out clearly while remaining visually concealed from outside.
   - **Stealth Feedback & AI Integration**: Stepping inside a bush activates the `HIDDEN IN BUSH` HUD badge and subtle leafy vignette; the AI cannot see a concealed player unless within `5.5m` or the player just fired (`muzzle_flash > 0.0`).

- **Visuals**: Crisp **Minecraft-style voxel graphics** powered by a procedural `16×16` pixel-art texture atlas (`GL::NEAREST`, `256×256` RGBA with Courtyard, Urban, Jungle, and soldier tiles), square sun, drifting blocky clouds, voxel particles, muzzle flash, and an animated diagonal cyan **world-border Blue Zone**.
- **Character Rendering & Performance (60+ FPS Minimum)**:
  - Articulated **blocky Minecraft-style humanoid meshes** (~200–400 triangles: pixel-art face with overhanging tactical helmet, plate-carrier torso, aim-pitched arms holding multi-part voxel weapons, animated legs, drop shadow, and red hurt flash) that align 1:1 with the Head/Torso/Limb hitboxes.
  - Static arena geometry is batched into a single VBO/VAO in WebGL2, keeping draw calls minimal so the renderer easily maintains **60+ FPS** (and scales to 120/144Hz displays) decoupled from the 60Hz fixed simulation tick.

---

## 5. Architecture (Rust + WASM + WebRTC)

### Directory Structure
```text
duelgun/
├── .github/workflows/
│   └── deploy.yml          # GitHub Pages build & deploy workflow (wasm-pack -> web/)
├── Cargo.toml              # Rust crate (wasm-bindgen, web-sys, js-sys, serde)
├── README.md               # Quick start, features, controls, and deployment guide
├── SPEC.md                 # This specification
├── build.sh                # wasm-pack build script -> web/pkg/
├── src/
│   ├── lib.rs              # WASM entrypoints, viewer-relative audio/killfeed, HUD state
│   ├── math.rs             # Vec3, Mat4, Ray, AABB intersection utilities
│   ├── map.rs              # Courtyard, Urban Building, Jungle Ruins maps, bush concealment & collision
│   ├── weapons.rs          # Weapon stats, loadout presets, recoil/spread
│   ├── utility.rs          # Frag, Smoke, Flashbang physics & effects
│   ├── zone.rs             # Multi-phase receding Blue Zone logic (starts at Phase 1)
│   ├── sim.rs              # 60Hz fixed-timestep simulation, round state machine, tagged audio events
│   ├── ai.rs               # Tactical AI (zone awareness, 3-ray obstacle avoidance, bush stealth, combat)
│   ├── net.rs              # Snapshot serialization & Guest reconciliation
│   ├── textures.rs         # Procedural 16x16 pixel texture atlas (Courtyard, Urban, Jungle, soldier tiles)
│   └── renderer.rs         # WebGL2 3D renderer (per-map sky/fog, alpha cutout, world, players, viewmodel, VFX, zone)
└── web/
    ├── index.html          # Lobby (Best-of-N + Arena selector), WebRTC UI, HUD, Tab scoreboard
    ├── style.css           # Voxel-beveled tactical UI, crosshair, hitmarkers, flash/zone/bush vignettes
    ├── main.js             # Pointer Lock, WebAudio synth, dual-channel WebRTC, RTT ping, per-map radar, RAF loop
    └── pkg/                # Generated by wasm-pack (gitignored)
```

### Networking Model (Host-Authoritative Serverless WebRTC)
- **Signaling**: Zero server.
  1. Host creates `RTCPeerConnection` + two `RTCDataChannel`s:
     - `gunduel` (`ordered: false, maxRetransmits: 0`): 60Hz Guest inputs and Host state snapshots.
     - `gunduel-ctrl` (`ordered: true`): lightweight `ping`/`pong` RTT measurement and synchronized `rematch` signals.
     Host gathers ICE candidates (`stun:stun.l.google.com:19302`) and outputs a compact Base64 **Offer Code** embedding `{ sdp, bo, map }`.
  2. Guest pastes Offer Code (auto-applying Host's Best-of-N and Arena), generates an **Answer Code**, and sends it back.
  3. Host pastes Answer Code -> P2P connection established.
- **Authority & Sync**:
  - **Host** runs the authoritative 60Hz simulation (hit-reg, grenades, zone damage, round transitions) and broadcasts state snapshots (including player-tagged `AudioEvent`s and `@P0`/`@P1` killfeed tokens translated per viewer in `lib.rs`) at up to 60Hz.
  - **Guest** sends input packets (`WASD`, yaw/pitch, fire, ADS, reload, utility, crouch, jump) every frame/tick, performs local camera/movement prediction (including Freeze-phase look), and smoothly reconciles remote player, projectile, recoil, hitmarker, and damage-direction states.
- **Player vs AI Mode**:
  - Full 1v1 Best-of-N matches against a tactical AI opponent running in the Rust/WASM simulation (selectable difficulty: **Easy**, **Medium**, **Hard**).
  - The AI receives the **exact same preassigned loadout**, steers around obstacles/doorways with 3-ray whisker probes, moves inward to stay inside the receding Blue Zone, respects Jungle bush stealth unless within `5.5m` or the player just fired, peeks/strafe-shoots when it has line of sight, reloads, and throws utility (Frag/Smoke/Flash).
- **Local Practice / Range Mode**:
  - Single-player range mode to test weapons, movement, utility, and the receding zone freely.

---

## 6. Controls & HUD

### Controls
- `W A S D`: Move
- `Shift`: Sprint
- `C` / `Ctrl`: Crouch
- `Space`: Jump
- `Mouse`: Look (Pointer Lock)
- `Left Click`: Fire
- `Right Click`: Aim Down Sights (ADS)
- `1` / `2` / `Scroll`: Primary / Secondary
- `G` / `3`: Throw Utility
- `R`: Reload
- `Tab`: Scoreboard / Loadout Info

### HUD Elements
- **Top Center**: Round Score (`YOU 1 - 0 OPP`), Round Timer, Zone Phase & Shrink Countdown.
- **Bottom Left**: Health bar (`100 HP`), Zone warning indicator when outside circle, `HIDDEN IN BUSH` stealth indicator (+ subtle green edge vignette) when concealed in Jungle foliage.
- **Bottom Right**: Current Weapon name, Ammo (`30 / 90`), Secondary & Utility icons.
- **Center**: Dynamic Crosshair (expands with movement/recoil, hides/tightens on ADS), Hitmarkers (white body, red headshot), Damage direction indicator, `Tab` Scoreboard & Active Loadout overlay.
- **Top Right**: Compact Killfeed / Round Events, FPS badge, and Ping (`RTT ms`, shown in P2P mode).
- **Mini-Radar (Top Left)**: Per-map terrain styling showing cover, room layouts (Urban omits overhead roofs), bush clusters & tree trunks (Jungle), player position, facing direction, and current + next Blue Zone circles.

---

## 7. Implementation Milestones

1. **Milestone 1 — Project & 3D Engine Core**: `Cargo.toml`, `wasm-pack` build, WebGL2 renderer, symmetric 3D arena, FPS camera, movement & AABB collision.
2. **Milestone 2 — Gunplay & Audio**: Loadout presets, raycast hit-reg, tracers, muzzle flash, first-person weapon viewmodel, opponent 3D character model, WebAudio procedural SFX.
3. **Milestone 3 — Utility & Receding Zone**: Frag/Smoke/Flashbang physics & VFX, multi-phase Blue Zone cylinder & damage ticks.
4. **Milestone 4 — Match Loop, AI & Practice Mode**: Configurable Best of N state machine, loadout rotation, tactical AI (Easy/Medium/Hard), HUD, mini-radar, `Tab` scoreboard, solo practice mode.
5. **Milestone 5 — Serverless WebRTC P2P**: Offer/Answer copy-paste UI with map & Best-of-N sync, dual unreliable/reliable DataChannels, RTT ping, synchronized rematch, Host-authoritative sync + Guest prediction/reconciliation, viewer-relative audio & killfeed.
6. **Milestone 6 — Multi-Map Expansion, Verification & Deploy**: Urban Building (multi-room interior + atrium) and Jungle Ruins (tree cover + hideable bushes + AI stealth), Rust unit tests, headless Chromium WebGL2 & two-tab WebRTC verification, `README.md`, and GitHub Pages CI/CD workflow.
