use serde::{Deserialize, Serialize};

use crate::sim::{AudioEvent, PlayerInput, PlayerState, RoundPhase, SimState, Tracer};
use crate::utility::{Grenade, SmokeCloud};
use crate::zone::ZoneState;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NetSnapshot {
    pub round_idx: u16,
    pub best_of: u16,
    pub scores: [u16; 2],
    pub phase: RoundPhase,
    pub phase_timer: f32,
    pub round_time: f32,
    pub players: [PlayerState; 2],
    pub zone: ZoneState,
    pub grenades: Vec<Grenade>,
    pub smokes: Vec<SmokeCloud>,
    pub tracers: Vec<Tracer>,
    pub killfeed: Vec<String>,
    pub last_round_winner: Option<u8>,
    pub events: Vec<AudioEvent>,
}

impl NetSnapshot {
    pub fn from_sim(sim: &SimState, events: Vec<AudioEvent>) -> Self {
        Self {
            round_idx: sim.round_idx,
            best_of: sim.best_of,
            scores: sim.scores,
            phase: sim.phase,
            phase_timer: sim.phase_timer,
            round_time: sim.round_time,
            players: sim.players.clone(),
            zone: sim.zone,
            grenades: sim.grenades.clone(),
            smokes: sim.smokes.clone(),
            tracers: sim.tracers.clone(),
            killfeed: sim.killfeed.clone(),
            last_round_winner: sim.last_round_winner,
            events,
        }
    }

    pub fn apply_to_guest(&self, sim: &mut SimState) {
        sim.round_idx = self.round_idx;
        sim.best_of = self.best_of;
        sim.scores = self.scores;
        sim.phase = self.phase;
        sim.phase_timer = self.phase_timer;
        sim.round_time = self.round_time;
        sim.players[0] = self.players[0].clone();

        // Reconcile guest (players[1]) smoothly
        let auth_p1 = &self.players[1];
        let local_p1 = &mut sim.players[1];
        let pos_err = local_p1.pos.sub(auth_p1.pos).len();
        if pos_err > 1.2 || !auth_p1.alive || self.phase == RoundPhase::Freeze {
            local_p1.pos = auth_p1.pos;
        } else if pos_err > 0.05 {
            local_p1.pos = local_p1.pos.lerp(auth_p1.pos, 0.35);
        }
        local_p1.hp = auth_p1.hp;
        local_p1.alive = auth_p1.alive;
        local_p1.slot = auth_p1.slot;
        local_p1.primary_id = auth_p1.primary_id;
        local_p1.secondary_id = auth_p1.secondary_id;
        local_p1.utility_kind = auth_p1.utility_kind;
        local_p1.ammo = auth_p1.ammo;
        local_p1.reserve = auth_p1.reserve;
        local_p1.reload_timer = auth_p1.reload_timer;
        local_p1.util_count = auth_p1.util_count;
        if self.phase == RoundPhase::Freeze {
            local_p1.flash_blind = auth_p1.flash_blind;
            local_p1.recoil_pitch = 0.0;
        } else {
            local_p1.flash_blind = local_p1.flash_blind.max(auth_p1.flash_blind);
            local_p1.recoil_pitch = local_p1.recoil_pitch.max(auth_p1.recoil_pitch);
        }
        if auth_p1.hit_marker_timer > 0.0 {
            local_p1.hit_marker_timer = local_p1.hit_marker_timer.max(auth_p1.hit_marker_timer);
            local_p1.hit_marker_head = auth_p1.hit_marker_head;
        }
        if auth_p1.damage_dir_timer > 0.0 {
            local_p1.damage_dir_timer = local_p1.damage_dir_timer.max(auth_p1.damage_dir_timer);
            local_p1.damage_dir_angle = auth_p1.damage_dir_angle;
        }
        local_p1.muzzle_flash = local_p1.muzzle_flash.max(auth_p1.muzzle_flash);
        local_p1.hurt_flash = local_p1.hurt_flash.max(auth_p1.hurt_flash);

        sim.zone = self.zone;
        sim.grenades = self.grenades.clone();
        sim.smokes = self.smokes.clone();
        if !self.tracers.is_empty() {
            sim.tracers = self.tracers.clone();
        }
        sim.killfeed = self.killfeed.clone();
        sim.last_round_winner = self.last_round_winner;
        sim.audio_events.extend(self.events.iter().cloned());
    }
}

#[allow(dead_code)]
pub fn serialize_input(input: &PlayerInput) -> String {
    serde_json::to_string(input).unwrap_or_default()
}

pub fn deserialize_input(s: &str) -> Option<PlayerInput> {
    serde_json::from_str(s).ok()
}
