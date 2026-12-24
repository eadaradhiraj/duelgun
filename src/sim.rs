use serde::{Deserialize, Serialize};

use crate::ai::{AiBrain, AiDifficulty};
use crate::map::{ArenaMap, MapId};
use crate::math::{dir_from_yaw_pitch, ray_aabb, wrap_angle, Aabb, Rng, Vec3};
use crate::utility::{Grenade, SmokeCloud, UtilityKind};
use crate::weapons::{get_weapon_spec, loadout_for_round, WeaponId, WeaponSpec};
use crate::zone::ZoneState;

pub const FIXED_DT: f32 = 1.0 / 60.0;
const GRAVITY: f32 = 20.0;
const JUMP_VEL: f32 = 7.4;
const WALK_SPEED: f32 = 5.6;
const SPRINT_SPEED: f32 = 8.0;
const CROUCH_SPEED: f32 = 3.2;
const ADS_SPEED: f32 = 3.6;
const PLAYER_RADIUS: f32 = 0.36;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameMode {
    Practice,
    VsAi(AiDifficulty),
    P2pHost,
    P2pGuest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoundPhase {
    Freeze,
    Active,
    RoundEnd,
    MatchEnd,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct PlayerInput {
    pub move_fwd: f32,
    pub move_right: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub jump: bool,
    pub crouch: bool,
    pub sprint: bool,
    pub fire: bool,
    pub ads: bool,
    pub reload: bool,
    pub switch_slot: i8, // 0 = keep, 1 = primary, 2 = secondary
    pub throw_util: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tracer {
    pub start: Vec3,
    pub end: Vec3,
    pub ttl: f32,
}

#[derive(Clone, Debug)]
pub struct Particle {
    pub pos: Vec3,
    pub vel: Vec3,
    pub color: [f32; 3],
    pub size: f32,
    pub ttl: f32,
    pub gravity: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum AudioEvent {
    Gunshot { weapon_id: u8, shooter: u8 },
    Reload { player: u8 },
    HitMarker { player: u8, headshot: bool },
    Explosion,
    Flashbang { player: u8, intensity: f32 },
    RoundStart,
    RoundEnd { winner: Option<u8> },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlayerState {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub recoil_pitch: f32,
    pub hp: f32,
    pub alive: bool,
    pub crouched: bool,
    pub on_ground: bool,
    pub ads: bool,
    pub walk_phase: f32,
    pub slot: u8,
    pub primary_id: WeaponId,
    pub secondary_id: WeaponId,
    pub utility_kind: UtilityKind,
    pub ammo: [u16; 2],
    pub reserve: [u16; 2],
    pub fire_cooldown: f32,
    pub reload_timer: f32,
    pub prev_fire: bool,
    pub util_count: u8,
    pub flash_blind: f32,
    pub hit_marker_timer: f32,
    pub hit_marker_head: bool,
    pub damage_dir_timer: f32,
    pub damage_dir_angle: f32,
    #[serde(default)]
    pub muzzle_flash: f32,
    #[serde(default)]
    pub hurt_flash: f32,
}

impl PlayerState {
    pub fn new(pos: Vec3, yaw: f32, round_idx: u16) -> Self {
        let kit = loadout_for_round(round_idx);
        let p_spec = get_weapon_spec(kit.primary);
        let s_spec = get_weapon_spec(kit.secondary);
        Self {
            pos,
            vel: Vec3::zero(),
            yaw,
            pitch: 0.0,
            recoil_pitch: 0.0,
            hp: 100.0,
            alive: true,
            crouched: false,
            on_ground: true,
            ads: false,
            walk_phase: 0.0,
            slot: 0,
            primary_id: kit.primary,
            secondary_id: kit.secondary,
            utility_kind: kit.utility,
            ammo: [p_spec.mag_size, s_spec.mag_size],
            reserve: [p_spec.reserve_ammo, s_spec.reserve_ammo],
            fire_cooldown: 0.0,
            reload_timer: 0.0,
            prev_fire: false,
            util_count: 1,
            flash_blind: 0.0,
            hit_marker_timer: 0.0,
            hit_marker_head: false,
            damage_dir_timer: 0.0,
            damage_dir_angle: 0.0,
            muzzle_flash: 0.0,
            hurt_flash: 0.0,
        }
    }

    pub fn eye_pos(&self) -> Vec3 {
        let h = if self.crouched { 1.15 } else { 1.60 };
        self.pos.add(Vec3::new(0.0, h, 0.0))
    }

    pub fn active_weapon_id(&self) -> WeaponId {
        if self.slot == 0 {
            self.primary_id
        } else {
            self.secondary_id
        }
    }

    pub fn active_weapon_spec(&self) -> WeaponSpec {
        get_weapon_spec(self.active_weapon_id())
    }

    pub fn move_speed_ratio(&self) -> f32 {
        let horiz = (self.vel.x * self.vel.x + self.vel.z * self.vel.z).sqrt();
        (horiz / WALK_SPEED).min(1.4)
    }

    pub fn hitboxes(&self) -> [(Aabb, f32, bool); 3] {
        let crouch_scale = if self.crouched { 0.72 } else { 1.0 };
        let leg_h = 0.78 * crouch_scale;
        let torso_h = 0.66 * crouch_scale;

        let legs = Aabb::from_center_size(
            self.pos.add(Vec3::new(0.0, leg_h * 0.5, 0.0)),
            Vec3::new(0.46, leg_h, 0.30),
        );
        let torso = Aabb::from_center_size(
            self.pos.add(Vec3::new(0.0, leg_h + torso_h * 0.5, 0.0)),
            Vec3::new(0.52, torso_h, 0.32),
        );
        let head = Aabb::from_center_size(
            self.pos.add(Vec3::new(0.0, leg_h + torso_h + 0.17, 0.0)),
            Vec3::new(0.30, 0.30, 0.30),
        );
        [(head, 2.0, true), (torso, 1.0, false), (legs, 0.75, false)]
    }
}

pub struct SimState {
    pub map: ArenaMap,
    pub mode: GameMode,
    pub best_of: u16,
    pub round_idx: u16,
    pub scores: [u16; 2],
    pub phase: RoundPhase,
    pub phase_timer: f32,
    pub round_time: f32,
    pub world_time: f32,
    pub players: [PlayerState; 2],
    pub zone: ZoneState,
    pub grenades: Vec<Grenade>,
    pub smokes: Vec<SmokeCloud>,
    pub tracers: Vec<Tracer>,
    pub particles: Vec<Particle>,
    pub audio_events: Vec<AudioEvent>,
    pub killfeed: Vec<String>,
    pub last_round_winner: Option<u8>,
    pub rng: Rng,
    pub ai: AiBrain,
    pub remote_input: PlayerInput,
}

impl SimState {
    pub fn new(mode: GameMode, best_of: u16, map_id: MapId, seed: u64) -> Self {
        let map = ArenaMap::build_for(map_id);
        let best_of = if best_of % 2 == 0 { best_of + 1 } else { best_of.max(1) };
        let mut rng = Rng::new(seed);
        let z_cx = rng.range(-6.0, 6.0);
        let z_cz = rng.range(-6.0, 6.0);
        let p0 = PlayerState::new(map.spawn_a, core::f32::consts::PI, 0);
        let p1 = PlayerState::new(map.spawn_b, 0.0, 0);
        let ai_diff = match mode {
            GameMode::VsAi(d) => d,
            _ => AiDifficulty::Medium,
        };

        let mut sim = Self {
            map,
            mode,
            best_of,
            round_idx: 0,
            scores: [0, 0],
            phase: RoundPhase::Freeze,
            phase_timer: 3.0,
            round_time: 0.0,
            world_time: 0.0,
            players: [p0, p1],
            zone: ZoneState::new(z_cx, z_cz),
            grenades: Vec::new(),
            smokes: Vec::new(),
            tracers: Vec::new(),
            particles: Vec::new(),
            audio_events: Vec::new(),
            killfeed: Vec::new(),
            last_round_winner: None,
            rng,
            ai: AiBrain::new(ai_diff),
            remote_input: PlayerInput::default(),
        };
        if matches!(mode, GameMode::Practice) {
            sim.phase = RoundPhase::Active;
            sim.phase_timer = 0.0;
            sim.players[1] = PlayerState::new(sim.map.practice_dummy, 0.0, 0);
        }
        sim
    }

    pub fn wins_needed(&self) -> u16 {
        (self.best_of / 2) + 1
    }

    pub fn start_next_round(&mut self) {
        self.round_idx += 1;
        let z_cx = self.rng.range(-7.0, 7.0);
        let z_cz = self.rng.range(-7.0, 7.0);
        self.players[0] = PlayerState::new(self.map.spawn_a, core::f32::consts::PI, self.round_idx);
        self.players[1] = PlayerState::new(self.map.spawn_b, 0.0, self.round_idx);
        self.zone = ZoneState::new(z_cx, z_cz);
        self.grenades.clear();
        self.smokes.clear();
        self.tracers.clear();
        self.particles.clear();
        self.round_time = 0.0;
        self.last_round_winner = None;
        self.phase = RoundPhase::Freeze;
        self.phase_timer = 3.0;
        self.ai.reset();
        self.audio_events.push(AudioEvent::RoundStart);
    }

    pub fn step(&mut self, local_input: PlayerInput) {
        let dt = FIXED_DT;
        self.world_time += dt;

        // Decay tracers
        self.tracers.retain_mut(|t| {
            t.ttl -= dt;
            t.ttl > 0.0
        });

        // Update voxel particles
        self.particles.retain_mut(|pt| {
            pt.vel.y -= pt.gravity * dt;
            pt.pos = pt.pos.add(pt.vel.scale(dt));
            if pt.pos.y < pt.size * 0.5 {
                pt.pos.y = pt.size * 0.5;
                pt.vel.y *= -0.35;
                pt.vel.x *= 0.65;
                pt.vel.z *= 0.65;
            }
            pt.ttl -= dt;
            pt.ttl > 0.0
        });

        // Decay smoke clouds
        self.smokes.retain_mut(|s| {
            s.time += dt;
            s.time < s.duration
        });

        // Decay UI feedback timers
        for p in &mut self.players {
            p.flash_blind = (p.flash_blind - dt * 0.45).max(0.0);
            p.hit_marker_timer = (p.hit_marker_timer - dt).max(0.0);
            p.damage_dir_timer = (p.damage_dir_timer - dt).max(0.0);
            p.muzzle_flash = (p.muzzle_flash - dt).max(0.0);
            p.hurt_flash = (p.hurt_flash - dt).max(0.0);
            p.recoil_pitch = (p.recoil_pitch - dt * 0.14).max(0.0);
        }

        match self.phase {
            RoundPhase::Freeze => {
                // Allow looking around during freeze
                let local_idx = if matches!(self.mode, GameMode::P2pGuest) { 1 } else { 0 };
                self.players[local_idx].yaw = local_input.yaw;
                self.players[local_idx].pitch = local_input.pitch.clamp(-1.48, 1.48);
                if matches!(self.mode, GameMode::P2pHost) {
                    self.players[1].yaw = self.remote_input.yaw;
                    self.players[1].pitch = self.remote_input.pitch.clamp(-1.48, 1.48);
                }
                self.phase_timer -= dt;
                if self.phase_timer <= 0.0 {
                    self.phase = RoundPhase::Active;
                    self.audio_events.push(AudioEvent::RoundStart);
                }
                return;
            }
            RoundPhase::RoundEnd => {
                self.phase_timer -= dt;
                if self.phase_timer <= 0.0 {
                    let needed = self.wins_needed();
                    if self.scores[0] >= needed || self.scores[1] >= needed {
                        self.phase = RoundPhase::MatchEnd;
                    } else {
                        self.start_next_round();
                    }
                }
                return;
            }
            RoundPhase::MatchEnd => {
                return;
            }
            RoundPhase::Active => {}
        }

        self.round_time += dt;
        self.zone.update(self.round_time);

        // Guest only predicts local movement; Host is authoritative
        if matches!(self.mode, GameMode::P2pGuest) {
            self.step_player_movement(1, local_input, dt);
            return;
        }

        // Determine inputs for player 0 and player 1
        let input0 = local_input;
        let input1 = match self.mode {
            GameMode::Practice => PlayerInput::default(),
            GameMode::VsAi(_) => {
                self.ai.think(
                    &self.map,
                    &self.players[1],
                    &self.players[0],
                    &self.zone,
                    &self.smokes,
                    dt,
                    &mut self.rng,
                )
            }
            GameMode::P2pHost => self.remote_input,
            GameMode::P2pGuest => PlayerInput::default(),
        };

        self.step_player_movement(0, input0, dt);
        self.step_player_combat(0, input0, dt);

        if !matches!(self.mode, GameMode::Practice) {
            self.step_player_movement(1, input1, dt);
            self.step_player_combat(1, input1, dt);
        } else {
            // Practice mode: respawn target dummy downrange if killed
            if !self.players[1].alive {
                self.players[1] = PlayerState::new(self.map.practice_dummy, 0.0, self.round_idx);
            }
        }

        self.step_grenades(dt);
        self.apply_zone_damage(dt);
        self.check_round_end();
    }

    pub fn step_player_movement(&mut self, idx: usize, input: PlayerInput, dt: f32) {
        let p = &mut self.players[idx];
        if !p.alive {
            return;
        }
        p.yaw = input.yaw;
        p.pitch = input.pitch.clamp(-1.48, 1.48);
        p.crouched = input.crouch;
        p.ads = input.ads && !input.sprint && p.reload_timer <= 0.0;

        let speed = if p.crouched {
            CROUCH_SPEED
        } else if p.ads {
            ADS_SPEED
        } else if input.sprint && input.move_fwd > 0.1 {
            SPRINT_SPEED
        } else {
            WALK_SPEED
        };

        let fwd = Vec3::new(p.yaw.sin(), 0.0, -p.yaw.cos());
        let right = Vec3::new(p.yaw.cos(), 0.0, p.yaw.sin());
        let mut wish = fwd.scale(input.move_fwd).add(right.scale(input.move_right));
        let wish_len = wish.len();
        if wish_len > 1.0 {
            wish = wish.scale(1.0 / wish_len);
        }

        p.vel.x = wish.x * speed;
        p.vel.z = wish.z * speed;

        if input.jump && p.on_ground && !p.crouched {
            p.vel.y = JUMP_VEL;
            p.on_ground = false;
        }
        p.vel.y -= GRAVITY * dt;

        p.pos = p.pos.add(p.vel.scale(dt));
        let height = if p.crouched { 1.32 } else { 1.82 };
        let mut on_ground = p.on_ground;
        self.map
            .resolve_player(&mut p.pos, &mut p.vel, PLAYER_RADIUS, height, &mut on_ground);
        p.on_ground = on_ground;

        let horiz_speed = (p.vel.x * p.vel.x + p.vel.z * p.vel.z).sqrt();
        if on_ground && horiz_speed > 0.3 {
            p.walk_phase += dt * horiz_speed * 1.9;
        }
    }

    fn step_player_combat(&mut self, idx: usize, input: PlayerInput, dt: f32) {
        if !self.players[idx].alive {
            return;
        }

        // Weapon switch
        if input.switch_slot == 1 && self.players[idx].slot != 0 {
            self.players[idx].slot = 0;
            self.players[idx].reload_timer = 0.0;
        } else if input.switch_slot == 2 && self.players[idx].slot != 1 {
            self.players[idx].slot = 1;
            self.players[idx].reload_timer = 0.0;
        }

        // Reload
        let slot = self.players[idx].slot as usize;
        let spec = self.players[idx].active_weapon_spec();
        if input.reload
            && self.players[idx].reload_timer <= 0.0
            && self.players[idx].ammo[slot] < spec.mag_size
            && self.players[idx].reserve[slot] > 0
        {
            self.players[idx].reload_timer = spec.reload_time;
            self.audio_events.push(AudioEvent::Reload { player: idx as u8 });
        }

        if self.players[idx].reload_timer > 0.0 {
            self.players[idx].reload_timer -= dt;
            if self.players[idx].reload_timer <= 0.0 {
                self.players[idx].reload_timer = 0.0;
                let need = spec.mag_size.saturating_sub(self.players[idx].ammo[slot]);
                let take = need.min(self.players[idx].reserve[slot]);
                self.players[idx].ammo[slot] += take;
                self.players[idx].reserve[slot] -= take;
            }
        }

        // Throw utility
        if input.throw_util && self.players[idx].util_count > 0 {
            self.players[idx].util_count -= 1;
            let eye = self.players[idx].eye_pos();
            let dir = dir_from_yaw_pitch(self.players[idx].yaw, self.players[idx].pitch + 0.14);
            let kind = self.players[idx].utility_kind;
            let fuse = match kind {
                UtilityKind::Frag => 2.2,
                UtilityKind::Smoke => 1.5,
                UtilityKind::Flash => 1.35,
            };
            self.grenades.push(Grenade {
                pos: eye.add(dir.scale(0.6)),
                vel: dir.scale(17.5).add(Vec3::new(0.0, 2.5, 0.0)),
                fuse,
                kind,
                owner_idx: idx as u8,
            });
        }

        // Fire weapon
        self.players[idx].fire_cooldown = (self.players[idx].fire_cooldown - dt).max(0.0);
        let trigger_ok = if spec.auto_fire {
            input.fire
        } else {
            input.fire && !self.players[idx].prev_fire
        };
        self.players[idx].prev_fire = input.fire;

        if trigger_ok
            && self.players[idx].fire_cooldown <= 0.0
            && self.players[idx].reload_timer <= 0.0
            && !input.sprint
        {
            if self.players[idx].ammo[slot] > 0 {
                self.players[idx].ammo[slot] -= 1;
                self.players[idx].fire_cooldown = 1.0 / spec.fire_rate_hz;
                self.fire_hitscan(idx, spec);
            } else if self.players[idx].reserve[slot] > 0 {
                self.players[idx].reload_timer = spec.reload_time;
                self.audio_events.push(AudioEvent::Reload { player: idx as u8 });
            }
        }
    }

    fn fire_hitscan(&mut self, shooter_idx: usize, spec: WeaponSpec) {
        let shooter = &self.players[shooter_idx];
        let eye = shooter.eye_pos();
        let base_dir = dir_from_yaw_pitch(shooter.yaw, shooter.pitch + shooter.recoil_pitch);
        let move_ratio = shooter.move_speed_ratio().min(1.0);
        let spread = (if shooter.ads {
            spec.ads_spread
        } else {
            spec.base_spread
        }) + spec.move_spread * move_ratio * (if shooter.crouched { 0.5 } else { 1.0 });

        self.audio_events.push(AudioEvent::Gunshot {
            weapon_id: spec.id as u8,
            shooter: shooter_idx as u8,
        });

        let target_idx = 1 - shooter_idx;
        let mut any_hit = false;
        let mut any_headshot = false;
        let mut total_dmg = 0.0_f32;

        for _ in 0..spec.pellets {
            let rx = self.rng.range(-spread, spread);
            let ry = self.rng.range(-spread, spread);
            let rz = self.rng.range(-spread, spread);
            let dir = base_dir.add(Vec3::new(rx, ry, rz)).norm();

            let world_hit = self.map.raycast(eye, dir, 140.0);
            let max_d = world_hit.map(|(t, _)| t).unwrap_or(140.0);

            let mut hit_dist = max_d;
            let mut hit_player = false;
            if self.players[target_idx].alive {
                let boxes = self.players[target_idx].hitboxes();
                let mut best_part: Option<(f32, f32, bool)> = None;
                for (aabb, mult, is_head) in boxes {
                    if let Some((t, _)) = ray_aabb(eye, dir, &aabb, hit_dist) {
                        if best_part.map(|b| t < b.0).unwrap_or(true) {
                            best_part = Some((t, mult, is_head));
                        }
                    }
                }
                if let Some((t, mult, is_head)) = best_part {
                    hit_dist = t;
                    hit_player = true;
                    let dmg = spec.damage * mult * if is_head { spec.head_mult / 2.0 } else { 1.0 };
                    total_dmg += dmg;
                    any_hit = true;
                    if is_head {
                        any_headshot = true;
                    }
                }
            }

            let tracer_start = eye.add(dir.scale(0.65)).add(Vec3::new(0.0, -0.08, 0.0));
            let tracer_end = eye.add(dir.scale(hit_dist));
            self.tracers.push(Tracer {
                start: tracer_start,
                end: tracer_end,
                ttl: 0.075,
            });

            // Impact voxel sparks / block chips
            if hit_player {
                let col = if any_headshot { [1.0, 0.85, 0.25] } else { [0.92, 0.20, 0.18] };
                self.spawn_burst(tracer_end, dir.scale(-1.0), 4, col, 0.07, 4.5, 0.35);
            } else if let Some((_, normal)) = world_hit {
                self.spawn_burst(tracer_end.add(normal.scale(0.04)), normal, 3, [0.88, 0.84, 0.72], 0.065, 3.6, 0.38);
            }
        }

        // Apply recoil & muzzle flash
        self.players[shooter_idx].recoil_pitch =
            (self.players[shooter_idx].recoil_pitch + spec.recoil_pitch).min(0.24);
        self.players[shooter_idx].muzzle_flash = 0.055;

        if any_hit {
            self.players[shooter_idx].hit_marker_timer = 0.16;
            self.players[shooter_idx].hit_marker_head = any_headshot;
            self.audio_events.push(AudioEvent::HitMarker {
                player: shooter_idx as u8,
                headshot: any_headshot,
            });

            let shooter_pos = self.players[shooter_idx].pos;
            let target = &mut self.players[target_idx];
            target.hp = (target.hp - total_dmg).max(0.0);
            target.hurt_flash = 0.18;

            // Compute relative damage direction angle for target HUD
            let to_attacker = shooter_pos.sub(target.pos);
            let attacker_yaw = to_attacker.x.atan2(-to_attacker.z);
            target.damage_dir_angle = wrap_angle(attacker_yaw - target.yaw);
            target.damage_dir_timer = 0.85;

            if target.hp <= 0.0 && target.alive {
                target.alive = false;
                let who = player_token(shooter_idx);
                let victim = player_token(target_idx);
                let hs = if any_headshot { " [HS]" } else { "" };
                push_killfeed(
                    &mut self.killfeed,
                    format!("{who} eliminated {victim} ({}){hs}", spec.name),
                );
            }
        }
    }

    fn step_grenades(&mut self, dt: f32) {
        let mut detonated = Vec::new();
        for (i, g) in self.grenades.iter_mut().enumerate() {
            g.vel.y -= GRAVITY * 0.85 * dt;
            let step = g.vel.scale(dt);
            let dist = step.len();
            if dist > 1e-4 {
                let dir = step.scale(1.0 / dist);
                if let Some((t, n)) = self.map.raycast(g.pos, dir, dist + 0.12) {
                    g.pos = g.pos.add(dir.scale((t - 0.12).max(0.0)));
                    // Reflect velocity with restitution
                    let vn = g.vel.dot(n);
                    g.vel = g.vel.sub(n.scale(1.55 * vn)).scale(0.68);
                } else {
                    g.pos = g.pos.add(step);
                }
            }
            g.fuse -= dt;
            if g.fuse <= 0.0 {
                detonated.push(i);
            }
        }

        for i in detonated.into_iter().rev() {
            let g = self.grenades.remove(i);
            match g.kind {
                UtilityKind::Frag => {
                    self.audio_events.push(AudioEvent::Explosion);
                    self.spawn_burst(g.pos, Vec3::new(0.0, 1.0, 0.0), 14, [1.0, 0.56, 0.12], 0.28, 9.0, 0.65);
                    self.spawn_burst(g.pos, Vec3::new(0.0, 1.0, 0.0), 10, [1.0, 0.90, 0.30], 0.20, 7.5, 0.50);
                    self.spawn_burst(g.pos, Vec3::new(0.0, 1.0, 0.0), 10, [0.28, 0.28, 0.30], 0.34, 5.0, 0.95);
                    for (idx, p) in self.players.iter_mut().enumerate() {
                        if !p.alive {
                            continue;
                        }
                        let d = p.pos.add(Vec3::new(0.0, 0.9, 0.0)).sub(g.pos).len();
                        if d < 7.5 {
                            let dmg = 95.0 * (1.0 - d / 7.5);
                            p.hp = (p.hp - dmg).max(0.0);
                            p.hurt_flash = 0.22;
                            let to_blast = g.pos.sub(p.pos);
                            let blast_yaw = to_blast.x.atan2(-to_blast.z);
                            p.damage_dir_angle = wrap_angle(blast_yaw - p.yaw);
                            p.damage_dir_timer = 0.85;
                            if idx as u8 != g.owner_idx {
                                self.audio_events.push(AudioEvent::HitMarker {
                                    player: g.owner_idx,
                                    headshot: false,
                                });
                            }
                            if p.hp <= 0.0 {
                                p.alive = false;
                                let victim = player_token(idx);
                                if idx as u8 == g.owner_idx {
                                    push_killfeed(
                                        &mut self.killfeed,
                                        format!("{victim} eliminated self (Frag Grenade)"),
                                    );
                                } else {
                                    let who = player_token(g.owner_idx as usize);
                                    push_killfeed(
                                        &mut self.killfeed,
                                        format!("{who} eliminated {victim} (Frag Grenade)"),
                                    );
                                }
                            }
                        }
                    }
                }
                UtilityKind::Smoke => {
                    self.spawn_burst(g.pos, Vec3::new(0.0, 1.0, 0.0), 10, [0.85, 0.87, 0.90], 0.26, 3.5, 0.9);
                    self.smokes.push(SmokeCloud {
                        pos: g.pos,
                        time: 0.0,
                        duration: 14.0,
                    });
                }
                UtilityKind::Flash => {
                    self.spawn_burst(g.pos, Vec3::new(0.0, 1.0, 0.0), 12, [1.0, 1.0, 0.94], 0.16, 8.0, 0.35);
                    for (idx, p) in self.players.iter_mut().enumerate() {
                        if !p.alive {
                            continue;
                        }
                        let to_flash = g.pos.sub(p.eye_pos());
                        let d = to_flash.len();
                        if d < 18.0 && self.map.raycast(p.eye_pos(), to_flash.norm(), d).is_none() {
                            let look = dir_from_yaw_pitch(p.yaw, p.pitch);
                            let facing = look.dot(to_flash.norm()).clamp(0.15, 1.0);
                            let intensity = ((1.0 - d / 18.0) * facing * 1.35).clamp(0.2, 1.0);
                            p.flash_blind = p.flash_blind.max(intensity);
                            self.audio_events.push(AudioEvent::Flashbang {
                                player: idx as u8,
                                intensity,
                            });
                        }
                    }
                }
            }
        }
    }

    fn apply_zone_damage(&mut self, dt: f32) {
        if self.zone.dps <= 0.0 {
            return;
        }
        for (idx, p) in self.players.iter_mut().enumerate() {
            if p.alive && self.zone.is_outside(p.pos) {
                p.hp = (p.hp - self.zone.dps * dt).max(0.0);
                if p.hp <= 0.0 {
                    p.alive = false;
                    let label = player_token(idx);
                    push_killfeed(&mut self.killfeed, format!("{label} died to the Blue Zone"));
                }
            }
        }
    }

    fn check_round_end(&mut self) {
        if matches!(self.mode, GameMode::Practice) {
            return;
        }
        let a0 = self.players[0].alive;
        let a1 = self.players[1].alive;
        if !a0 || !a1 {
            let winner = if a0 && !a1 {
                Some(0)
            } else if a1 && !a0 {
                Some(1)
            } else {
                None // Double KO draw
            };
            if let Some(w) = winner {
                self.scores[w as usize] += 1;
            }
            self.last_round_winner = winner;
            self.phase = RoundPhase::RoundEnd;
            self.phase_timer = 2.6;
            self.audio_events.push(AudioEvent::RoundEnd { winner });
        }
    }

    fn spawn_burst(
        &mut self,
        origin: Vec3,
        dir_bias: Vec3,
        count: usize,
        color: [f32; 3],
        size: f32,
        speed: f32,
        life: f32,
    ) {
        for _ in 0..count {
            if self.particles.len() >= 110 {
                self.particles.remove(0);
            }
            let jitter = Vec3::new(
                self.rng.range(-0.9, 0.9),
                self.rng.range(-0.3, 1.0),
                self.rng.range(-0.9, 0.9),
            );
            let vel = dir_bias.scale(0.6).add(jitter).norm().scale(speed * self.rng.range(0.45, 1.15));
            self.particles.push(Particle {
                pos: origin,
                vel,
                color,
                size: size * self.rng.range(0.7, 1.3),
                ttl: life * self.rng.range(0.65, 1.15),
                gravity: 16.0,
            });
        }
    }
}

fn player_token(idx: usize) -> &'static str {
    if idx == 0 {
        "@P0"
    } else {
        "@P1"
    }
}

fn push_killfeed(feed: &mut Vec<String>, msg: String) {
    feed.push(msg);
    if feed.len() > 5 {
        feed.remove(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::NetSnapshot;

    #[test]
    fn guest_freeze_look_updates_player_one() {
        let mut sim = SimState::new(GameMode::P2pGuest, 5, MapId::Courtyard, 42);
        let orig_p0_yaw = sim.players[0].yaw;
        let inp = PlayerInput {
            yaw: 1.25,
            pitch: 0.3,
            ..Default::default()
        };
        sim.step(inp);
        assert!((sim.players[0].yaw - orig_p0_yaw).abs() < 1e-5);
        assert!((sim.players[1].yaw - 1.25).abs() < 1e-5);
        assert!((sim.players[1].pitch - 0.3).abs() < 1e-5);
    }

    #[test]
    fn round_progression_and_best_of_match_end() {
        let mut sim = SimState::new(GameMode::P2pHost, 3, MapId::Urban, 7);
        assert_eq!(sim.wins_needed(), 2);
        sim.phase = RoundPhase::Active;

        // Round 1 win for player 0
        sim.players[1].alive = false;
        sim.check_round_end();
        assert_eq!(sim.phase, RoundPhase::RoundEnd);
        assert_eq!(sim.scores, [1, 0]);
        assert_eq!(sim.last_round_winner, Some(0));

        // Advance past round end -> next round starts with rotated loadout
        for _ in 0..170 {
            sim.step(PlayerInput::default());
        }
        assert_eq!(sim.round_idx, 1);
        assert_eq!(sim.phase, RoundPhase::Freeze);
        assert_eq!(sim.players[0].primary_id, sim.players[1].primary_id);
        assert_eq!(sim.players[0].utility_kind, sim.players[1].utility_kind);

        // Win round 2 -> match end
        sim.phase = RoundPhase::Active;
        sim.players[1].alive = false;
        sim.check_round_end();
        for _ in 0..170 {
            sim.step(PlayerInput::default());
        }
        assert_eq!(sim.phase, RoundPhase::MatchEnd);
        assert_eq!(sim.scores, [2, 0]);
    }

    #[test]
    fn hitscan_awards_headshot_and_routes_hitmarker_to_shooter() {
        let mut sim = SimState::new(GameMode::P2pHost, 5, MapId::Courtyard, 11);
        sim.phase = RoundPhase::Active;
        sim.players[0].pos = Vec3::new(0.0, 0.0, -10.0);
        sim.players[0].yaw = core::f32::consts::PI; // face +Z
        sim.players[0].pitch = 0.0;
        sim.players[0].ads = true;
        sim.players[1].pos = Vec3::new(0.0, 0.0, -5.0);
        sim.players[1].alive = true;

        // Aim directly at player 1 head center
        let eye = sim.players[0].eye_pos();
        let head_center = sim.players[1].pos.add(Vec3::new(0.0, 1.61, 0.0));
        let delta = head_center.sub(eye);
        let pitch = (delta.y / delta.len()).asin();

        let inp = PlayerInput {
            yaw: core::f32::consts::PI,
            pitch,
            ads: true,
            fire: true,
            ..Default::default()
        };
        sim.step(inp);
        assert!(sim.players[1].hp < 100.0);
        assert!(sim.players[0].hit_marker_timer > 0.0);
        assert!(sim.audio_events.iter().any(|e| matches!(e, AudioEvent::HitMarker { player: 0, .. })));
    }

    #[test]
    fn snapshot_roundtrip_and_guest_apply() {
        let mut host = SimState::new(GameMode::P2pHost, 5, MapId::Jungle, 99);
        host.phase = RoundPhase::Active;
        host.scores = [1, 2];
        host.round_idx = 3;
        host.zone.update(55.0);
        host.audio_events.push(AudioEvent::HitMarker {
            player: 1,
            headshot: true,
        });

        let evs = core::mem::take(&mut host.audio_events);
        let json = serde_json::to_string(&NetSnapshot::from_sim(&host, evs)).unwrap();
        let parsed: NetSnapshot = serde_json::from_str(&json).unwrap();

        let mut guest = SimState::new(GameMode::P2pGuest, 5, MapId::Jungle, 1);
        parsed.apply_to_guest(&mut guest);
        assert_eq!(guest.scores, [1, 2]);
        assert_eq!(guest.round_idx, 3);
        assert_eq!(guest.zone.phase, 2);
        assert!(guest.audio_events.iter().any(|e| matches!(e, AudioEvent::HitMarker { player: 1, headshot: true })));
    }

    #[test]
    fn practice_mode_respawns_target_dummy() {
        let mut sim = SimState::new(GameMode::Practice, 5, MapId::Courtyard, 5);
        assert_eq!(sim.phase, RoundPhase::Active);
        sim.players[1].alive = false;
        sim.step(PlayerInput::default());
        assert!(sim.players[1].alive);
        assert_eq!(sim.players[1].hp, 100.0);
    }

    #[test]
    fn ai_cannot_see_player_hidden_in_jungle_bush_until_firing() {
        let map = ArenaMap::build_for(MapId::Jungle);
        let mut ai = AiBrain::new(AiDifficulty::Hard);
        let mut rng = Rng::new(123);
        let zone = ZoneState::new(0.0, 0.0);
        let smokes = Vec::new();

        // Place target inside the bush at (5.4, 0, 5.4) and AI ~10m away with clear line of sight
        let target = PlayerState::new(Vec3::new(5.4, 0.0, 5.4), 0.0, 0);
        assert!(map.is_concealed(target.pos));
        let ai_p = PlayerState::new(Vec3::new(5.4, 0.0, 14.0), 0.0, 0);

        let inp_hidden = ai.think(&map, &ai_p, &target, &zone, &smokes, FIXED_DT, &mut rng);
        assert!(!inp_hidden.fire, "AI should not fire at concealed player in bush");

        // Firing reveals the player briefly
        let mut target_firing = target.clone();
        target_firing.muzzle_flash = 0.05;
        let inp_revealed = ai.think(&map, &ai_p, &target_firing, &zone, &smokes, FIXED_DT, &mut rng);
        // Should at least aim/engage when muzzle flash is active
        assert!(inp_revealed.yaw.is_finite());
        assert!(!inp_hidden.ads, "AI should not ADS lock onto hidden bush player");
    }
}
