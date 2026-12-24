mod ai;
mod map;
mod math;
mod net;
mod renderer;
mod sim;
mod textures;
mod utility;
mod weapons;
mod zone;

use serde::Serialize;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, WebGl2RenderingContext};

use ai::AiDifficulty;
use map::MapId;
use net::{deserialize_input, NetSnapshot};
use renderer::Renderer;
use sim::{AudioEvent, GameMode, PlayerInput, RoundPhase, SimState, FIXED_DT};
use weapons::loadout_for_round;

#[derive(Serialize)]
enum ClientAudioEvent {
    Gunshot { weapon_id: u8, local: bool },
    Reload,
    HitMarker { headshot: bool },
    Explosion,
    Flashbang { intensity: f32 },
    RoundStart,
    RoundEnd { won: bool },
}

fn filter_audio_for_local(events: &[AudioEvent], local_idx: usize) -> Vec<ClientAudioEvent> {
    let mut out = Vec::with_capacity(events.len());
    for ev in events {
        match *ev {
            AudioEvent::Gunshot { weapon_id, shooter } => out.push(ClientAudioEvent::Gunshot {
                weapon_id,
                local: shooter as usize == local_idx,
            }),
            AudioEvent::Reload { player } => {
                if player as usize == local_idx {
                    out.push(ClientAudioEvent::Reload);
                }
            }
            AudioEvent::HitMarker { player, headshot } => {
                if player as usize == local_idx {
                    out.push(ClientAudioEvent::HitMarker { headshot });
                }
            }
            AudioEvent::Explosion => out.push(ClientAudioEvent::Explosion),
            AudioEvent::Flashbang { player, intensity } => {
                if player as usize == local_idx {
                    out.push(ClientAudioEvent::Flashbang { intensity });
                }
            }
            AudioEvent::RoundStart => out.push(ClientAudioEvent::RoundStart),
            AudioEvent::RoundEnd { winner } => out.push(ClientAudioEvent::RoundEnd {
                won: winner == Some(local_idx as u8),
            }),
        }
    }
    out
}

fn format_killfeed_for_local(feed: &[String], local_idx: usize) -> Vec<String> {
    let (self_tok, opp_tok) = if local_idx == 0 {
        ("@P0", "@P1")
    } else {
        ("@P1", "@P0")
    };
    feed.iter()
        .map(|s| s.replace(self_tok, "YOU").replace(opp_tok, "OPP"))
        .collect()
}

#[derive(Serialize)]
struct HudState {
    hp: f32,
    alive: bool,
    ammo: u16,
    reserve: u16,
    weapon_name: &'static str,
    loadout_name: &'static str,
    primary_name: &'static str,
    secondary_name: &'static str,
    util_name: &'static str,
    util_count: u8,
    slot: u8,
    ads: bool,
    reloading: bool,
    scores: [u16; 2],
    best_of: u16,
    round_idx: u16,
    phase: RoundPhase,
    phase_timer: f32,
    round_time: f32,
    zone_phase: u8,
    zone_time_to_next: f32,
    zone_dps: f32,
    outside_zone: bool,
    concealed: bool,
    map_name: &'static str,
    flash_blind: f32,
    hit_marker: bool,
    hit_marker_head: bool,
    damage_dir_timer: f32,
    damage_dir_angle: f32,
    last_round_winner: Option<u8>,
    killfeed: Vec<String>,
    audio: Vec<ClientAudioEvent>,
    // Mini-radar coords
    px: f32,
    pz: f32,
    pyaw: f32,
    zx: f32,
    zz: f32,
    zr: f32,
    z_tx: f32,
    z_tz: f32,
    z_next_r: f32,
    spread_px: f32,
}

#[wasm_bindgen]
pub struct GameEngine {
    sim: SimState,
    renderer: Renderer,
    local_idx: usize,
    accum: f32,
    pending_net_events: Vec<AudioEvent>,
}

