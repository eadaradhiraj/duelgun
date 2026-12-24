/// Procedural 16x16 Minecraft-style pixel art texture atlas (16x16 tiles = 256x256 RGBA).
/// Zero external assets required; uploaded to WebGL2 with NEAREST filtering for crisp voxels.

pub const ATLAS_TILES_PER_ROW: usize = 16;
pub const TILE_SIZE: usize = 16;
pub const ATLAS_SIZE: usize = ATLAS_TILES_PER_ROW * TILE_SIZE; // 256

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Tile {
    GrassTop = 0,
    GrassSide = 1,
    Dirt = 2,
    Cobble = 3,
    StoneBrick = 4,
    Planks = 5,
    LogSide = 6,
    LogTop = 7,
    Leaves = 8,
    Crate = 9,
    Brick = 10,
    Sandstone = 11,
    WoolRed = 12,
    WoolBlue = 13,
    Lantern = 14,
    GoldBlock = 15,

    // Row 1
    GunMetal = 16,
    GunDark = 17,
    GunWood = 18,
    SightGreen = 19,
    Smoke = 20,
    FlowerRed = 21,
    FlowerYellow = 22,
    Cloud = 23,
    MossyCobble = 24,
    SandstoneTop = 25,
    IronBlock = 26,
    BorderWall = 27,
    Granite = 28,
    TntSide = 29,
    TntTop = 30,
    White = 31,

    // Row 2 — Player Character (Team 0/1 soldier)
    HeadFront = 32,
    HeadBack = 33,
    HeadSide = 34,
    HelmetTop = 35,
    TorsoFront = 36,
    TorsoBack = 37,
    TorsoSide = 38,
    Sleeve = 39,
    Pants = 40,
    Boot = 41,
    Skin = 42,
    Hair = 43,

    // Row 3 — Urban & Jungle environments
    Asphalt = 48,
    Concrete = 49,
    Drywall = 50,
    TileFloor = 51,
    WoodFloor = 52,
    RoadLine = 53,
    Ceiling = 54,
    CarpetOffice = 55,
    JungleGrass = 56,
    JungleDirt = 57,
    JungleLog = 58,
    JungleLeaves = 59,
    JungleBush = 60,
    MossyStone = 61,
    LampPost = 62,
    SkylineWindow = 63,
}

#[inline]
pub fn tile_uv_rect(tile: Tile) -> (f32, f32, f32, f32) {
    let idx = tile as usize;
    let tx = (idx % ATLAS_TILES_PER_ROW) as f32;
    let ty = (idx / ATLAS_TILES_PER_ROW) as f32;
    let step = 1.0 / ATLAS_TILES_PER_ROW as f32;
    (tx * step, ty * step, (tx + 1.0) * step, (ty + 1.0) * step)
}

/// Deterministic integer hash for crisp pixel noise.
#[inline]
fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263) ^ seed.wrapping_mul(2147483647);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^ (h >> 16)
}

