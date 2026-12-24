use serde::{Deserialize, Serialize};
use crate::math::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum UtilityKind {
    Frag = 0,
    Smoke = 1,
    Flash = 2,
}

impl UtilityKind {
    pub fn name(self) -> &'static str {
        match self {
            UtilityKind::Frag => "Frag Grenade",
            UtilityKind::Smoke => "Smoke Grenade",
            UtilityKind::Flash => "Flashbang",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Grenade {
    pub pos: Vec3,
    pub vel: Vec3,
    pub fuse: f32,
    pub kind: UtilityKind,
    pub owner_idx: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SmokeCloud {
    pub pos: Vec3,
    pub time: f32,
    pub duration: f32,
}

impl SmokeCloud {
    pub fn current_radius(&self) -> f32 {
        let grow = (self.time / 1.1).min(1.0);
        let fade = ((self.duration - self.time) / 1.8).clamp(0.0, 1.0);
        4.2 * grow * fade
    }

    pub fn blocks_los(&self, a: Vec3, b: Vec3) -> bool {
        let r = self.current_radius();
        if r < 0.8 {
            return false;
        }
        let ab = b.sub(a);
        let len_sq = ab.len_sq();
        if len_sq < 1e-4 {
            return false;
        }
        let t = (self.pos.sub(a).dot(ab) / len_sq).clamp(0.0, 1.0);
        let closest = a.add(ab.scale(t));
        closest.sub(self.pos).len() < r * 0.9
    }
}
