use serde::{Deserialize, Serialize};

use crate::math::{ray_aabb, Aabb, Vec3};
use crate::textures::Tile;

pub const ARENA_HALF: f32 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MapId {
    Courtyard,
    Urban,
    Jungle,
}

impl MapId {
    pub fn from_str(s: &str) -> Self {
        match s {
            "urban" => MapId::Urban,
            "jungle" => MapId::Jungle,
            _ => MapId::Courtyard,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            MapId::Courtyard => "Courtyard",
            MapId::Urban => "Urban Building",
            MapId::Jungle => "Jungle Ruins",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MapBox {
    pub aabb: Aabb,
    pub tile_top: Tile,
    pub tile_side: Tile,
    pub tile_bottom: Tile,
    #[allow(dead_code)]
    pub tint: [f32; 3],
    pub collides: bool,
    pub conceal: bool, // Hideable bush foliage (does not block movement or bullets)
    pub unlit: bool,
    pub tile_scale: f32, // meters per 1x1 texture repeat (usually 1.0)
}

impl MapBox {
    fn solid(aabb: Aabb, tile: Tile) -> Self {
        Self {
            aabb,
            tile_top: tile,
            tile_side: tile,
            tile_bottom: tile,
            tint: [1.0, 1.0, 1.0],
            collides: true,
            conceal: false,
            unlit: false,
            tile_scale: 1.0,
        }
    }

    fn decor(aabb: Aabb, top: Tile, side: Tile, bottom: Tile, unlit: bool) -> Self {
        Self {
            aabb,
            tile_top: top,
            tile_side: side,
            tile_bottom: bottom,
            tint: [1.0, 1.0, 1.0],
            collides: false,
            conceal: false,
            unlit,
            tile_scale: 1.0,
        }
    }

    fn bush(aabb: Aabb) -> Self {
        Self {
            aabb,
            tile_top: Tile::JungleBush,
            tile_side: Tile::JungleBush,
            tile_bottom: Tile::JungleBush,
            tint: [1.0, 1.0, 1.0],
            collides: false,
            conceal: true,
            unlit: false,
            tile_scale: 1.25,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct RadarRect {
    pub x: f32,
    pub z: f32,
    pub w: f32,
    pub h: f32,
    pub kind: u8, // 0=stone/wall, 1=red, 2=blue, 3=wood/crate, 4=center/mossy, 5=bush, 6=tree
}

pub struct ArenaMap {
    pub id: MapId,
    pub boxes: Vec<MapBox>,
    pub clouds: Vec<(Vec3, Vec3)>, // (center, size) drifting Minecraft clouds
    pub spawn_a: Vec3,
    pub spawn_b: Vec3,
    pub practice_dummy: Vec3,
}

impl ArenaMap {
    #[allow(dead_code)]
    pub fn build() -> Self {
        Self::build_for(MapId::Courtyard)
    }

    pub fn build_for(id: MapId) -> Self {
        match id {
            MapId::Courtyard => Self::build_courtyard(),
            MapId::Urban => Self::build_urban(),
            MapId::Jungle => Self::build_jungle(),
        }
    }

    fn build_courtyard() -> Self {
        let mut boxes = Vec::with_capacity(220);

        // --- Ground Terrain (non-overlapping top at y=0.0 so zero z-fighting!) ---
        // Grass wings
        boxes.push(MapBox {
            aabb: Aabb::new(Vec3::new(-44.0, -1.0, -44.0), Vec3::new(44.0, 0.0, 44.0)),
            tile_top: Tile::GrassTop,
            tile_side: Tile::GrassSide,
            tile_bottom: Tile::Dirt,
            tint: [1.0, 1.0, 1.0],
            collides: true,
            conceal: false,
            unlit: false,
            tile_scale: 1.0,
        });

        // Subtle inlaid stone paths (y = 0.02 non-colliding carpet strips leading from spawns to center)
        boxes.push(MapBox {
            tile_scale: 1.6,
            ..MapBox::decor(
                Aabb::new(Vec3::new(-3.0, -0.02, -37.0), Vec3::new(3.0, 0.02, 37.0)),
                Tile::Cobble,
                Tile::Cobble,
                Tile::Cobble,
                false,
            )
        });
        boxes.push(MapBox {
            tile_scale: 1.6,
            ..MapBox::decor(
                Aabb::new(Vec3::new(-28.0, -0.02, -2.5), Vec3::new(-3.0, 0.02, 2.5)),
                Tile::MossyCobble,
                Tile::MossyCobble,
                Tile::MossyCobble,
                false,
            )
        });
        boxes.push(MapBox {
            tile_scale: 1.6,
            ..MapBox::decor(
                Aabb::new(Vec3::new(3.0, -0.02, -2.5), Vec3::new(28.0, 0.02, 2.5)),
                Tile::MossyCobble,
                Tile::MossyCobble,
                Tile::MossyCobble,
                false,
            )
        });
        // Courtyard stone apron under spawn pads
        for sz in [-33.0_f32, 33.0_f32] {
            boxes.push(MapBox::decor(
                Aabb::from_center_size(Vec3::new(0.0, 0.005, sz), Vec3::new(10.0, 0.05, 8.0)),
                Tile::StoneBrick,
                Tile::StoneBrick,
                Tile::StoneBrick,
                false,
            ));
        }

        // --- Outer Fortress Perimeter Walls (Stone Brick + Battlements + Lantern Towers) ---
        boxes.push(MapBox::solid(
            Aabb::new(Vec3::new(-42.0, 0.0, -42.0), Vec3::new(42.0, 4.5, -40.0)),
            Tile::StoneBrick,
        ));
        boxes.push(MapBox::solid(
            Aabb::new(Vec3::new(-42.0, 0.0, 40.0), Vec3::new(42.0, 4.5, 42.0)),
            Tile::StoneBrick,
        ));
        boxes.push(MapBox::solid(
            Aabb::new(Vec3::new(-42.0, 0.0, -40.0), Vec3::new(-40.0, 4.5, 40.0)),
            Tile::StoneBrick,
        ));
        boxes.push(MapBox::solid(
            Aabb::new(Vec3::new(40.0, 0.0, -40.0), Vec3::new(42.0, 4.5, 40.0)),
            Tile::StoneBrick,
        ));

        // Crenellations / battlements along top of perimeter walls (non-colliding decor)
        let mut p = -36.0_f32;
        while p <= 36.0 {
            for z in [-41.0_f32, 41.0_f32] {
                boxes.push(MapBox::decor(
                    Aabb::from_center_size(Vec3::new(p, 5.0, z), Vec3::new(2.0, 1.0, 2.0)),
                    Tile::SandstoneTop,
                    Tile::Sandstone,
                    Tile::Sandstone,
                    false,
                ));
            }
            for x in [-41.0_f32, 41.0_f32] {
                boxes.push(MapBox::decor(
                    Aabb::from_center_size(Vec3::new(x, 5.0, p), Vec3::new(2.0, 1.0, 2.0)),
                    Tile::SandstoneTop,
                    Tile::Sandstone,
                    Tile::Sandstone,
                    false,
                ));
            }
            p += 6.0;
        }

        // 4 Corner Watchtowers with warm glowing lanterns
        for cx in [-41.0_f32, 41.0_f32] {
            for cz in [-41.0_f32, 41.0_f32] {
                boxes.push(MapBox::decor(
                    Aabb::from_center_size(Vec3::new(cx, 4.0, cz), Vec3::new(4.2, 8.0, 4.2)),
                    Tile::LogTop,
                    Tile::LogSide,
                    Tile::LogTop,
                    false,
                ));
                boxes.push(MapBox::decor(
                    Aabb::from_center_size(Vec3::new(cx, 8.4, cz), Vec3::new(5.0, 0.8, 5.0)),
                    Tile::Planks,
                    Tile::Planks,
                    Tile::Planks,
                    false,
                ));
                boxes.push(MapBox::decor(
                    Aabb::from_center_size(Vec3::new(cx, 9.4, cz), Vec3::new(1.2, 1.2, 1.2)),
                    Tile::Lantern,
                    Tile::Lantern,
                    Tile::Lantern,
                    true,
                ));
            }
        }

        // --- Central Courtyard Landmark (step-up friendly 0.44m Stone Brick platform + Gold shrine) ---
        boxes.push(MapBox::solid(
            Aabb::from_center_size(Vec3::new(0.0, 0.22, 0.0), Vec3::new(8.0, 0.44, 8.0)),
            Tile::StoneBrick,
        ));
        // Gold corner inlays on central platform
        for gx in [-3.5_f32, 3.5_f32] {
            for gz in [-3.5_f32, 3.5_f32] {
                boxes.push(MapBox::decor(
                    Aabb::from_center_size(Vec3::new(gx, 0.56, gz), Vec3::new(1.0, 0.24, 1.0)),
                    Tile::GoldBlock,
                    Tile::GoldBlock,
                    Tile::GoldBlock,
                    false,
                ));
            }
        }
        // Central cover monument
        boxes.push(MapBox::solid(
            Aabb::from_center_size(Vec3::new(0.0, 1.14, 0.0), Vec3::new(2.2, 1.4, 2.2)),
            Tile::MossyCobble,
        ));
        // Gold cap + glowing lantern beacon atop center monument (non-colliding high accent)
        boxes.push(MapBox::decor(
            Aabb::from_center_size(Vec3::new(0.0, 1.98, 0.0), Vec3::new(2.4, 0.28, 2.4)),
            Tile::GoldBlock,
            Tile::GoldBlock,
            Tile::GoldBlock,
            false,
        ));
        boxes.push(MapBox::decor(
            Aabb::from_center_size(Vec3::new(0.0, 2.55, 0.0), Vec3::new(0.85, 0.85, 0.85)),
            Tile::Lantern,
            Tile::Lantern,
            Tile::Lantern,
            true,
        ));

        // Symmetric placement helper
        let mut add_sym = |cx: f32, cy: f32, cz: f32, sx: f32, sy: f32, sz: f32, top: Tile, side: Tile, collides: bool, unlit: bool| {
            let b = MapBox {
                aabb: Aabb::from_center_size(Vec3::new(cx, cy, cz), Vec3::new(sx, sy, sz)),
                tile_top: top,
                tile_side: side,
                tile_bottom: top,
                tint: [1.0, 1.0, 1.0],
                collides,
                conceal: false,
                unlit,
                tile_scale: 1.0,
            };
            boxes.push(b);
            if cx.abs() > 0.01 || cz.abs() > 0.01 {
                let b2 = MapBox {
                    aabb: Aabb::from_center_size(Vec3::new(-cx, cy, -cz), Vec3::new(sx, sy, sz)),
                    ..b
                };
                boxes.push(b2);
            }
        };

        // Inner tactical low barriers (1.2m crouch-cover: Sandstone + Oak cap)
        add_sym(6.5, 0.6, 5.5, 3.2, 1.2, 0.9, Tile::SandstoneTop, Tile::Sandstone, true, false);
        add_sym(6.5, 1.28, 5.5, 3.4, 0.16, 1.06, Tile::Planks, Tile::Planks, false, false);
        add_sym(-6.5, 0.6, 5.5, 0.9, 1.2, 3.2, Tile::SandstoneTop, Tile::Sandstone, true, false);
        add_sym(-6.5, 1.28, 5.5, 1.06, 0.16, 3.4, Tile::Planks, Tile::Planks, false, false);

        // Mid-lane bunkers / shipping containers (Red Wool/Brick vs Blue Wool + wood roof trim + lantern)
        add_sym(14.5, 1.4, 8.0, 2.8, 2.8, 6.5, Tile::WoolRed, Tile::WoolRed, true, false);
        add_sym(14.5, 2.95, 8.0, 3.2, 0.3, 6.9, Tile::Planks, Tile::Planks, false, false);
        add_sym(14.5, 3.45, 5.4, 0.55, 0.7, 0.55, Tile::Lantern, Tile::Lantern, false, true);

        add_sym(-14.5, 1.4, 8.0, 2.8, 2.8, 6.5, Tile::WoolBlue, Tile::WoolBlue, true, false);
        add_sym(-14.5, 2.95, 8.0, 3.2, 0.3, 6.9, Tile::Planks, Tile::Planks, false, false);
        add_sym(-14.5, 3.45, 5.4, 0.55, 0.7, 0.55, Tile::Lantern, Tile::Lantern, false, true);

        // Outer flank warehouse pillars (Stone Brick + Log top + hanging Lantern)
        add_sym(25.0, 1.8, 12.0, 3.2, 3.6, 3.2, Tile::StoneBrick, Tile::StoneBrick, true, false);
        add_sym(25.0, 3.78, 12.0, 3.6, 0.36, 3.6, Tile::LogTop, Tile::LogSide, false, false);
        add_sym(25.0, 4.35, 12.0, 0.7, 0.7, 0.7, Tile::Lantern, Tile::Lantern, false, true);

        add_sym(-25.0, 1.8, 12.0, 3.2, 3.6, 3.2, Tile::Brick, Tile::Brick, true, false);
        add_sym(-25.0, 3.78, 12.0, 3.6, 0.36, 3.6, Tile::LogTop, Tile::LogSide, false, false);
        add_sym(-25.0, 4.35, 12.0, 0.7, 0.7, 0.7, Tile::Lantern, Tile::Lantern, false, true);

        // Outer crate stacks
        add_sym(28.0, 0.7, -4.0, 2.0, 1.4, 4.5, Tile::Crate, Tile::Crate, true, false);
        add_sym(28.0, 1.9, -3.2, 1.1, 1.0, 1.1, Tile::TntTop, Tile::TntSide, false, false);

        // Mid-field crate clusters for peeking & bank-shots
        add_sym(9.0, 0.65, 16.0, 1.3, 1.3, 1.3, Tile::Crate, Tile::Crate, true, false);
        add_sym(10.5, 0.65, 16.0, 1.3, 1.3, 1.3, Tile::Crate, Tile::Crate, true, false);
        add_sym(9.7, 1.95, 16.0, 1.2, 1.2, 1.2, Tile::Planks, Tile::Planks, true, false);
        add_sym(-11.0, 0.65, 19.0, 1.4, 1.3, 2.6, Tile::Crate, Tile::Crate, true, false);

        // Spawn cover walls (Stone Brick + Oak cap + Spawn archway lantern posts!)
        add_sym(0.0, 0.8, 26.5, 6.0, 1.6, 1.0, Tile::Cobble, Tile::Cobble, true, false);
        add_sym(0.0, 1.68, 26.5, 6.2, 0.16, 1.18, Tile::SandstoneTop, Tile::Sandstone, false, false);
        add_sym(3.2, 1.9, 26.5, 0.6, 0.6, 0.6, Tile::Lantern, Tile::Lantern, false, true);
        add_sym(-3.2, 1.9, 26.5, 0.6, 0.6, 0.6, Tile::Lantern, Tile::Lantern, false, true);

        add_sym(9.0, 1.25, 29.0, 3.5, 2.5, 1.2, Tile::Brick, Tile::Brick, true, false);
        add_sym(9.0, 2.6, 29.0, 3.7, 0.22, 1.4, Tile::Planks, Tile::Planks, false, false);
        add_sym(-9.0, 1.25, 29.0, 3.5, 2.5, 1.2, Tile::Brick, Tile::Brick, true, false);
        add_sym(-9.0, 2.6, 29.0, 3.7, 0.22, 1.4, Tile::Planks, Tile::Planks, false, false);

        // Mid-field flank low walls (Granite + Sandstone trim)
        add_sym(20.0, 0.65, 22.0, 4.2, 1.3, 0.9, Tile::Granite, Tile::Granite, true, false);
        add_sym(-20.0, 0.65, 22.0, 4.2, 1.3, 0.9, Tile::Granite, Tile::Granite, true, false);

        // --- Symmetric Voxel Oak Trees (framing the arena edges) ---
        let tree_positions = [
            (33.5_f32, 27.0_f32),
            (-33.5_f32, 27.0_f32),
            (34.5_f32, -2.0_f32),
            (21.0_f32, 34.5_f32),
        ];
        for (tx, tz) in tree_positions {
            for sign in [1.0_f32, -1.0_f32] {
                let x = tx * sign;
                let z = tz * sign;
                // Trunk (colliding 1x1m Oak Log)
                boxes.push(MapBox {
                    aabb: Aabb::from_center_size(Vec3::new(x, 2.0, z), Vec3::new(1.0, 4.0, 1.0)),
                    tile_top: Tile::LogTop,
                    tile_side: Tile::LogSide,
                    tile_bottom: Tile::LogTop,
                    tint: [1.0, 1.0, 1.0],
                    collides: true,
                    conceal: false,
                    unlit: false,
                    tile_scale: 1.0,
                });
                // Stepped 3-tier Minecraft Oak Leaf canopy (non-colliding so players move freely)
                boxes.push(MapBox::decor(
                    Aabb::from_center_size(Vec3::new(x, 4.3, z), Vec3::new(4.4, 1.2, 4.4)),
                    Tile::Leaves,
                    Tile::Leaves,
                    Tile::Leaves,
                    false,
                ));
                boxes.push(MapBox::decor(
                    Aabb::from_center_size(Vec3::new(x, 5.4, z), Vec3::new(3.2, 1.1, 3.2)),
                    Tile::Leaves,
                    Tile::Leaves,
                    Tile::Leaves,
                    false,
                ));
                boxes.push(MapBox::decor(
                    Aabb::from_center_size(Vec3::new(x, 6.4, z), Vec3::new(1.6, 0.9, 1.6)),
                    Tile::Leaves,
                    Tile::Leaves,
                    Tile::Leaves,
                    false,
                ));
            }
        }

        // --- Tiny Voxel Flowers / Wildflowers (non-colliding pops of color) ---
        let flowers = [
            (4.5, 19.0, Tile::FlowerRed),
            (5.2, 18.4, Tile::FlowerYellow),
            (-16.0, 27.0, Tile::FlowerRed),
            (-17.0, 26.2, Tile::FlowerYellow),
            (29.0, 18.0, Tile::FlowerYellow),
            (30.0, 17.3, Tile::FlowerRed),
            (18.0, 3.5, Tile::FlowerRed),
            (-4.2, 12.0, Tile::FlowerYellow),
        ];
        for (fx, fz, ftile) in flowers {
            for sign in [1.0_f32, -1.0_f32] {
                boxes.push(MapBox::decor(
                    Aabb::from_center_size(Vec3::new(fx * sign, 0.22, fz * sign), Vec3::new(0.32, 0.44, 0.32)),
                    ftile,
                    ftile,
                    ftile,
                    false,
                ));
            }
        }

        // --- Scenic Outer Minecraft Hills (non-colliding rolling horizon beyond walls) ---
        let hills: [(f32, f32, f32, f32, f32, f32); 12] = [
            (0.0, 2.5, -56.0, 52.0, 5.0, 16.0),
            (-26.0, 5.0, -58.0, 28.0, 10.0, 14.0),
            (28.0, 4.0, -57.0, 24.0, 8.0, 12.0),
            (0.0, 2.5, 56.0, 52.0, 5.0, 16.0),
            (26.0, 5.0, 58.0, 28.0, 10.0, 14.0),
            (-28.0, 4.0, 57.0, 24.0, 8.0, 12.0),
            (-56.0, 3.0, 0.0, 16.0, 6.0, 54.0),
            (-58.0, 6.0, -24.0, 14.0, 12.0, 22.0),
            (-58.0, 5.0, 26.0, 14.0, 10.0, 22.0),
            (56.0, 3.0, 0.0, 16.0, 6.0, 54.0),
            (58.0, 6.0, 24.0, 14.0, 12.0, 22.0),
            (58.0, 5.0, -26.0, 14.0, 10.0, 22.0),
        ];
        for (hx, hy, hz, sx, sy, sz) in hills {
            boxes.push(MapBox::decor(
                Aabb::from_center_size(Vec3::new(hx, hy - 1.0, hz), Vec3::new(sx, sy, sz)),
                Tile::GrassTop,
                Tile::GrassSide,
                Tile::Dirt,
                false,
            ));
        }

        // --- Drifting Blocky Minecraft Clouds ---
        let clouds = vec![
            (Vec3::new(-28.0, 26.0, -24.0), Vec3::new(14.0, 1.4, 8.0)),
            (Vec3::new(18.0, 28.0, -14.0), Vec3::new(18.0, 1.4, 10.0)),
            (Vec3::new(-8.0, 25.0, 18.0), Vec3::new(16.0, 1.4, 8.0)),
            (Vec3::new(32.0, 27.0, 26.0), Vec3::new(12.0, 1.4, 12.0)),
            (Vec3::new(-38.0, 29.0, 10.0), Vec3::new(10.0, 1.4, 14.0)),
            (Vec3::new(6.0, 30.0, -38.0), Vec3::new(15.0, 1.4, 9.0)),
        ];

        Self {
            id: MapId::Courtyard,
            boxes,
            clouds,
            spawn_a: Vec3::new(0.0, 0.0, -33.0),
            spawn_b: Vec3::new(0.0, 0.0, 33.0),
            practice_dummy: Vec3::new(3.8, 0.0, -15.0),
        }
    }

    fn default_clouds() -> Vec<(Vec3, Vec3)> {
        vec![
            (Vec3::new(-28.0, 26.0, -24.0), Vec3::new(14.0, 1.4, 8.0)),
            (Vec3::new(18.0, 28.0, -14.0), Vec3::new(18.0, 1.4, 10.0)),
            (Vec3::new(-8.0, 25.0, 18.0), Vec3::new(16.0, 1.4, 8.0)),
            (Vec3::new(32.0, 27.0, 26.0), Vec3::new(12.0, 1.4, 12.0)),
            (Vec3::new(-38.0, 29.0, 10.0), Vec3::new(10.0, 1.4, 14.0)),
            (Vec3::new(6.0, 30.0, -38.0), Vec3::new(15.0, 1.4, 9.0)),
        ]
    }

    /// Symmetric Urban compound featuring a multi-room building with doorways,
    /// windows, interior rooms (office carpet, hardwood, tiled atrium), and street cover.
    fn build_urban() -> Self {
        let mut boxes = Vec::with_capacity(260);

        // Asphalt street ground (y <= 0.0)
        boxes.push(MapBox {
            aabb: Aabb::new(Vec3::new(-44.0, -1.0, -44.0), Vec3::new(44.0, 0.0, 44.0)),
            tile_top: Tile::Asphalt,
            tile_side: Tile::Asphalt,
            tile_bottom: Tile::Dirt,
            tint: [1.0, 1.0, 1.0],
            collides: true,
            conceal: false,
            unlit: false,
            tile_scale: 1.5,
        });

        // Road center lane dashed stripes (non-overlapping with sidewalks)
        for (z0, z1) in [(-37.0_f32, -21.5_f32), (21.5_f32, 37.0_f32)] {
            boxes.push(MapBox {
                tile_scale: 1.8,
                ..MapBox::decor(
                    Aabb::new(Vec3::new(-0.75, -0.015, z0), Vec3::new(0.75, 0.015, z1)),
                    Tile::RoadLine,
                    Tile::Asphalt,
                    Tile::Asphalt,
                    false,
                )
            });
        }

        // Concrete sidewalk apron wrapping the building (non-overlapping with interior floors)
        for (x0, z0, x1, z1) in [
            (-23.0_f32, -21.0_f32, 23.0_f32, -16.3_f32),
            (-23.0, 16.3, 23.0, 21.0),
            (-23.0, -16.3, -18.3, 16.3),
            (18.3, -16.3, 23.0, 16.3),
        ] {
            boxes.push(MapBox {
                tile_scale: 1.5,
                ..MapBox::decor(
                    Aabb::new(Vec3::new(x0, -0.02, z0), Vec3::new(x1, 0.02, z1)),
                    Tile::Concrete,
                    Tile::Concrete,
                    Tile::Concrete,
                    false,
                )
            });
        }

        // Building interior room floors (max.y = 0.03, cleanly partitioned)
        let floors = [
            // Central atrium & N/S hallway
            (-6.0_f32, -16.0_f32, 6.0_f32, 16.0_f32, Tile::TileFloor),
            // West & East mid-flank rooms
            (-18.0, -4.5, -6.0, 4.5, Tile::TileFloor),
            (6.0, -4.5, 18.0, 4.5, Tile::TileFloor),
            // Corner rooms NW/SE hardwood, NE/SW office carpet
            (-18.0, -16.0, -6.0, -4.5, Tile::WoodFloor),
            (6.0, 4.5, 18.0, 16.0, Tile::WoodFloor),
            (6.0, -16.0, 18.0, -4.5, Tile::CarpetOffice),
            (-18.0, 4.5, -6.0, 16.0, Tile::CarpetOffice),
        ];
        for (x0, z0, x1, z1, tile) in floors {
            boxes.push(MapBox {
                tile_scale: 1.6,
                ..MapBox::decor(
                    Aabb::new(Vec3::new(x0, -0.03, z0), Vec3::new(x1, 0.03, z1)),
                    tile,
                    tile,
                    tile,
                    false,
                )
            });
        }

        // Outer city perimeter walls (height 5.5m)
        boxes.push(MapBox::solid(Aabb::new(Vec3::new(-42.0, 0.0, -42.0), Vec3::new(42.0, 5.5, -40.0)), Tile::Concrete));
        boxes.push(MapBox::solid(Aabb::new(Vec3::new(-42.0, 0.0, 40.0), Vec3::new(42.0, 5.5, 42.0)), Tile::Concrete));
        boxes.push(MapBox::solid(Aabb::new(Vec3::new(-42.0, 0.0, -40.0), Vec3::new(-40.0, 5.5, 40.0)), Tile::Concrete));
        boxes.push(MapBox::solid(Aabb::new(Vec3::new(40.0, 0.0, -40.0), Vec3::new(42.0, 5.5, 40.0)), Tile::Concrete));

        // Helper functions for exact non-overlapping walls with clean doorways & windows
        let wall_x = |boxes: &mut Vec<MapBox>, z: f32, x0: f32, x1: f32, y0: f32, y1: f32, tile: Tile| {
            boxes.push(MapBox {
                tile_scale: 1.4,
                ..MapBox::solid(Aabb::new(Vec3::new(x0, y0, z - 0.3), Vec3::new(x1, y1, z + 0.3)), tile)
            });
        };
        let wall_z = |boxes: &mut Vec<MapBox>, x: f32, z0: f32, z1: f32, y0: f32, y1: f32, tile: Tile| {
            boxes.push(MapBox {
                tile_scale: 1.4,
                ..MapBox::solid(Aabb::new(Vec3::new(x - 0.3, y0, z0), Vec3::new(x + 0.3, y1, z1)), tile)
            });
        };

        // Building North & South exterior facades (z = ±16.0, height 4.2m)
        for z in [-16.0_f32, 16.0_f32] {
            wall_x(&mut boxes, z, -18.3, -13.0, 0.0, 4.2, Tile::Concrete);
            wall_x(&mut boxes, z, -13.0, -10.0, 0.0, 1.05, Tile::Brick); // window sill
            wall_x(&mut boxes, z, -13.0, -10.0, 2.6, 4.2, Tile::Concrete); // window lintel
            wall_x(&mut boxes, z, -10.0, -2.5, 0.0, 4.2, Tile::Concrete);
            wall_x(&mut boxes, z, -2.5, 2.5, 2.8, 4.2, Tile::Concrete); // wide main entrance lintel
            wall_x(&mut boxes, z, 2.5, 10.0, 0.0, 4.2, Tile::Concrete);
            wall_x(&mut boxes, z, 10.0, 13.0, 0.0, 1.05, Tile::Brick);
            wall_x(&mut boxes, z, 10.0, 13.0, 2.6, 4.2, Tile::Concrete);
            wall_x(&mut boxes, z, 13.0, 18.3, 0.0, 4.2, Tile::Concrete);
            // Rooftop parapet trim
            boxes.push(MapBox::decor(
                Aabb::new(Vec3::new(-18.5, 4.2, z - 0.45), Vec3::new(18.5, 4.85, z + 0.45)),
                Tile::StoneBrick,
                Tile::StoneBrick,
                Tile::Concrete,
                false,
            ));
        }

        // Building West & East exterior facades (x = ±18.0)
        for x in [-18.0_f32, 18.0_f32] {
            wall_z(&mut boxes, x, -15.7, -11.5, 0.0, 4.2, Tile::Concrete);
            wall_z(&mut boxes, x, -11.5, -8.5, 0.0, 1.05, Tile::Brick);
            wall_z(&mut boxes, x, -11.5, -8.5, 2.6, 4.2, Tile::Concrete);
            wall_z(&mut boxes, x, -8.5, -2.0, 0.0, 4.2, Tile::Concrete);
            wall_z(&mut boxes, x, -2.0, 2.0, 2.8, 4.2, Tile::Concrete); // side doorway lintel
            wall_z(&mut boxes, x, 2.0, 8.5, 0.0, 4.2, Tile::Concrete);
            wall_z(&mut boxes, x, 8.5, 11.5, 0.0, 1.05, Tile::Brick);
            wall_z(&mut boxes, x, 8.5, 11.5, 2.6, 4.2, Tile::Concrete);
            wall_z(&mut boxes, x, 11.5, 15.7, 0.0, 4.2, Tile::Concrete);
            boxes.push(MapBox::decor(
                Aabb::new(Vec3::new(x - 0.45, 4.2, -16.45), Vec3::new(x + 0.45, 4.85, 16.45)),
                Tile::StoneBrick,
                Tile::StoneBrick,
                Tile::Concrete,
                false,
            ));
        }

        // Inner atrium/corridor walls separating wings from central hall (x = ±6.0, Drywall)
        for x in [-6.0_f32, 6.0_f32] {
            wall_z(&mut boxes, x, -15.7, -10.5, 0.0, 4.2, Tile::Drywall);
            wall_z(&mut boxes, x, -10.5, -8.0, 2.8, 4.2, Tile::Drywall); // N corner room door
            wall_z(&mut boxes, x, -8.0, -2.0, 0.0, 4.2, Tile::Drywall);
            wall_z(&mut boxes, x, -2.0, 2.0, 2.8, 4.2, Tile::Drywall); // Atrium doorway
            wall_z(&mut boxes, x, 2.0, 8.0, 0.0, 4.2, Tile::Drywall);
            wall_z(&mut boxes, x, 8.0, 10.5, 2.8, 4.2, Tile::Drywall); // S corner room door
            wall_z(&mut boxes, x, 10.5, 15.7, 0.0, 4.2, Tile::Drywall);
        }

        // Room divider walls inside West & East wings (z = ±4.5, Drywall)
        for z in [-4.5_f32, 4.5_f32] {
            wall_x(&mut boxes, z, -17.7, -13.2, 0.0, 4.2, Tile::Drywall);
            wall_x(&mut boxes, z, -13.2, -10.8, 2.8, 4.2, Tile::Drywall); // room-to-room doorway
            wall_x(&mut boxes, z, -10.8, -6.3, 0.0, 4.2, Tile::Drywall);

            wall_x(&mut boxes, z, 6.3, 10.8, 0.0, 4.2, Tile::Drywall);
            wall_x(&mut boxes, z, 10.8, 13.2, 2.8, 4.2, Tile::Drywall); // room-to-room doorway
            wall_x(&mut boxes, z, 13.2, 17.7, 0.0, 4.2, Tile::Drywall);
        }

        // Roof slabs over side wings & N/S lobbies (leaving open-air Central Atrium x:-5.6..5.6, z:-6.5..6.5!)
        for (x0, z0, x1, z1) in [
            (-18.4_f32, -16.4_f32, -5.6_f32, 16.4_f32),
            (5.6, -16.4, 18.4, 16.4),
            (-5.6, -16.4, 5.6, -6.5),
            (-5.6, 6.5, 5.6, 16.4),
        ] {
            boxes.push(MapBox {
                tile_scale: 2.0,
                ..MapBox::solid(Aabb::new(Vec3::new(x0, 4.2, z0), Vec3::new(x1, 4.6, z1)), Tile::Concrete)
            });
            // Acoustic ceiling underside trim
            boxes.push(MapBox {
                tile_scale: 1.6,
                ..MapBox::decor(
                    Aabb::new(Vec3::new(x0 + 0.1, 4.16, z0 + 0.1), Vec3::new(x1 - 0.1, 4.2, z1 - 0.1)),
                    Tile::Concrete,
                    Tile::Ceiling,
                    Tile::Ceiling,
                    false,
                )
            });
        }

        // Glowing warm ceiling lights inside every room + N/S lobby
        for (lx, lz) in [
            (-12.0_f32, -10.5_f32), (12.0, -10.5),
            (-12.0, 0.0), (12.0, 0.0),
            (-12.0, 10.5), (12.0, 10.5),
            (0.0, -11.5), (0.0, 11.5),
        ] {
            boxes.push(MapBox::decor(
                Aabb::from_center_size(Vec3::new(lx, 4.08, lz), Vec3::new(1.8, 0.14, 1.8)),
                Tile::Lantern,
                Tile::Lantern,
                Tile::Lantern,
                true,
            ));
        }

        // Central Atrium tactical planter/monument cover
        boxes.push(MapBox::solid(
            Aabb::from_center_size(Vec3::new(0.0, 0.58, 0.0), Vec3::new(2.6, 1.16, 2.6)),
            Tile::Concrete,
        ));
        boxes.push(MapBox::decor(
            Aabb::from_center_size(Vec3::new(0.0, 1.24, 0.0), Vec3::new(2.8, 0.16, 2.8)),
            Tile::Planks,
            Tile::Planks,
            Tile::Planks,
            false,
        ));
        boxes.push(MapBox::decor(
            Aabb::from_center_size(Vec3::new(0.0, 1.62, 0.0), Vec3::new(0.6, 0.6, 0.6)),
            Tile::Lantern,
            Tile::Lantern,
            Tile::Lantern,
            true,
        ));

        // Symmetric interior room furniture + exterior street cover helper
        let mut add_sym = |cx: f32, cy: f32, cz: f32, sx: f32, sy: f32, sz: f32, tile: Tile, collides: bool, unlit: bool| {
            let b = MapBox {
                aabb: Aabb::from_center_size(Vec3::new(cx, cy, cz), Vec3::new(sx, sy, sz)),
                tile_top: tile,
                tile_side: tile,
                tile_bottom: tile,
                tint: [1.0, 1.0, 1.0],
                collides,
                conceal: false,
                unlit,
                tile_scale: 1.0,
            };
            boxes.push(b);
            if cx.abs() > 0.01 || cz.abs() > 0.01 {
                boxes.push(MapBox {
                    aabb: Aabb::from_center_size(Vec3::new(-cx, cy, -cz), Vec3::new(sx, sy, sz)),
                    ..b
                });
            }
        };

        // Corner room desks & stacked supply boxes
        add_sym(14.6, 0.55, 11.2, 2.8, 1.1, 1.2, Tile::Planks, true, false);
        add_sym(-14.6, 0.55, 11.2, 1.2, 1.1, 2.8, Tile::Planks, true, false);
        add_sym(8.6, 0.65, 12.8, 1.4, 1.3, 1.4, Tile::Crate, true, false);
        add_sym(-8.6, 0.65, 12.8, 1.4, 1.3, 1.4, Tile::Crate, true, false);

        // Mid-flank room tactical counter cover
        add_sym(12.0, 0.6, 0.0, 1.4, 1.2, 3.2, Tile::Brick, true, false);

        // Atrium side crouch benches
        add_sym(3.8, 0.45, -3.8, 1.6, 0.9, 0.8, Tile::Sandstone, true, false);
        add_sym(-3.8, 0.45, -3.8, 0.8, 0.9, 1.6, Tile::Sandstone, true, false);

        // Exterior spawn street cover (Jersey barriers, crates, delivery vans)
        add_sym(0.0, 0.65, 25.5, 4.8, 1.3, 0.9, Tile::Concrete, true, false);
        add_sym(10.5, 1.3, 25.5, 2.6, 2.6, 5.6, Tile::WoolRed, true, false); // parked van body
        add_sym(10.5, 2.75, 25.5, 2.7, 0.3, 5.8, Tile::IronBlock, false, false);
        add_sym(-10.5, 1.3, 25.5, 2.6, 2.6, 5.6, Tile::WoolBlue, true, false);
        add_sym(-10.5, 2.75, 25.5, 2.7, 0.3, 5.8, Tile::IronBlock, false, false);

        // Street crates & side alley cover
        add_sym(28.0, 0.65, 8.0, 2.0, 1.3, 2.0, Tile::Crate, true, false);
        add_sym(28.0, 1.85, 8.0, 1.1, 1.1, 1.1, Tile::Crate, true, false);
        add_sym(-28.0, 0.65, 8.0, 3.2, 1.3, 1.0, Tile::Concrete, true, false);

        // Warm exterior street lamps framing main entrances
        for (sx, sz) in [(5.2_f32, 21.0_f32), (-5.2, 21.0), (5.2, -21.0), (-5.2, -21.0), (23.0, 0.0), (-23.0, 0.0)] {
            boxes.push(MapBox::decor(
                Aabb::from_center_size(Vec3::new(sx, 2.4, sz), Vec3::new(0.32, 4.8, 0.32)),
                Tile::LampPost,
                Tile::LampPost,
                Tile::LampPost,
                false,
            ));
            boxes.push(MapBox::decor(
                Aabb::from_center_size(Vec3::new(sx, 5.05, sz), Vec3::new(0.75, 0.65, 0.75)),
                Tile::Lantern,
                Tile::Lantern,
                Tile::Lantern,
                true,
            ));
        }

        // Distant blocky city skyline silhouettes beyond the perimeter walls
        let skyline: [(f32, f32, f32, f32, f32); 14] = [
            (-36.0, -58.0, 18.0, 28.0, 14.0),
            (-12.0, -62.0, 16.0, 38.0, 16.0),
            (14.0, -59.0, 20.0, 24.0, 14.0),
            (38.0, -60.0, 16.0, 32.0, 14.0),
            (-36.0, 58.0, 18.0, 30.0, 14.0),
            (-8.0, 61.0, 18.0, 22.0, 16.0),
            (16.0, 60.0, 16.0, 40.0, 14.0),
            (38.0, 58.0, 16.0, 26.0, 14.0),
            (-59.0, -28.0, 14.0, 34.0, 20.0),
            (-60.0, 2.0, 16.0, 24.0, 18.0),
            (-58.0, 30.0, 14.0, 36.0, 18.0),
            (59.0, -24.0, 14.0, 28.0, 20.0),
            (60.0, 4.0, 16.0, 38.0, 18.0),
            (58.0, 30.0, 14.0, 26.0, 18.0),
        ];
        for (bx, bz, w, h, d) in skyline {
            boxes.push(MapBox {
                tile_scale: 4.0,
                ..MapBox::decor(
                    Aabb::from_center_size(Vec3::new(bx, h * 0.5 - 1.0, bz), Vec3::new(w, h, d)),
                    Tile::Concrete,
                    Tile::SkylineWindow,
                    Tile::Concrete,
                    false,
                )
            });
        }

        Self {
            id: MapId::Urban,
            boxes,
            clouds: Self::default_clouds(),
            spawn_a: Vec3::new(0.0, 0.0, -33.0),
            spawn_b: Vec3::new(0.0, 0.0, 33.0),
            practice_dummy: Vec3::new(0.0, 0.0, -14.0),
        }
    }

    /// Symmetric Jungle Ruins arena with thick tree trunks for hard cover,
    /// dense hideable bush clusters (walk-in concealment), fallen logs, and mossy stone shrine.
    fn build_jungle() -> Self {
        let mut boxes = Vec::with_capacity(280);

        // Deep emerald mossy jungle floor
        boxes.push(MapBox {
            aabb: Aabb::new(Vec3::new(-44.0, -1.0, -44.0), Vec3::new(44.0, 0.0, 44.0)),
            tile_top: Tile::JungleGrass,
            tile_side: Tile::JungleDirt,
            tile_bottom: Tile::JungleDirt,
            tint: [1.0, 1.0, 1.0],
            collides: true,
            conceal: false,
            unlit: false,
            tile_scale: 1.4,
        });

        // Damp jungle dirt trail (non-overlapping cross)
        boxes.push(MapBox {
            tile_scale: 1.5,
            ..MapBox::decor(
                Aabb::new(Vec3::new(-2.2, -0.02, -37.0), Vec3::new(2.2, 0.02, 37.0)),
                Tile::JungleDirt,
                Tile::JungleDirt,
                Tile::JungleDirt,
                false,
            )
        });
        for (x0, x1) in [(-28.0_f32, -2.2_f32), (2.2_f32, 28.0_f32)] {
            boxes.push(MapBox {
                tile_scale: 1.5,
                ..MapBox::decor(
                    Aabb::new(Vec3::new(x0, -0.02, -2.0), Vec3::new(x1, 0.02, 2.0)),
                    Tile::JungleDirt,
                    Tile::JungleDirt,
                    Tile::JungleDirt,
                    false,
                )
            });
        }

        // Natural mossy stone cliff perimeter walls (height 5.5m)
        boxes.push(MapBox::solid(Aabb::new(Vec3::new(-42.0, 0.0, -42.0), Vec3::new(42.0, 5.5, -40.0)), Tile::MossyStone));
        boxes.push(MapBox::solid(Aabb::new(Vec3::new(-42.0, 0.0, 40.0), Vec3::new(42.0, 5.5, 42.0)), Tile::MossyStone));
        boxes.push(MapBox::solid(Aabb::new(Vec3::new(-42.0, 0.0, -40.0), Vec3::new(-40.0, 5.5, 40.0)), Tile::MossyStone));
        boxes.push(MapBox::solid(Aabb::new(Vec3::new(40.0, 0.0, -40.0), Vec3::new(42.0, 5.5, 40.0)), Tile::MossyStone));

        // Central Ancient Mossy Shrine (step-up 0.40m platform + 4 pillars + altar lantern)
        boxes.push(MapBox::solid(
            Aabb::from_center_size(Vec3::new(0.0, 0.20, 0.0), Vec3::new(7.4, 0.40, 7.4)),
            Tile::MossyStone,
        ));
        for px in [-2.9_f32, 2.9_f32] {
            for pz in [-2.9_f32, 2.9_f32] {
                boxes.push(MapBox::solid(
                    Aabb::from_center_size(Vec3::new(px, 1.9, pz), Vec3::new(0.9, 3.0, 0.9)),
                    Tile::MossyStone,
                ));
            }
        }
        boxes.push(MapBox::solid(
            Aabb::from_center_size(Vec3::new(0.0, 1.02, 0.0), Vec3::new(2.0, 1.24, 2.0)),
            Tile::MossyStone,
        ));
        boxes.push(MapBox::decor(
            Aabb::from_center_size(Vec3::new(0.0, 1.92, 0.0), Vec3::new(0.75, 0.75, 0.75)),
            Tile::Lantern,
            Tile::Lantern,
            Tile::Lantern,
            true,
        ));

        // Giant Jungle Trees (thick colliding trunks + high leafy canopies so sightlines stay clean)
        let trees: [(f32, f32, f32); 10] = [
            (9.5, 11.0, 1.35),
            (-9.5, 13.5, 1.35),
            (18.0, 5.5, 1.45),
            (-18.0, 7.0, 1.45),
            (25.0, 18.0, 1.55),
            (-24.0, 21.0, 1.50),
            (12.0, 26.0, 1.35),
            (-13.0, 27.0, 1.35),
            (32.5, 4.0, 1.60),
            (31.0, 29.0, 1.55),
        ];
        for (tx, tz, trunk_w) in trees {
            for sign in [1.0_f32, -1.0_f32] {
                let x = tx * sign;
                let z = tz * sign;
                boxes.push(MapBox {
                    aabb: Aabb::from_center_size(Vec3::new(x, 2.4, z), Vec3::new(trunk_w, 4.8, trunk_w)),
                    tile_top: Tile::LogTop,
                    tile_side: Tile::JungleLog,
                    tile_bottom: Tile::LogTop,
                    tint: [1.0, 1.0, 1.0],
                    collides: true,
                    conceal: false,
                    unlit: false,
                    tile_scale: 1.0,
                });
                // High layered tropical canopy
                let c_w = trunk_w * 3.8;
                boxes.push(MapBox::decor(
                    Aabb::from_center_size(Vec3::new(x, 5.1, z), Vec3::new(c_w, 1.3, c_w)),
                    Tile::JungleLeaves,
                    Tile::JungleLeaves,
                    Tile::JungleLeaves,
                    false,
                ));
                boxes.push(MapBox::decor(
                    Aabb::from_center_size(Vec3::new(x, 6.3, z), Vec3::new(c_w * 0.68, 1.2, c_w * 0.68)),
                    Tile::JungleLeaves,
                    Tile::JungleLeaves,
                    Tile::JungleLeaves,
                    false,
                ));
            }
        }

        // Dense hideable bush clusters (players walk & crouch right inside them!)
        let bushes: [(f32, f32, f32, f32, f32); 12] = [
            (5.4, 5.4, 2.9, 1.75, 2.9),
            (-5.4, 5.4, 2.9, 1.75, 2.9),
            (6.0, 17.5, 3.3, 1.75, 2.7),
            (-5.8, 18.0, 3.1, 1.7, 2.8),
            (15.0, 14.5, 3.4, 1.8, 3.0),
            (-15.5, 13.0, 3.2, 1.75, 3.0),
            (22.0, 0.5, 3.2, 1.75, 3.4),
            (22.5, 12.5, 3.0, 1.7, 2.8),
            (-22.5, 14.5, 3.2, 1.75, 2.8),
            (3.6, 25.0, 3.0, 1.65, 2.6),
            (-3.8, 25.5, 3.0, 1.65, 2.6),
            (17.5, 26.0, 3.4, 1.8, 2.8),
        ];
        for (bx, bz, sx, sy, sz) in bushes {
            for sign in [1.0_f32, -1.0_f32] {
                let x = bx * sign;
                let z = bz * sign;
                boxes.push(MapBox::bush(Aabb::from_center_size(
                    Vec3::new(x, sy * 0.5, z),
                    Vec3::new(sx, sy, sz),
                )));
                // Fluffy side skirt tuft so bushes feel organic and lush
                boxes.push(MapBox::bush(Aabb::from_center_size(
                    Vec3::new(x + sx * 0.34 * sign, 0.55, z + sz * 0.25 * sign),
                    Vec3::new(sx * 0.52, 1.1, sz * 0.52),
                )));
            }
        }

        // Fallen mossy logs & broken ancient ruin walls (crouch/peek cover)
        let mut add_sym = |cx: f32, cy: f32, cz: f32, sx: f32, sy: f32, sz: f32, tile: Tile, unlit: bool, collides: bool| {
            let b = MapBox {
                aabb: Aabb::from_center_size(Vec3::new(cx, cy, cz), Vec3::new(sx, sy, sz)),
                tile_top: tile,
                tile_side: tile,
                tile_bottom: tile,
                tint: [1.0, 1.0, 1.0],
                collides,
                conceal: false,
                unlit,
                tile_scale: 1.0,
            };
            boxes.push(b);
            boxes.push(MapBox {
                aabb: Aabb::from_center_size(Vec3::new(-cx, cy, -cz), Vec3::new(sx, sy, sz)),
                ..b
            });
        };

        // Fallen logs
        add_sym(11.0, 0.52, 5.5, 4.6, 1.04, 1.0, Tile::JungleLog, false, true);
        add_sym(-12.5, 0.52, 2.5, 1.0, 1.04, 4.4, Tile::JungleLog, false, true);
        // Broken mossy stone ruin walls
        add_sym(0.0, 0.72, 27.5, 4.6, 1.44, 0.9, Tile::MossyStone, false, true);
        add_sym(8.5, 1.1, 21.0, 2.8, 2.2, 1.0, Tile::MossyStone, false, true);
        add_sym(-26.5, 1.1, 6.0, 1.0, 2.2, 4.2, Tile::MossyStone, false, true);
        // Warm amber ruin lanterns seated flush atop mossy stone walls
        add_sym(1.95, 1.715, 27.5, 0.55, 0.55, 0.55, Tile::Lantern, true, false);
        add_sym(8.5, 2.475, 21.0, 0.55, 0.55, 0.55, Tile::Lantern, true, false);

        // Wildflowers popping against emerald moss
        for (fx, fz, tile) in [
            (4.2, 11.0, Tile::FlowerYellow),
            (-4.6, 13.0, Tile::FlowerRed),
            (14.0, 22.0, Tile::FlowerRed),
            (-16.0, 19.5, Tile::FlowerYellow),
            (25.0, 8.0, Tile::FlowerYellow),
        ] {
            for sign in [1.0_f32, -1.0_f32] {
                boxes.push(MapBox::decor(
                    Aabb::from_center_size(Vec3::new(fx * sign, 0.22, fz * sign), Vec3::new(0.32, 0.44, 0.32)),
                    tile,
                    tile,
                    tile,
                    false,
                ));
            }
        }

        // Lush tall outer jungle ridges beyond the cliff walls
        for (hx, hy, hz, sx, sy, sz) in [
            (0.0_f32, 4.0_f32, -56.0_f32, 56.0_f32, 8.0_f32, 16.0_f32),
            (-26.0, 7.5, -58.0, 30.0, 15.0, 14.0),
            (28.0, 6.5, -57.0, 26.0, 13.0, 12.0),
            (0.0, 4.0, 56.0, 56.0, 8.0, 16.0),
            (26.0, 7.5, 58.0, 30.0, 15.0, 14.0),
            (-28.0, 6.5, 57.0, 26.0, 13.0, 12.0),
            (-56.0, 4.5, 0.0, 16.0, 9.0, 54.0),
            (-58.0, 8.5, -24.0, 14.0, 17.0, 22.0),
            (-58.0, 7.0, 26.0, 14.0, 14.0, 22.0),
            (56.0, 4.5, 0.0, 16.0, 9.0, 54.0),
            (58.0, 8.5, 24.0, 14.0, 17.0, 22.0),
            (58.0, 7.0, -26.0, 14.0, 14.0, 22.0),
        ] {
            boxes.push(MapBox::decor(
                Aabb::from_center_size(Vec3::new(hx, hy - 1.0, hz), Vec3::new(sx, sy, sz)),
                Tile::JungleGrass,
                Tile::JungleDirt,
                Tile::JungleDirt,
                false,
            ));
        }

        Self {
            id: MapId::Jungle,
            boxes,
            clouds: Self::default_clouds(),
            spawn_a: Vec3::new(0.0, 0.0, -33.0),
            spawn_b: Vec3::new(0.0, 0.0, 33.0),
            practice_dummy: Vec3::new(2.5, 0.0, -15.0),
        }
    }

    /// True if a player's center/torso position is hidden inside a Jungle bush cluster.
    pub fn is_concealed(&self, pos: Vec3) -> bool {
        let p = Vec3::new(pos.x, pos.y + 0.85, pos.z);
        for b in &self.boxes {
            if !b.conceal {
                continue;
            }
            if p.x >= b.aabb.min.x
                && p.x <= b.aabb.max.x
                && p.z >= b.aabb.min.z
                && p.z <= b.aabb.max.z
                && p.y >= b.aabb.min.y
                && p.y <= b.aabb.max.y + 0.2
            {
                return true;
            }
        }
        false
    }

    pub fn radar_rects(&self) -> Vec<RadarRect> {
        let mut rects = Vec::new();
        for b in &self.boxes {
            if b.aabb.max.y <= 0.1 {
                continue;
            }
            // Skip ceilings/roofs and high non-colliding foliage/skyline so radar shows floorplan cleanly
            if !b.collides && !b.conceal {
                continue;
            }
            if b.aabb.min.y >= 3.5 {
                continue;
            }
            let w = b.aabb.max.x - b.aabb.min.x;
            let h = b.aabb.max.z - b.aabb.min.z;
            // Skip perimeter walls
            if w > 70.0 || h > 70.0 {
                continue;
            }
            let kind = if b.conceal {
                5
            } else {
                match b.tile_side {
                    Tile::WoolRed => 1,
                    Tile::WoolBlue => 2,
                    Tile::Crate | Tile::Planks | Tile::LogSide => 3,
                    Tile::MossyCobble | Tile::MossyStone => 4,
                    Tile::JungleLog => 6,
                    _ => 0,
                }
            };
            rects.push(RadarRect {
                x: b.aabb.min.x,
                z: b.aabb.min.z,
                w,
                h,
                kind,
            });
        }
        rects
    }

    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<(f32, Vec3)> {
        let mut best_t = max_dist;
        let mut best_n = Vec3::zero();
        let mut hit = false;

        for b in &self.boxes {
            if !b.collides {
                continue;
            }
            if let Some((t, n)) = ray_aabb(origin, dir, &b.aabb, best_t) {
                best_t = t;
                best_n = n;
                hit = true;
            }
        }

        if hit {
            Some((best_t, best_n))
        } else {
            None
        }
    }

    /// Resolve player cylinder-like AABB collision against all colliding map boxes.
    pub fn resolve_player(
        &self,
        pos: &mut Vec3,
        vel: &mut Vec3,
        radius: f32,
        height: f32,
        on_ground: &mut bool,
    ) {
        *on_ground = false;

        for b in &self.boxes {
            if !b.collides {
                continue;
            }
            let p_min_x = pos.x - radius;
            let p_max_x = pos.x + radius;
            let p_min_z = pos.z - radius;
            let p_max_z = pos.z + radius;
            let p_min_y = pos.y;
            let p_max_y = pos.y + height;

            if p_max_x <= b.aabb.min.x
                || p_min_x >= b.aabb.max.x
                || p_max_z <= b.aabb.min.z
                || p_min_z >= b.aabb.max.z
                || p_max_y <= b.aabb.min.y
                || p_min_y >= b.aabb.max.y
            {
                continue;
            }

            let overlap_x1 = p_max_x - b.aabb.min.x;
            let overlap_x2 = b.aabb.max.x - p_min_x;
            let overlap_z1 = p_max_z - b.aabb.min.z;
            let overlap_z2 = b.aabb.max.z - p_min_z;
            let overlap_y1 = p_max_y - b.aabb.min.y;
            let overlap_y2 = b.aabb.max.y - p_min_y;

            let min_x = overlap_x1.min(overlap_x2);
            let min_z = overlap_z1.min(overlap_z2);
            let min_y = overlap_y1.min(overlap_y2);

            // Step-up support for low platforms (<= 0.5m)
            if overlap_y2 > 0.0 && overlap_y2 <= 0.5 && vel.y <= 0.1 {
                pos.y = b.aabb.max.y;
                vel.y = 0.0;
                *on_ground = true;
                continue;
            }

            if min_y <= min_x && min_y <= min_z {
                if overlap_y2 < overlap_y1 {
                    pos.y = b.aabb.max.y;
                    if vel.y < 0.0 {
                        vel.y = 0.0;
                    }
                    *on_ground = true;
                } else {
                    pos.y = b.aabb.min.y - height;
                    if vel.y > 0.0 {
                        vel.y = 0.0;
                    }
                }
            } else if min_x < min_z {
                if overlap_x1 < overlap_x2 {
                    pos.x = b.aabb.min.x - radius;
                } else {
                    pos.x = b.aabb.max.x + radius;
                }
                vel.x = 0.0;
            } else {
                if overlap_z1 < overlap_z2 {
                    pos.z = b.aabb.min.z - radius;
                } else {
                    pos.z = b.aabb.max.z + radius;
                }
                vel.z = 0.0;
            }
        }

        // Clamp inside outer walls just in case
        pos.x = pos.x.clamp(-ARENA_HALF + radius, ARENA_HALF - radius);
        pos.z = pos.z.clamp(-ARENA_HALF + radius, ARENA_HALF - radius);
        if pos.y < 0.0 {
            pos.y = 0.0;
            vel.y = 0.0;
            *on_ground = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawns_are_clear_and_paths_do_not_overlap() {
        let map = ArenaMap::build();
        // Spawns must be symmetric across origin and unblocked vertically
        assert!((map.spawn_a.x + map.spawn_b.x).abs() < 1e-4);
        assert!((map.spawn_a.z + map.spawn_b.z).abs() < 1e-4);
        assert!(map.raycast(map.spawn_a.add(Vec3::new(0.0, 1.0, 0.0)), Vec3::new(0.0, 1.0, 0.0), 3.0).is_none());
        assert!(map.raycast(map.spawn_b.add(Vec3::new(0.0, 1.0, 0.0)), Vec3::new(0.0, 1.0, 0.0), 3.0).is_none());

        // Stone path strips must not overlap horizontally (prevents Z-fighting)
        let paths: Vec<&MapBox> = map
            .boxes
            .iter()
            .filter(|b| !b.collides && (b.aabb.max.y - 0.02).abs() < 1e-4)
            .collect();
        assert_eq!(paths.len(), 3);
        for i in 0..paths.len() {
            for j in (i + 1)..paths.len() {
                let a = &paths[i].aabb;
                let b = &paths[j].aabb;
                let overlap_x = a.max.x > b.min.x && a.min.x < b.max.x;
                let overlap_z = a.max.z > b.min.z && a.min.z < b.max.z;
                assert!(!(overlap_x && overlap_z), "path boxes {i} and {j} overlap");
            }
        }
    }

    #[test]
    fn player_collides_with_floor_and_wall() {
        let map = ArenaMap::build();
        let mut pos = Vec3::new(0.0, -0.2, 0.0);
        let mut vel = Vec3::new(0.0, -5.0, 0.0);
        let mut on_ground = false;
        map.resolve_player(&mut pos, &mut vel, 0.36, 1.82, &mut on_ground);
        assert!(on_ground);
        assert!(pos.y >= 0.0);

        let mut wpos = Vec3::new(40.5, 0.5, 0.0);
        let mut wvel = Vec3::new(5.0, 0.0, 0.0);
        map.resolve_player(&mut wpos, &mut wvel, 0.36, 1.82, &mut on_ground);
        assert!(wpos.x <= ARENA_HALF - 0.36 + 1e-4);
    }

    #[test]
    fn urban_building_doorways_open_and_floors_non_overlapping() {
        let map = ArenaMap::build_for(MapId::Urban);
        assert_eq!(map.id, MapId::Urban);

        // Main north/south entrances, side doors, atrium doors, and room-to-room doors must be passable at chest height
        assert!(map.raycast(Vec3::new(0.0, 1.2, -18.0), Vec3::new(0.0, 0.0, 1.0), 4.0).is_none());
        assert!(map.raycast(Vec3::new(0.0, 1.2, 18.0), Vec3::new(0.0, 0.0, -1.0), 4.0).is_none());
        assert!(map.raycast(Vec3::new(-20.0, 1.2, 0.0), Vec3::new(1.0, 0.0, 0.0), 4.0).is_none());
        assert!(map.raycast(Vec3::new(20.0, 1.2, 0.0), Vec3::new(-1.0, 0.0, 0.0), 4.0).is_none());
        assert!(map.raycast(Vec3::new(12.0, 1.2, -6.5), Vec3::new(0.0, 0.0, 1.0), 4.0).is_none());
        assert!(map.raycast(Vec3::new(-12.0, 1.2, 6.5), Vec3::new(0.0, 0.0, -1.0), 4.0).is_none());
        assert!(map.raycast(Vec3::new(4.0, 1.2, -9.2), Vec3::new(1.0, 0.0, 0.0), 4.0).is_none());
        assert!(map.raycast(Vec3::new(-4.0, 1.2, 9.2), Vec3::new(-1.0, 0.0, 0.0), 4.0).is_none());

        // Windows must let shots pass above sill (y=1.6) while blocking low crouch (y=0.5)
        assert!(map.raycast(Vec3::new(11.5, 1.6, -18.0), Vec3::new(0.0, 0.0, 1.0), 4.0).is_none());
        assert!(map.raycast(Vec3::new(11.5, 0.5, -18.0), Vec3::new(0.0, 0.0, 1.0), 4.0).is_some());

        // Interior floor slabs (max.y = 0.03) must not overlap
        let floors: Vec<&MapBox> = map
            .boxes
            .iter()
            .filter(|b| !b.collides && (b.aabb.max.y - 0.03).abs() < 1e-4)
            .collect();
        for i in 0..floors.len() {
            for j in (i + 1)..floors.len() {
                let a = &floors[i].aabb;
                let b = &floors[j].aabb;
                let overlap_x = a.max.x > b.min.x && a.min.x < b.max.x;
                let overlap_z = a.max.z > b.min.z && a.min.z < b.max.z;
                assert!(!(overlap_x && overlap_z), "urban floor {i} and {j} overlap");
            }
        }

        // Radar should omit overhead roof slabs
        assert!(map.radar_rects().iter().all(|r| r.w < 25.0 || r.h < 25.0));
    }

    #[test]
    fn jungle_bushes_conceal_without_blocking_and_trees_block() {
        let map = ArenaMap::build_for(MapId::Jungle);
        assert_eq!(map.id, MapId::Jungle);

        // Bush cluster at (5.4, 5.4) must conceal player and not block bullets/movement
        assert!(map.is_concealed(Vec3::new(5.4, 0.0, 5.4)));
        assert!(!map.is_concealed(Vec3::new(0.0, 0.0, -33.0)));
        assert!(map.raycast(Vec3::new(5.4, 1.0, 2.0), Vec3::new(0.0, 0.0, 1.0), 6.0).is_none());

        // Thick jungle tree trunk at (9.5, 11.0) must be solid hard cover
        assert!(map.raycast(Vec3::new(9.5, 1.2, 8.0), Vec3::new(0.0, 0.0, 1.0), 6.0).is_some());

        // Dirt trails (max.y = 0.02) must not overlap
        let trails: Vec<&MapBox> = map
            .boxes
            .iter()
            .filter(|b| !b.collides && (b.aabb.max.y - 0.02).abs() < 1e-4)
            .collect();
        for i in 0..trails.len() {
            for j in (i + 1)..trails.len() {
                let a = &trails[i].aabb;
                let b = &trails[j].aabb;
                let overlap_x = a.max.x > b.min.x && a.min.x < b.max.x;
                let overlap_z = a.max.z > b.min.z && a.min.z < b.max.z;
                assert!(!(overlap_x && overlap_z), "jungle trail {i} and {j} overlap");
            }
        }

        // Radar should expose both bush clusters (kind 5) and tree trunks (kind 6)
        let radar = map.radar_rects();
        assert!(radar.iter().any(|r| r.kind == 5));
        assert!(radar.iter().any(|r| r.kind == 6));
    }
}