#[wasm_bindgen]
impl GameEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(
        canvas_id: &str,
        mode_str: &str,
        best_of: u16,
        ai_diff: &str,
        map_str: &str,
    ) -> Result<GameEngine, JsValue> {
        let window = web_sys::window().ok_or("no window")?;
        let doc = window.document().ok_or("no document")?;
        let canvas = doc
            .get_element_by_id(canvas_id)
            .ok_or("canvas not found")?
            .dyn_into::<HtmlCanvasElement>()?;

        let gl = canvas
            .get_context("webgl2")?
            .ok_or("webgl2 not supported")?
            .dyn_into::<WebGl2RenderingContext>()?;

        let diff = match ai_diff {
            "easy" => AiDifficulty::Easy,
            "hard" => AiDifficulty::Hard,
            _ => AiDifficulty::Medium,
        };

        let (mode, local_idx) = match mode_str {
            "practice" => (GameMode::Practice, 0),
            "ai" => (GameMode::VsAi(diff), 0),
            "host" => (GameMode::P2pHost, 0),
            "guest" => (GameMode::P2pGuest, 1),
            _ => (GameMode::VsAi(diff), 0),
        };

        let seed = (js_sys::Math::random() * 1e15) as u64;
        let map_id = MapId::from_str(map_str);
        let sim = SimState::new(mode, best_of, map_id, seed);
        let renderer = Renderer::new(gl, &sim.map).map_err(|e| JsValue::from_str(&e))?;

        Ok(Self {
            sim,
            renderer,
            local_idx,
            accum: 0.0,
            pending_net_events: Vec::new(),
        })
    }

    pub fn tick_and_render(
        &mut self,
        dt_sec: f32,
        width: i32,
        height: i32,
        input_json: &str,
    ) -> String {
        let input: PlayerInput = serde_json::from_str(input_json).unwrap_or_default();
        self.accum = (self.accum + dt_sec.min(0.1)).min(0.15);

        while self.accum >= FIXED_DT {
            self.sim.step(input);
            self.accum -= FIXED_DT;
        }

        self.renderer.render(&self.sim, self.local_idx, width, height);

        let local = &self.sim.players[self.local_idx];
        let spec = local.active_weapon_spec();
        let kit = loadout_for_round(self.sim.round_idx);
        let raw_audio = core::mem::take(&mut self.sim.audio_events);
        self.pending_net_events.extend(raw_audio.iter().cloned());
        let audio = filter_audio_for_local(&raw_audio, self.local_idx);
        let killfeed = format_killfeed_for_local(&self.sim.killfeed, self.local_idx);

        let (s0, s1) = if self.local_idx == 0 {
            (self.sim.scores[0], self.sim.scores[1])
        } else {
            (self.sim.scores[1], self.sim.scores[0])
        };

        let winner_rel = self.sim.last_round_winner.map(|w| {
            if w as usize == self.local_idx {
                0
            } else {
                1
            }
        });

        let spread_px = if local.ads {
            4.0
        } else {
            10.0 + local.move_speed_ratio() * 14.0 + local.recoil_pitch * 180.0
        };

        let hud = HudState {
            hp: local.hp,
            alive: local.alive,
            ammo: local.ammo[local.slot as usize],
            reserve: local.reserve[local.slot as usize],
            weapon_name: spec.name,
            loadout_name: kit.name,
            primary_name: weapons::get_weapon_spec(kit.primary).name,
            secondary_name: weapons::get_weapon_spec(kit.secondary).name,
            util_name: kit.utility.name(),
            util_count: local.util_count,
            slot: local.slot,
            ads: local.ads,
            reloading: local.reload_timer > 0.0,
            scores: [s0, s1],
            best_of: self.sim.best_of,
            round_idx: self.sim.round_idx + 1,
            phase: self.sim.phase,
            phase_timer: self.sim.phase_timer,
            round_time: self.sim.round_time,
            zone_phase: self.sim.zone.phase,
            zone_time_to_next: self.sim.zone.time_to_next,
            zone_dps: self.sim.zone.dps,
            outside_zone: self.sim.zone.is_outside(local.pos),
            concealed: self.sim.map.is_concealed(local.pos),
            map_name: self.sim.map.id.name(),
            flash_blind: local.flash_blind,
            hit_marker: local.hit_marker_timer > 0.0,
            hit_marker_head: local.hit_marker_head,
            damage_dir_timer: local.damage_dir_timer,
            damage_dir_angle: local.damage_dir_angle,
            last_round_winner: winner_rel,
            killfeed,
            audio,
            px: local.pos.x,
            pz: local.pos.z,
            pyaw: local.yaw,
            zx: self.sim.zone.center_x,
            zz: self.sim.zone.center_z,
            zr: self.sim.zone.radius,
            z_tx: self.sim.zone.target_cx,
            z_tz: self.sim.zone.target_cz,
            z_next_r: self.sim.zone.next_radius,
            spread_px,
        };

        serde_json::to_string(&hud).unwrap_or_else(|_| "{}".into())
    }

    pub fn set_remote_input(&mut self, input_json: &str) {
        if let Some(inp) = deserialize_input(input_json) {
            self.sim.remote_input = inp;
        }
    }

    pub fn export_snapshot(&mut self) -> String {
        let evs = core::mem::take(&mut self.pending_net_events);
        let snap = NetSnapshot::from_sim(&self.sim, evs);
        serde_json::to_string(&snap).unwrap_or_default()
    }

    pub fn apply_snapshot(&mut self, snap_json: &str) {
        if let Ok(snap) = serde_json::from_str::<NetSnapshot>(snap_json) {
            snap.apply_to_guest(&mut self.sim);
        }
    }

    pub fn get_radar_map(&self) -> String {
        serde_json::to_string(&self.sim.map.radar_rects()).unwrap_or_else(|_| "[]".into())
    }

    pub fn restart_match(&mut self) {
        let seed = (js_sys::Math::random() * 1e15) as u64;
        self.sim = SimState::new(self.sim.mode, self.sim.best_of, self.sim.map.id, seed);
        self.accum = 0.0;
        self.pending_net_events.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_and_killfeed_are_viewer_relative() {
        let events = vec![
            AudioEvent::Gunshot { weapon_id: 0, shooter: 0 },
            AudioEvent::HitMarker { player: 1, headshot: true },
            AudioEvent::Flashbang { player: 0, intensity: 0.8 },
            AudioEvent::Reload { player: 1 },
            AudioEvent::RoundEnd { winner: Some(1) },
        ];

        let host_ev = filter_audio_for_local(&events, 0);
        assert!(matches!(host_ev[0], ClientAudioEvent::Gunshot { local: true, .. }));
        assert!(matches!(host_ev[1], ClientAudioEvent::Flashbang { .. }));
        assert!(matches!(host_ev[2], ClientAudioEvent::RoundEnd { won: false }));
        assert_eq!(host_ev.len(), 3);

        let guest_ev = filter_audio_for_local(&events, 1);
        assert!(matches!(guest_ev[0], ClientAudioEvent::Gunshot { local: false, .. }));
        assert!(matches!(guest_ev[1], ClientAudioEvent::HitMarker { headshot: true }));
        assert!(matches!(guest_ev[2], ClientAudioEvent::Reload));
        assert!(matches!(guest_ev[3], ClientAudioEvent::RoundEnd { won: true }));
        assert_eq!(guest_ev.len(), 4);

        let feed = vec!["@P0 eliminated @P1 (AK-47 Tactical) [HS]".to_string()];
        assert_eq!(
            format_killfeed_for_local(&feed, 0),
            vec!["YOU eliminated OPP (AK-47 Tactical) [HS]"]
        );
        assert_eq!(
            format_killfeed_for_local(&feed, 1),
            vec!["OPP eliminated YOU (AK-47 Tactical) [HS]"]
        );
    }
}
