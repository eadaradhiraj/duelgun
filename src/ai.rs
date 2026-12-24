use serde::{Deserialize, Serialize};

use crate::map::ArenaMap;
use crate::math::{dir_from_yaw_pitch, wrap_angle, Rng, Vec3};
use crate::sim::{PlayerInput, PlayerState};
use crate::utility::SmokeCloud;
use crate::zone::ZoneState;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiDifficulty {
    Easy,
    Medium,
    Hard,
}

pub struct AiBrain {
    pub difficulty: AiDifficulty,
    strafe_dir: f32,
    strafe_timer: f32,
    burst_timer: f32,
    utility_used: bool,
    waypoint: Vec3,
    waypoint_timer: f32,
}

impl AiBrain {
    pub fn new(difficulty: AiDifficulty) -> Self {
        Self {
            difficulty,
            strafe_dir: 1.0,
            strafe_timer: 0.8,
            burst_timer: 0.0,
            utility_used: false,
            waypoint: Vec3::zero(),
            waypoint_timer: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.strafe_timer = 0.8;
        self.burst_timer = 0.0;
        self.utility_used = false;
        self.waypoint = Vec3::zero();
        self.waypoint_timer = 0.0;
    }

    pub fn think(
        &mut self,
        map: &ArenaMap,
        me: &PlayerState,
        target: &PlayerState,
        zone: &ZoneState,
        smokes: &[SmokeCloud],
        dt: f32,
        rng: &mut Rng,
    ) -> PlayerInput {
        let mut inp = PlayerInput::default();
        if !me.alive || !target.alive {
            return inp;
        }

        self.strafe_timer -= dt;
        if self.strafe_timer <= 0.0 {
            self.strafe_timer = rng.range(0.45, 1.35);
            self.strafe_dir = if rng.next_f32() > 0.5 { 1.0 } else { -1.0 };
        }

        self.waypoint_timer -= dt;
        if self.waypoint_timer <= 0.0 {
            self.waypoint_timer = rng.range(1.6, 3.2);
            let r = (zone.radius * 0.65).max(2.0);
            let angle = rng.range(0.0, core::f32::consts::TAU);
            self.waypoint = Vec3::new(
                zone.center_x + angle.cos() * r * 0.6,
                0.0,
                zone.center_z + angle.sin() * r * 0.6,
            );
        }

        let my_eye = me.eye_pos();
        let target_eye = target.eye_pos();
        let to_target = target_eye.sub(my_eye);
        let dist = to_target.len().max(0.1);
        let dir_to_target = to_target.scale(1.0 / dist);

        // Check clear line of sight (arena walls + smoke clouds + bush stealth)
        let wall_blocked = map.raycast(my_eye, dir_to_target, dist).is_some();
        let smoke_blocked = smokes.iter().any(|s| s.blocks_los(my_eye, target_eye));
        let bush_hidden = map.is_concealed(target.pos) && dist > 5.5 && target.muzzle_flash <= 0.0;
        let has_los = !wall_blocked && !smoke_blocked && !bush_hidden && me.flash_blind < 0.35;

        // Desired aim toward target or movement waypoint
        let aim_vec = if has_los {
            to_target
        } else {
            self.waypoint.sub(me.pos)
        };
        let desired_yaw = aim_vec.x.atan2(-aim_vec.z);
        let desired_pitch = (aim_vec.y / aim_vec.len().max(0.1)).clamp(-0.9, 0.9).asin();

        let turn_rate = match self.difficulty {
            AiDifficulty::Easy => 3.5,
            AiDifficulty::Medium => 6.0,
            AiDifficulty::Hard => 10.5,
        };
        let dyaw = wrap_angle(desired_yaw - me.yaw);
        let dpitch = desired_pitch - me.pitch;
        inp.yaw = me.yaw + dyaw.clamp(-turn_rate * dt, turn_rate * dt);
        inp.pitch = me.pitch + dpitch.clamp(-turn_rate * dt, turn_rate * dt);

        // Zone priority: if near or outside Blue Zone, sprint toward zone center
        let zone_dist = ((me.pos.x - zone.center_x).powi(2) + (me.pos.z - zone.center_z).powi(2)).sqrt();
        if zone_dist > zone.radius * 0.85 {
            let to_center = Vec3::new(zone.center_x - me.pos.x, 0.0, zone.center_z - me.pos.z).norm();
            let fwd = Vec3::new(inp.yaw.sin(), 0.0, -inp.yaw.cos());
            let right = Vec3::new(inp.yaw.cos(), 0.0, inp.yaw.sin());
            inp.move_fwd = to_center.dot(fwd);
            inp.move_right = to_center.dot(right);
            inp.sprint = true;
        } else if has_los {
            // Tactical combat strafe
            inp.move_right = self.strafe_dir * 0.85;
            if dist > 22.0 {
                inp.move_fwd = 0.6;
            } else if dist < 6.0 {
                inp.move_fwd = -0.6;
            }
            inp.ads = dist > 10.0;
        } else {
            // Advance toward waypoint with lightweight obstacle-avoidance whiskers
            let to_wp = self.waypoint.sub(me.pos);
            let mut wp_dir = Vec3::new(to_wp.x, 0.0, to_wp.z).norm();
            let probe = me.pos.add(Vec3::new(0.0, 1.0, 0.0));
            if map.raycast(probe, wp_dir, 2.6).is_some() {
                let left = Vec3::new(wp_dir.z, 0.0, -wp_dir.x);
                let right = Vec3::new(-wp_dir.z, 0.0, wp_dir.x);
                let l_clear = map.raycast(probe, left, 3.8).map(|(d, _)| d).unwrap_or(3.8);
                let r_clear = map.raycast(probe, right, 3.8).map(|(d, _)| d).unwrap_or(3.8);
                wp_dir = if l_clear >= r_clear { left } else { right };
            }
            let fwd = Vec3::new(inp.yaw.sin(), 0.0, -inp.yaw.cos());
            let right = Vec3::new(inp.yaw.cos(), 0.0, inp.yaw.sin());
            inp.move_fwd = wp_dir.dot(fwd);
            inp.move_right = wp_dir.dot(right);
            inp.sprint = dist > 16.0;
        }

        // Reload if empty
        let slot = me.slot as usize;
        if me.ammo[slot] == 0 && me.reserve[slot] > 0 {
            inp.reload = true;
        }

        // Throw utility once when mid-range & facing target
        if !self.utility_used && me.util_count > 0 && dist < 24.0 && dist > 7.0 && dyaw.abs() < 0.35 && has_los {
            inp.throw_util = true;
            self.utility_used = true;
        }

        // Fire when aimed close enough
        let aim_tol = match self.difficulty {
            AiDifficulty::Easy => 0.20,
            AiDifficulty::Medium => 0.11,
            AiDifficulty::Hard => 0.055,
        };
        let look = dir_from_yaw_pitch(inp.yaw, inp.pitch);
        let align = look.dot(dir_to_target);
        if has_los && align > (1.0 - aim_tol) && me.reload_timer <= 0.0 {
            self.burst_timer += dt;
            let fire_duty = match self.difficulty {
                AiDifficulty::Easy => (self.burst_timer % 1.1) < 0.35,
                AiDifficulty::Medium => (self.burst_timer % 0.85) < 0.50,
                AiDifficulty::Hard => (self.burst_timer % 0.65) < 0.55,
            };
            // For semi-auto weapons, pulse fire
            if me.active_weapon_spec().auto_fire {
                inp.fire = fire_duty;
            } else {
                inp.fire = fire_duty && !me.prev_fire;
            }
        }

        inp
    }
}