#[inline]
fn clamp_u8(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

fn set_px(buf: &mut [u8], tile: Tile, x: usize, y: usize, rgb: [u8; 3]) {
    set_pxa(buf, tile, x, y, [rgb[0], rgb[1], rgb[2], 255]);
}

fn set_pxa(buf: &mut [u8], tile: Tile, x: usize, y: usize, rgba: [u8; 4]) {
    let idx = tile as usize;
    let ox = (idx % ATLAS_TILES_PER_ROW) * TILE_SIZE;
    let oy = (idx / ATLAS_TILES_PER_ROW) * TILE_SIZE;
    let px = ox + x;
    let py = oy + y;
    let i = (py * ATLAS_SIZE + px) * 4;
    buf[i] = rgba[0];
    buf[i + 1] = rgba[1];
    buf[i + 2] = rgba[2];
    buf[i + 3] = rgba[3];
}

fn shade(base: [u8; 3], delta: i32) -> [u8; 3] {
    [
        clamp_u8(base[0] as i32 + delta),
        clamp_u8(base[1] as i32 + delta),
        clamp_u8(base[2] as i32 + delta),
    ]
}

pub fn build_atlas_rgba() -> Vec<u8> {
    let mut buf = vec![255u8; ATLAS_SIZE * ATLAS_SIZE * 4];

    for y in 0..TILE_SIZE {
        for x in 0..TILE_SIZE {
            let xu = x as u32;
            let yu = y as u32;
            let n = (hash(xu, yu, 1) % 32) as i32 - 16;

            // Grass Top (vibrant dappled Minecraft grass)
            let g_base = if (hash(xu, yu, 2) % 9) == 0 {
                [82, 152, 54]
            } else if (hash(xu, yu, 3) % 7) == 0 {
                [112, 186, 72]
            } else {
                [98, 170, 62]
            };
            set_px(&mut buf, Tile::GrassTop, x, y, shade(g_base, n / 2));

            // Dirt
            let d_noise = (hash(xu, yu, 4) % 28) as i32 - 14;
            let d_base = if (hash(xu, yu, 5) % 13) == 0 {
                [108, 76, 48]
            } else if (hash(xu, yu, 6) % 11) == 0 {
                [148, 108, 72]
            } else {
                [130, 92, 60]
            };
            set_px(&mut buf, Tile::Dirt, x, y, shade(d_base, d_noise / 2));

            // Grass Side (top 3-5 pixels overhanging green grass, rest dirt)
            // Note: v=0 is bottom in our cube UV mapping -> y=15 is top!
            let overhang = 12 - (hash(xu, 0, 7) % 3) as usize;
            if y >= overhang {
                let edge_dark = if y == overhang { -22 } else { n / 2 };
                set_px(&mut buf, Tile::GrassSide, x, y, shade([96, 168, 60], edge_dark));
            } else {
                let under_shadow = if y + 1 == overhang { -26 } else { d_noise / 2 };
                set_px(&mut buf, Tile::GrassSide, x, y, shade(d_base, under_shadow));
            }

            // Cobblestone (soft interlocking stones — cleaner readability at distance)
            let cell_x = x / 4;
            let cell_y = y / 4;
            let offset_x = (x + if cell_y % 2 == 1 { 2 } else { 0 }) % 4;
            let local_y = y % 4;
            let c_var = (hash(cell_x as u32 + if cell_y % 2 == 1 { 7 } else { 0 }, cell_y as u32, 10) % 24) as i32 - 12;
            let is_mortar = offset_x == 0 || local_y == 0;
            let cobble_col = if is_mortar {
                shade([104, 106, 110], n / 4)
            } else if offset_x == 1 && local_y == 3 {
                shade([150, 152, 156], c_var / 2)
            } else {
                shade([132, 134, 138], c_var + n / 4)
            };
            set_px(&mut buf, Tile::Cobble, x, y, cobble_col);

            // Mossy Cobble
            let mossy = (hash(xu, yu, 11) % 4 == 0 && y < 10) || (is_mortar && hash(xu, yu, 12) % 3 == 0);
            set_px(
                &mut buf,
                Tile::MossyCobble,
                x,
                y,
                if mossy { shade([78, 122, 58], n / 2) } else { cobble_col },
            );

            // Stone Brick (crisp offset masonry)
            let sb_row = y / 8;
            let sb_x = (x + if sb_row == 1 { 8 } else { 0 }) % 16;
            let sb_y = y % 8;
            let sb_col = if sb_y == 0 || sb_x == 0 {
                [84, 86, 90]
            } else if sb_y == 7 || sb_x == 1 {
                shade([154, 156, 160], n / 4)
            } else if sb_y == 1 || sb_x == 15 {
                shade([104, 106, 110], n / 4)
            } else {
                shade([128, 131, 135], n / 2)
            };
            set_px(&mut buf, Tile::StoneBrick, x, y, sb_col);

            // Oak Planks (4 horizontal boards)
            let p_row = y / 4;
            let p_y = y % 4;
            let seam_x = (hash(p_row as u32, 0, 14) % 12 + 2) as usize;
            let board_var = (hash(p_row as u32, 1, 15) % 18) as i32 - 9;
            let plank_col = if p_y == 0 || x == seam_x {
                [108, 76, 42]
            } else if p_y == 3 {
                shade([184, 140, 86], board_var)
            } else {
                shade([162, 120, 72], board_var + (hash(xu / 2, yu, 16) % 12) as i32 - 6)
            };
            set_px(&mut buf, Tile::Planks, x, y, plank_col);

            // Oak Log Side (vertical bark streaks)
            let bark = (hash(xu, yu / 2, 17) % 30) as i32 - 15;
            let bark_col = if (hash(xu, 0, 18) % 3) == 0 {
                shade([92, 66, 38], bark)
            } else {
                shade([114, 84, 50], bark)
            };
            set_px(&mut buf, Tile::LogSide, x, y, bark_col);

            // Oak Log Top (concentric rings)
            let dx = x as i32 - 7;
            let dy = y as i32 - 7;
            let cheb = dx.abs().max(dy.abs());
            let ring_col = if cheb >= 7 {
                [100, 72, 42]
            } else if cheb % 2 == 0 {
                shade([168, 130, 82], n / 3)
            } else {
                shade([140, 104, 62], n / 3)
            };
            set_px(&mut buf, Tile::LogTop, x, y, ring_col);

            // Oak Leaves (lush mottled dark/light green cluster)
            let l_hash = hash(xu, yu, 20) % 10;
            let leaf_col = if l_hash < 2 {
                [36, 78, 28]
            } else if l_hash < 5 {
                [56, 114, 38]
            } else if l_hash < 8 {
                [74, 142, 48]
            } else {
                [96, 168, 56]
            };
            set_px(&mut buf, Tile::Leaves, x, y, leaf_col);

            // Tactical Supply Crate (dark framed oak box with X brace)
            let border = x < 2 || x > 13 || y < 2 || y > 13;
            let brace = (x as i32 - y as i32).abs() <= 1 || (x as i32 + y as i32 - 15).abs() <= 1;
            let crate_col = if border {
                shade([104, 72, 38], n / 3)
            } else if x == 2 || x == 13 || y == 2 || y == 13 {
                [76, 52, 26]
            } else if brace && (x >= 3 && x <= 12 && y >= 3 && y <= 12) {
                shade([124, 88, 48], n / 3)
            } else {
                shade([174, 132, 78], board_var / 2 + n / 3)
            };
            set_px(&mut buf, Tile::Crate, x, y, crate_col);

            // Red Clay Bricks (classic Minecraft brick wall)
            let b_row = y / 4;
            let b_y = y % 4;
            let b_x = (x + if b_row % 2 == 1 { 4 } else { 0 }) % 8;
            let b_var = (hash((x + if b_row % 2 == 1 { 4 } else { 0 }) as u32 / 8, b_row as u32, 22) % 28) as i32 - 14;
            let brick_col = if b_y == 0 || b_x == 0 {
                shade([186, 178, 166], n / 4)
            } else {
                shade([156, 74, 58], b_var + n / 3)
            };
            set_px(&mut buf, Tile::Brick, x, y, brick_col);

            // Sandstone (warm desert horizontal strata)
            let s_band = match y {
                0..=3 => -8,
                4..=5 => -20,
                6..=10 => 4,
                11..=12 => -14,
                _ => 12,
            };
            set_px(&mut buf, Tile::Sandstone, x, y, shade([214, 198, 150], s_band + n / 3));
            set_px(&mut buf, Tile::SandstoneTop, x, y, shade([220, 206, 158], n / 2));

            // Wool / Terracotta Red & Blue (for symmetric team bunkers/containers)
            let weave = ((x + y) % 2) as i32 * 8 - 4;
            let rib = if x % 4 == 0 { -18 } else { 0 };
            set_px(&mut buf, Tile::WoolRed, x, y, shade([176, 54, 48], weave + rib + n / 3));
            set_px(&mut buf, Tile::WoolBlue, x, y, shade([54, 98, 172], weave + rib + n / 3));

            // Glowstone / Lantern (warm emissive amber blocks)
            let l_edge = x == 0 || x == 15 || y == 0 || y == 15;
            let lantern_col = if l_edge {
                [84, 58, 36]
            } else if cheb <= 3 {
                [255, 246, 194]
            } else if cheb <= 5 {
                shade([252, 208, 92], n / 2)
            } else {
                shade([214, 148, 42], n / 2)
            };
            set_px(&mut buf, Tile::Lantern, x, y, lantern_col);

            // Gold Block (central pedestal trim)
            let g_edge = x == 0 || x == 15 || y == 0 || y == 15;
            let g_inner = x == 1 || x == 14 || y == 1 || y == 14;
            let gold_col = if g_edge {
                [188, 140, 24]
            } else if g_inner {
                [255, 232, 92]
            } else {
                shade([242, 198, 46], n / 3)
            };
            set_px(&mut buf, Tile::GoldBlock, x, y, gold_col);

            // Iron Block (clean beveled steel)
            let ir_edge = x == 0 || x == 15 || y == 0 || y == 15;
            let iron_col = if ir_edge {
                [160, 166, 174]
            } else {
                shade([212, 218, 224], n / 4)
            };
            set_px(&mut buf, Tile::IronBlock, x, y, iron_col);

            // Granite (warm pinkish tactical concrete/stone)
            set_px(&mut buf, Tile::Granite, x, y, shade([156, 128, 118], n));

            // Gunmetal & dark receiver & gun wood
            let rivet = (x == 1 || x == 14) && (y == 1 || y == 14);
            set_px(
                &mut buf,
                Tile::GunMetal,
                x,
                y,
                if rivet { [130, 138, 148] } else { shade([82, 88, 96], n / 3) },
            );
            set_px(&mut buf, Tile::GunDark, x, y, shade([42, 46, 52], n / 4));
            set_px(&mut buf, Tile::GunWood, x, y, shade([124, 78, 42], (hash(xu / 3, yu, 25) % 16) as i32 - 8));
            set_px(&mut buf, Tile::SightGreen, x, y, [72, 255, 138]);
            set_px(&mut buf, Tile::Smoke, x, y, shade([216, 220, 224], n / 2));

            // Flowers (red poppy & yellow dandelion accent cubes)
            set_px(&mut buf, Tile::FlowerRed, x, y, shade([218, 48, 44], n / 2));
            set_px(&mut buf, Tile::FlowerYellow, x, y, shade([248, 214, 48], n / 2));
            set_px(&mut buf, Tile::Cloud, x, y, [246, 250, 255]);
            set_px(&mut buf, Tile::White, x, y, [255, 255, 255]);

            // World Border Blue Zone diagonal energy stripes
            let diag = (x + y) % 8;
            let border_col = if diag < 3 {
                [120, 226, 255]
            } else {
                [26, 122, 255]
            };
            set_px(&mut buf, Tile::BorderWall, x, y, border_col);

            // TNT / Frag Grenade voxel stripes
            let tnt_col = if y >= 5 && y <= 10 {
                if (x == 3 || x == 7 || x == 11) && y >= 6 && y <= 9 {
                    [28, 28, 28]
                } else {
                    [236, 236, 236]
                }
            } else {
                shade([196, 46, 38], n / 2)
            };
            set_px(&mut buf, Tile::TntSide, x, y, tnt_col);
            set_px(&mut buf, Tile::TntTop, x, y, shade([176, 42, 34], n / 2));

            // ---- Player Character Skin Tiles ----
            // Skin base
            let skin = shade([216, 172, 138], n / 4);
            let hair = shade([62, 42, 28], n / 4);
            let helmet = shade([68, 74, 62], n / 3);
            let band = [196, 48, 44]; // Crimson enemy headband/visor accent for sharp visibility!

            set_px(&mut buf, Tile::Skin, x, y, skin);
            set_px(&mut buf, Tile::Hair, x, y, hair);
            set_px(&mut buf, Tile::HelmetTop, x, y, if x == 0 || x == 15 || y == 0 || y == 15 { shade(helmet, -16) } else { helmet });

            // Head Front (y=15 top, y=0 bottom): helmet brow, headband, eyes, nose, mouth
            let hf = if y >= 11 {
                helmet
            } else if y == 10 {
                band
            } else if (y == 7 || y == 8) && (x >= 3 && x <= 5 || x >= 10 && x <= 12) {
                if y == 7 && (x == 4 || x == 11) { [30, 38, 48] } else { [244, 246, 250] }
            } else if y == 5 && (x == 7 || x == 8) {
                shade(skin, -24)
            } else if y == 2 && x >= 5 && x <= 10 {
                [132, 86, 66]
            } else {
                skin
            };
            set_px(&mut buf, Tile::HeadFront, x, y, hf);

            // Head Back & Side
            let hb = if y >= 9 { helmet } else if y >= 4 { hair } else { skin };
            set_px(&mut buf, Tile::HeadBack, x, y, hb);
            let hs = if y >= 10 { helmet } else if y == 9 { band } else if y >= 5 && x < 7 { hair } else { skin };
            set_px(&mut buf, Tile::HeadSide, x, y, hs);

            // Torso Front (tactical dark vest + crimson chest stripe/plate + utility belt)
            let vest = shade([58, 66, 72], n / 3);
            let shirt = shade([78, 86, 74], n / 3);
            let tf = if y <= 2 {
                // Belt
                if x >= 6 && x <= 9 { [196, 174, 72] } else { [42, 38, 34] }
            } else if y >= 12 && x >= 5 && x <= 10 {
                // Collar/neck
                skin
            } else if y >= 5 && y <= 11 && x >= 3 && x <= 12 {
                if y >= 7 && y <= 9 && x >= 5 && x <= 10 {
                    shade(band, n / 4) // High-contrast chest plate emblem
                } else {
                    vest
                }
            } else {
                shirt
            };
            set_px(&mut buf, Tile::TorsoFront, x, y, tf);

            let tb = if y <= 2 { [42, 38, 34] } else if y >= 5 && y <= 12 && x >= 3 && x <= 12 { vest } else { shirt };
            set_px(&mut buf, Tile::TorsoBack, x, y, tb);
            let ts = if y <= 2 { [42, 38, 34] } else if y >= 6 && y <= 11 { vest } else { shirt };
            set_px(&mut buf, Tile::TorsoSide, x, y, ts);

            // Sleeve (rolled tactical sleeve with hand at bottom)
            let sl = if y <= 4 { skin } else if y >= 13 { band } else { shirt };
            set_px(&mut buf, Tile::Sleeve, x, y, sl);

            // Pants & Boots
            let camo = if (hash(xu / 2, yu / 2, 31) % 3) == 0 {
                [56, 62, 68]
            } else {
                [44, 52, 62]
            };
            set_px(&mut buf, Tile::Pants, x, y, if y <= 3 { [36, 32, 28] } else { shade(camo, n / 3) });
            set_px(&mut buf, Tile::Boot, x, y, shade([36, 32, 28], n / 4));

            // ---- Urban Environment Tiles ----
            // Asphalt road
            let asp_n = (hash(xu, yu, 40) % 24) as i32 - 12;
            let asp_col = shade([58, 61, 66], asp_n / 2);
            set_px(&mut buf, Tile::Asphalt, x, y, asp_col);

            // Road dashed lane line
            let is_line = x >= 6 && x <= 9 && y >= 2 && y <= 13;
            set_px(
                &mut buf,
                Tile::RoadLine,
                x,
                y,
                if is_line { shade([224, 198, 72], asp_n / 3) } else { asp_col },
            );

            // Architectural concrete (subtle panels + form-tie dots)
            let c_edge = x == 0 || y == 0;
            let c_hi = x == 1 || y == 15;
            let c_tie = (x == 3 || x == 12) && (y == 3 || y == 12);
            let conc_col = if c_edge {
                [112, 116, 122]
            } else if c_tie {
                [102, 106, 112]
            } else if c_hi {
                shade([168, 172, 178], n / 4)
            } else {
                shade([148, 152, 158], n / 3)
            };
            set_px(&mut buf, Tile::Concrete, x, y, conc_col);

            // Interior drywall (warm cream plaster with dark wood baseboard at bottom)
            let dw_col = if y <= 1 {
                shade([92, 74, 58], n / 4)
            } else if y == 2 {
                [116, 98, 82]
            } else if y == 15 {
                [198, 194, 184]
            } else {
                shade([220, 214, 200], n / 4)
            };
            set_px(&mut buf, Tile::Drywall, x, y, dw_col);

            // Interior checkered lobby/room tile floor
            let check = ((x / 8) + (y / 8)) % 2 == 0;
            let tile_seam = x % 8 == 0 || y % 8 == 0;
            let tf_col = if tile_seam {
                [118, 122, 126]
            } else if check {
                shade([196, 198, 202], n / 4)
            } else {
                shade([162, 166, 172], n / 4)
            };
            set_px(&mut buf, Tile::TileFloor, x, y, tf_col);

            // Interior oak hardwood room floor
            let wf_row = y / 4;
            let wf_seam = y % 4 == 0 || ((x + wf_row * 5) % 12 == 0);
            let wf_var = (hash(wf_row as u32, (x / 12) as u32, 43) % 20) as i32 - 10;
            set_px(
                &mut buf,
                Tile::WoodFloor,
                x,
                y,
                if wf_seam { [96, 68, 40] } else { shade([154, 114, 70], wf_var / 2 + n / 4) },
            );

            // Acoustic office ceiling grid
            let ceil_seam = x % 8 == 0 || y % 8 == 0;
            set_px(
                &mut buf,
                Tile::Ceiling,
                x,
                y,
                if ceil_seam { [146, 150, 154] } else { shade([204, 206, 208], n / 4) },
            );

            // Office slate-blue carpet
            let carp_pat = ((x + y) % 2) as i32 * 6 - 3;
            set_px(&mut buf, Tile::CarpetOffice, x, y, shade([62, 84, 112], carp_pat + n / 3));

            // Dark iron lamp post
            set_px(&mut buf, Tile::LampPost, x, y, shade([46, 50, 56], n / 4));

            // Distant skyscraper lit window facade
            let win_cell_x = x % 4;
            let win_cell_y = y % 4;
            let win_lit = hash((x / 4) as u32, (y / 4) as u32, 47) % 5 == 0;
            let is_win = win_cell_x >= 1 && win_cell_x <= 2 && win_cell_y >= 1 && win_cell_y <= 2;
            let sky_col = if is_win {
                if win_lit { [248, 226, 150] } else { [92, 112, 134] }
            } else {
                shade([54, 60, 72], n / 4)
            };
            set_px(&mut buf, Tile::SkylineWindow, x, y, sky_col);

            // ---- Jungle Environment Tiles ----
            // Deep emerald mossy jungle floor
            let jg_h = hash(xu, yu, 50) % 10;
            let jg_base = if jg_h < 2 {
                [38, 92, 34]
            } else if jg_h < 5 {
                [52, 116, 40]
            } else if jg_h < 8 {
                [66, 136, 48]
            } else {
                [84, 152, 54]
            };
            set_px(&mut buf, Tile::JungleGrass, x, y, shade(jg_base, n / 3));

            // Damp dark jungle soil
            let jd_h = hash(xu, yu, 52) % 9;
            let jd_base = if jd_h == 0 {
                [58, 44, 28]
            } else if jd_h < 3 {
                [82, 60, 38]
            } else {
                [98, 72, 46]
            };
            set_px(&mut buf, Tile::JungleDirt, x, y, shade(jd_base, n / 3));

            // Mossy mahogany jungle log
            let jl_moss = hash(xu, yu, 53) % 7 == 0 && (y < 6 || y > 11);
            let jl_bark = (hash(xu, yu / 2, 54) % 26) as i32 - 13;
            set_px(
                &mut buf,
                Tile::JungleLog,
                x,
                y,
                if jl_moss { shade([58, 112, 42], n / 2) } else { shade([82, 56, 36], jl_bark) },
            );

            // Lush deep tropical canopy leaves
            let jc_h = hash(xu, yu, 55) % 10;
            let jc_col = if jc_h < 2 {
                [22, 60, 22]
            } else if jc_h < 5 {
                [36, 88, 30]
            } else if jc_h < 8 {
                [48, 112, 38]
            } else {
                [72, 144, 46]
            };
            set_px(&mut buf, Tile::JungleLeaves, x, y, jc_col);

            // Dense hideable jungle bush (with crisp alpha=0 outer leaf notches!)
            let corner_dist = (x as i32 - 7).abs() + (y as i32 - 7).abs();
            let edge_hole = (x == 0 || x == 15 || y == 0 || y == 15) && (hash(xu, yu, 56) % 3 != 0);
            let inner_hole = corner_dist >= 13 && (hash(xu, yu, 57) % 2 == 0);
            if edge_hole || inner_hole {
                set_pxa(&mut buf, Tile::JungleBush, x, y, [0, 0, 0, 0]);
            } else {
                let jb_h = hash(xu, yu, 58) % 10;
                let jb_col = if jb_h < 2 {
                    [20, 56, 20]
                } else if jb_h < 5 {
                    [34, 86, 28]
                } else if jb_h < 8 {
                    [50, 118, 38]
                } else {
                    [78, 152, 48]
                };
                set_px(&mut buf, Tile::JungleBush, x, y, jb_col);
            }

            // Ancient mossy jungle temple stone brick
            let ms_moss = (hash(xu, yu, 59) % 3 == 0 && (sb_y == 0 || sb_x == 0 || y < 5))
                || hash(xu, yu, 60) % 7 == 0;
            set_px(
                &mut buf,
                Tile::MossyStone,
                x,
                y,
                if ms_moss { shade([62, 108, 46], n / 2) } else { shade(sb_col, -12) },
            );
        }
    }

    buf
}
