use serde::{Deserialize, Serialize};
use crate::math::Vec3;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ZoneState {
    pub center_x: f32,
    pub center_z: f32,
    pub target_cx: f32,
    pub target_cz: f32,
    pub radius: f32,
    pub next_radius: f32,
    pub phase: u8,
    pub dps: f32,
    pub time_to_next: f32,
}

impl ZoneState {
    pub fn new(target_cx: f32, target_cz: f32) -> Self {
        Self {
            center_x: 0.0,
            center_z: 0.0,
            target_cx,
            target_cz,
            radius: 40.0,
            next_radius: 18.0,
            phase: 1,
            dps: 0.0,
            time_to_next: 35.0,
        }
    }

    pub fn update(&mut self, round_time: f32) {
        if round_time < 35.0 {
            self.phase = 1;
            self.radius = 40.0;
            self.next_radius = 18.0;
            self.dps = 0.0;
            self.time_to_next = (35.0 - round_time).max(0.0);
        } else if round_time < 65.0 {
            self.phase = 2;
            let t = (round_time - 35.0) / 30.0;
            self.radius = 40.0 + (18.0 - 40.0) * t;
            self.center_x = self.target_cx * t * 0.5;
            self.center_z = self.target_cz * t * 0.5;
            self.next_radius = 6.0;
            self.dps = 2.0;
            self.time_to_next = (65.0 - round_time).max(0.0);
        } else if round_time < 90.0 {
            self.phase = 3;
            let t = (round_time - 65.0) / 25.0;
            self.radius = 18.0 + (6.0 - 18.0) * t;
            self.center_x = self.target_cx * (0.5 + 0.5 * t);
            self.center_z = self.target_cz * (0.5 + 0.5 * t);
            self.next_radius = 0.0;
            self.dps = 5.0;
            self.time_to_next = (90.0 - round_time).max(0.0);
        } else {
            self.phase = 4;
            let t = ((round_time - 90.0) / 15.0).clamp(0.0, 1.0);
            self.radius = 6.0 * (1.0 - t);
            self.center_x = self.target_cx;
            self.center_z = self.target_cz;
            self.next_radius = 0.0;
            self.dps = 12.0;
            self.time_to_next = (105.0 - round_time).max(0.0);
        }
    }

    pub fn is_outside(&self, pos: Vec3) -> bool {
        let dx = pos.x - self.center_x;
        let dz = pos.z - self.center_z;
        (dx * dx + dz * dz).sqrt() > self.radius
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_starts_at_phase_one_and_progresses() {
        let mut z = ZoneState::new(4.0, -4.0);
        assert_eq!(z.phase, 1);
        assert_eq!(z.dps, 0.0);
        assert_eq!(z.radius, 40.0);

        z.update(10.0);
        assert_eq!(z.phase, 1);
        assert_eq!(z.dps, 0.0);

        z.update(50.0);
        assert_eq!(z.phase, 2);
        assert_eq!(z.dps, 2.0);
        assert!(z.radius < 40.0 && z.radius > 18.0);

        z.update(77.5);
        assert_eq!(z.phase, 3);
        assert_eq!(z.dps, 5.0);
        assert!(z.radius < 18.0 && z.radius > 6.0);

        z.update(105.0);
        assert_eq!(z.phase, 4);
        assert_eq!(z.dps, 12.0);
        assert!((z.radius - 0.0).abs() < 1e-4);
        assert!((z.center_x - 4.0).abs() < 1e-4);
        assert!((z.center_z - -4.0).abs() < 1e-4);
        assert!(z.is_outside(Vec3::new(5.0, 0.0, -4.0)));
    }
}
