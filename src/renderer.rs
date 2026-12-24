use web_sys::{
    WebGl2RenderingContext as GL, WebGlBuffer, WebGlProgram, WebGlShader, WebGlTexture,
    WebGlUniformLocation, WebGlVertexArrayObject,
};

use crate::map::{ArenaMap, MapId};
use crate::math::{dir_from_yaw_pitch, Mat4, Vec3};
use crate::sim::{PlayerState, SimState};
use crate::textures::{build_atlas_rgba, tile_uv_rect, Tile, ATLAS_SIZE};
use crate::utility::UtilityKind;
use crate::weapons::WeaponId;

const VERT_SRC: &str = r#"#version 300 es
precision highp float;

layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_norm;
layout(location = 2) in vec2 a_uv;
layout(location = 3) in vec4 a_tile;
layout(location = 4) in float a_unlit;

uniform mat4 u_mvp;
uniform mat4 u_model;

out vec3 v_world_pos;
out vec3 v_norm;
out vec2 v_uv;
out vec4 v_tile;
out float v_unlit;

void main() {
    vec4 world = u_model * vec4(a_pos, 1.0);
    v_world_pos = world.xyz;
    v_norm = normalize(mat3(u_model) * a_norm);
    v_uv = a_uv;
    v_tile = a_tile;
    v_unlit = a_unlit;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"#;

const FRAG_SRC: &str = r#"#version 300 es
precision highp float;

in vec3 v_world_pos;
in vec3 v_norm;
in vec2 v_uv;
in vec4 v_tile;
in float v_unlit;

uniform sampler2D u_atlas;
uniform vec3 u_cam_pos;
uniform vec3 u_tint;
uniform vec4 u_tile_override; // w < 0.0 => use v_tile; else use override
uniform float u_repeat;       // 1.0 => tile via fract(), 0.0 => clamp 0..1
uniform float u_fog_enabled;  // 1.0 => world fog, 0.0 => none (viewmodel/sun)
uniform float u_force_unlit;  // 1.0 => ignore lighting
uniform float u_hurt_flash;   // > 0.0 => Minecraft red hit tint
uniform float u_alpha;
uniform vec3 u_fog_color;

out vec4 out_color;

void main() {
    vec4 rect = u_tile_override.w >= 0.0 ? u_tile_override : v_tile;
    vec2 local = u_repeat > 0.5 ? fract(v_uv) : clamp(v_uv, 0.0, 1.0);

    // Half-texel inset avoids any atlas neighbor bleeding
    float pad = 0.5 / 256.0;
    vec2 atlas_uv = vec2(
        mix(rect.x + pad, rect.z - pad, local.x),
        mix(rect.y + pad, rect.w - pad, local.y)
    );

    vec4 texel = texture(u_atlas, atlas_uv);
    if (texel.a < 0.5) {
        discard;
    }
    vec3 tex = texel.rgb;
    vec3 base = tex * u_tint;

    float unlit = max(v_unlit, u_force_unlit);
    vec3 col;
    if (unlit > 0.5) {
        col = base * 1.06;
    } else {
        vec3 n = normalize(v_norm);
        // Classic Minecraft directional face shading
        float face_shade = 0.80;
        if (n.y > 0.5) {
            face_shade = 1.00;
        } else if (n.y < -0.5) {
            face_shade = 0.52;
        } else if (abs(n.x) > 0.5) {
            face_shade = 0.86;
        } else {
            face_shade = 0.76;
        }

        vec3 sun_dir = normalize(vec3(0.55, 0.72, -0.35));
        float ndotl = max(dot(n, sun_dir), 0.0);
        float light = face_shade * 0.78 + ndotl * 0.30;

        // Subtle crisp Minecraft block-edge AO when tiled
        if (u_repeat > 0.5) {
            vec2 edge = min(local, 1.0 - local);
            float e = min(edge.x, edge.y);
            float ao = 0.91 + 0.09 * smoothstep(0.0, 0.11, e);
            light *= ao;
        }

        // Gentle warm sunlight tint on lit faces
        vec3 tint_light = mix(vec3(0.88, 0.93, 1.0), vec3(1.04, 1.00, 0.92), ndotl);
        col = base * light * tint_light;
    }

    // Minecraft red hurt flash
    if (u_hurt_flash > 0.001) {
        col = mix(col, vec3(1.0, 0.18, 0.16), clamp(u_hurt_flash * 4.5, 0.0, 0.65));
    }

    // Sky-matching horizon fog
    if (u_fog_enabled > 0.5) {
        float dist = length(v_world_pos - u_cam_pos);
        float fog = clamp((dist - 34.0) / 84.0, 0.0, 0.74);
        col = mix(col, u_fog_color, fog);
    }

    out_color = vec4(col, u_alpha);
}
"#;

const SKY_VERT_SRC: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec2 a_pos;
out vec2 v_ndc;
void main() {
    v_ndc = a_pos;
    gl_Position = vec4(a_pos, 0.9999, 1.0);
}
"#;

const SKY_FRAG_SRC: &str = r#"#version 300 es
precision highp float;
in vec2 v_ndc;
uniform mat4 u_inv_vp;
uniform vec3 u_cam_pos;
uniform vec3 u_sky_horizon;
uniform vec3 u_sky_zenith;
out vec4 out_color;

void main() {
    vec4 far_pt = u_inv_vp * vec4(v_ndc, 1.0, 1.0);
    vec3 dir = normalize(far_pt.xyz / far_pt.w - u_cam_pos);

    float h = clamp(dir.y, -0.2, 1.0);
    vec3 horizon = u_sky_horizon;
    vec3 zenith = u_sky_zenith;
    vec3 lower = horizon * 0.82;

    vec3 sky = dir.y >= 0.0
        ? mix(horizon, zenith, pow(clamp(h, 0.0, 1.0), 0.55))
        : mix(horizon, lower, clamp(-h * 4.0, 0.0, 1.0));

    // Crisp square Minecraft Sun in the upper sky!
    vec3 sun_dir = normalize(vec3(0.55, 0.72, -0.35));
    vec3 sun_right = normalize(cross(vec3(0.0, 1.0, 0.0), sun_dir));
    vec3 sun_up = cross(sun_dir, sun_right);
    float forward = dot(dir, sun_dir);
    if (forward > 0.7) {
        float sx = abs(dot(dir, sun_right));
        float sy = abs(dot(dir, sun_up));
        float m = max(sx, sy);
        if (m < 0.075) {
            sky = vec3(1.0, 0.98, 0.82);
        } else if (m < 0.115) {
            sky = mix(vec3(1.0, 0.94, 0.66), sky, (m - 0.075) / 0.04);
        }
    }

    out_color = vec4(sky, 1.0);
}
"#;

const ZONE_VERT_SRC: &str = r#"#version 300 es
precision highp float;

layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec2 a_uv;

uniform mat4 u_mvp;
uniform mat4 u_model;

out vec3 v_world_pos;
out vec2 v_uv;

void main() {
    vec4 w = u_model * vec4(a_pos, 1.0);
    v_world_pos = w.xyz;
    v_uv = a_uv;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"#;

const ZONE_FRAG_SRC: &str = r#"#version 300 es
precision highp float;

in vec3 v_world_pos;
in vec2 v_uv;
uniform float u_time;
out vec4 out_color;

void main() {
    // Classic Minecraft animated diagonal world-border stripes (subtle so sky stays crisp!)
    float px = floor(v_uv.x * 10.0);
    float py = floor(v_world_pos.y * 1.4 + u_time * 3.0);
    float diag = mod(px + py, 8.0);
    float stripe = diag < 2.0 ? 1.0 : 0.0;
    float height_fade = clamp(1.0 - (v_world_pos.y - 3.0) / 14.0, 0.08, 1.0);
    float pulse = (0.12 + 0.16 * stripe) * height_fade;
    vec3 col = mix(vec3(0.08, 0.56, 1.0), vec3(0.55, 0.94, 1.0), stripe);
    // Brighter anchor glow near ground level
    float base_glow = clamp(1.0 - v_world_pos.y / 3.0, 0.0, 1.0) * 0.24;
    out_color = vec4(col, min(0.55, pulse + base_glow));
}
"#;

pub struct Renderer {
    gl: GL,
    _atlas_tex: WebGlTexture,

    prog: WebGlProgram,
    u_mvp: WebGlUniformLocation,
    u_model: WebGlUniformLocation,
    u_cam_pos: WebGlUniformLocation,
    u_tint: WebGlUniformLocation,
    u_tile_override: WebGlUniformLocation,
    u_repeat: WebGlUniformLocation,
    u_fog_enabled: WebGlUniformLocation,
    u_force_unlit: WebGlUniformLocation,
    u_hurt_flash: WebGlUniformLocation,
    u_alpha: WebGlUniformLocation,
    u_fog_color: WebGlUniformLocation,

    sky_prog: WebGlProgram,
    su_inv_vp: WebGlUniformLocation,
    su_cam_pos: WebGlUniformLocation,
    su_sky_horizon: WebGlUniformLocation,
    su_sky_zenith: WebGlUniformLocation,
    sky_vao: WebGlVertexArrayObject,
    _sky_vbo: WebGlBuffer,

    zone_prog: WebGlProgram,
    zu_mvp: WebGlUniformLocation,
    zu_model: WebGlUniformLocation,
    zu_time: WebGlUniformLocation,

    arena_vao: WebGlVertexArrayObject,
    arena_vert_count: i32,
    _arena_vbo: WebGlBuffer,

    cube_vao: WebGlVertexArrayObject,
    _cube_vbo: WebGlBuffer,

    zone_vao: WebGlVertexArrayObject,
    zone_vert_count: i32,
    _zone_vbo: WebGlBuffer,
}

impl Renderer {
    pub fn new(gl: GL, map: &ArenaMap) -> Result<Self, String> {
        // Upload crisp NEAREST-filtered procedural 16x16 Minecraft texture atlas
        let atlas_data = build_atlas_rgba();
        let atlas_tex = gl.create_texture().ok_or("create_texture")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&atlas_tex));
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::NEAREST as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::NEAREST as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE as i32);
        gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            GL::TEXTURE_2D,
            0,
            GL::RGBA as i32,
            ATLAS_SIZE as i32,
            ATLAS_SIZE as i32,
            0,
            GL::RGBA,
            GL::UNSIGNED_BYTE,
            Some(&atlas_data),
        )
        .map_err(|_| "tex_image_2d failed")?;

        let prog = link_program(&gl, VERT_SRC, FRAG_SRC)?;
        let u_atlas = gl.get_uniform_location(&prog, "u_atlas").ok_or("u_atlas")?;
        gl.use_program(Some(&prog));
        gl.uniform1i(Some(&u_atlas), 0);

        let u_mvp = gl.get_uniform_location(&prog, "u_mvp").ok_or("u_mvp")?;
        let u_model = gl.get_uniform_location(&prog, "u_model").ok_or("u_model")?;
        let u_cam_pos = gl.get_uniform_location(&prog, "u_cam_pos").ok_or("u_cam_pos")?;
        let u_tint = gl.get_uniform_location(&prog, "u_tint").ok_or("u_tint")?;
        let u_tile_override = gl.get_uniform_location(&prog, "u_tile_override").ok_or("u_tile_override")?;
        let u_repeat = gl.get_uniform_location(&prog, "u_repeat").ok_or("u_repeat")?;
        let u_fog_enabled = gl.get_uniform_location(&prog, "u_fog_enabled").ok_or("u_fog_enabled")?;
        let u_force_unlit = gl.get_uniform_location(&prog, "u_force_unlit").ok_or("u_force_unlit")?;
        let u_hurt_flash = gl.get_uniform_location(&prog, "u_hurt_flash").ok_or("u_hurt_flash")?;
        let u_alpha = gl.get_uniform_location(&prog, "u_alpha").ok_or("u_alpha")?;
        let u_fog_color = gl.get_uniform_location(&prog, "u_fog_color").ok_or("u_fog_color")?;

        let sky_prog = link_program(&gl, SKY_VERT_SRC, SKY_FRAG_SRC)?;
        let su_inv_vp = gl.get_uniform_location(&sky_prog, "u_inv_vp").ok_or("su_inv_vp")?;
        let su_cam_pos = gl.get_uniform_location(&sky_prog, "u_cam_pos").ok_or("su_cam_pos")?;
        let su_sky_horizon = gl.get_uniform_location(&sky_prog, "u_sky_horizon").ok_or("su_sky_horizon")?;
        let su_sky_zenith = gl.get_uniform_location(&sky_prog, "u_sky_zenith").ok_or("su_sky_zenith")?;

        let sky_verts: [f32; 12] = [
            -1.0, -1.0, 1.0, -1.0, 1.0, 1.0,
            -1.0, -1.0, 1.0, 1.0, -1.0, 1.0,
        ];
        let sky_vao = gl.create_vertex_array().ok_or("sky_vao")?;
        let sky_vbo = gl.create_buffer().ok_or("sky_vbo")?;
        gl.bind_vertex_array(Some(&sky_vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&sky_vbo));
        unsafe {
            let view = js_sys::Float32Array::view(&sky_verts);
            gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &view, GL::STATIC_DRAW);
        }
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 2, GL::FLOAT, false, 8, 0);

        let zone_prog = link_program(&gl, ZONE_VERT_SRC, ZONE_FRAG_SRC)?;
        let zu_mvp = gl.get_uniform_location(&zone_prog, "u_mvp").ok_or("zu_mvp")?;
        let zu_model = gl.get_uniform_location(&zone_prog, "u_model").ok_or("zu_model")?;
        let zu_time = gl.get_uniform_location(&zone_prog, "u_time").ok_or("zu_time")?;

        // Build static arena VBO (all colliding + scenic Minecraft blocks in 1 batched draw call!)
        let mut arena_verts: Vec<f32> = Vec::with_capacity(map.boxes.len() * 36 * 13);
        for b in &map.boxes {
            push_box_verts(
                &mut arena_verts,
                b.aabb.min,
                b.aabb.max,
                b.tile_top,
                b.tile_side,
                b.tile_bottom,
                if b.unlit { 1.0 } else { 0.0 },
                b.tile_scale,
                true,
            );
        }
        let arena_vert_count = (arena_verts.len() / 13) as i32;
        let (arena_vao, arena_vbo) = create_voxel_vao(&gl, &arena_verts)?;

        // Build unit cube [-0.5, 0.5]^3 (single 0..1 UVs per face for characters/guns/FX/clouds)
        let mut cube_verts: Vec<f32> = Vec::with_capacity(36 * 13);
        push_box_verts(
            &mut cube_verts,
            Vec3::new(-0.5, -0.5, -0.5),
            Vec3::new(0.5, 0.5, 0.5),
            Tile::White,
            Tile::White,
            Tile::White,
            0.0,
            1.0,
            false,
        );
        let (cube_vao, cube_vbo) = create_voxel_vao(&gl, &cube_verts)?;

        // Build zone cylinder (radius 1, height 22, with perimeter UVs)
        let segs = 64;
        let mut zone_verts: Vec<f32> = Vec::with_capacity(segs * 6 * 5);
        for i in 0..segs {
            let u0 = i as f32;
            let u1 = (i + 1) as f32;
            let a0 = (i as f32 / segs as f32) * core::f32::consts::TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * core::f32::consts::TAU;
            let x0 = a0.cos();
            let z0 = a0.sin();
            let x1 = a1.cos();
            let z1 = a1.sin();
            let h = 24.0;
            zone_verts.extend_from_slice(&[
                x0, 0.0, z0, u0, 0.0,
                x1, 0.0, z1, u1, 0.0,
                x1, h, z1, u1, 1.0,
                x0, 0.0, z0, u0, 0.0,
                x1, h, z1, u1, 1.0,
                x0, h, z0, u0, 1.0,
            ]);
        }
        let zone_vert_count = (zone_verts.len() / 5) as i32;
        let zone_vao = gl.create_vertex_array().ok_or("zone_vao")?;
        let zone_vbo = gl.create_buffer().ok_or("zone_vbo")?;
        gl.bind_vertex_array(Some(&zone_vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&zone_vbo));
        unsafe {
            let view = js_sys::Float32Array::view(&zone_verts);
            gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &view, GL::STATIC_DRAW);
        }
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 3, GL::FLOAT, false, 20, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_with_i32(1, 2, GL::FLOAT, false, 20, 12);
        gl.bind_vertex_array(None);

        gl.enable(GL::DEPTH_TEST);
        gl.enable(GL::CULL_FACE);

        Ok(Self {
            gl,
            _atlas_tex: atlas_tex,
            prog,
            u_mvp,
            u_model,
            u_cam_pos,
            u_tint,
            u_tile_override,
            u_repeat,
            u_fog_enabled,
            u_force_unlit,
            u_hurt_flash,
            u_alpha,
            u_fog_color,
            sky_prog,
            su_inv_vp,
            su_cam_pos,
            su_sky_horizon,
            su_sky_zenith,
            sky_vao,
            _sky_vbo: sky_vbo,
            zone_prog,
            zu_mvp,
            zu_model,
            zu_time,
            arena_vao,
            arena_vert_count,
            _arena_vbo: arena_vbo,
            cube_vao,
            _cube_vbo: cube_vbo,
            zone_vao,
            zone_vert_count,
            _zone_vbo: zone_vbo,
        })
    }

    pub fn render(&self, sim: &SimState, local_idx: usize, width: i32, height: i32) {
        let gl = &self.gl;
        let (sky_horizon, sky_zenith) = match sim.map.id {
            MapId::Courtyard => ([0.68, 0.84, 0.99], [0.32, 0.58, 0.95]),
            MapId::Urban => ([0.74, 0.78, 0.84], [0.38, 0.48, 0.64]),
            MapId::Jungle => ([0.66, 0.83, 0.74], [0.24, 0.54, 0.66]),
        };
        gl.viewport(0, 0, width, height);
        gl.clear_color(sky_horizon[0], sky_horizon[1], sky_horizon[2], 1.0);
        gl.clear(GL::COLOR_BUFFER_BIT | GL::DEPTH_BUFFER_BIT);

        let local = &sim.players[local_idx];
        let remote = &sim.players[1 - local_idx];

        let aspect = (width.max(1) as f32) / (height.max(1) as f32);
        let base_fov = 74.0_f32.to_radians();
        let fov = if local.ads {
            local.active_weapon_spec().ads_fov_deg.to_radians()
        } else {
            base_fov
        };
        let proj = Mat4::perspective(fov, aspect, 0.08, 220.0);

        let eye = local.eye_pos();
        let look_dir = dir_from_yaw_pitch(
            local.yaw,
            (local.pitch + local.recoil_pitch).clamp(-1.52, 1.52),
        );
        let view = Mat4::look_at(eye, eye.add(look_dir), Vec3::new(0.0, 1.0, 0.0));
        let vp = proj.mul(&view);

        // 0. Minecraft Daylight Sky Gradient + Square Sun
        if let Some(inv_vp) = invert_mat4(&vp) {
            gl.depth_mask(false);
            gl.disable(GL::DEPTH_TEST);
            gl.use_program(Some(&self.sky_prog));
            gl.uniform_matrix4fv_with_f32_array(Some(&self.su_inv_vp), false, &inv_vp.0);
            gl.uniform3f(Some(&self.su_cam_pos), eye.x, eye.y, eye.z);
            gl.uniform3f(Some(&self.su_sky_horizon), sky_horizon[0], sky_horizon[1], sky_horizon[2]);
            gl.uniform3f(Some(&self.su_sky_zenith), sky_zenith[0], sky_zenith[1], sky_zenith[2]);
            gl.bind_vertex_array(Some(&self.sky_vao));
            gl.draw_arrays(GL::TRIANGLES, 0, 6);
            gl.enable(GL::DEPTH_TEST);
            gl.depth_mask(true);
        }

        // Bind voxel texture program
        gl.use_program(Some(&self.prog));
        gl.active_texture(GL::TEXTURE0);
        gl.uniform3f(Some(&self.u_cam_pos), eye.x, eye.y, eye.z);
        gl.uniform3f(Some(&self.u_fog_color), sky_horizon[0], sky_horizon[1], sky_horizon[2]);
        gl.uniform1f(Some(&self.u_alpha), 1.0);
        gl.uniform1f(Some(&self.u_hurt_flash), 0.0);
        gl.uniform1f(Some(&self.u_force_unlit), 0.0);
        gl.uniform1f(Some(&self.u_fog_enabled), 1.0);
        gl.uniform4f(Some(&self.u_tile_override), 0.0, 0.0, 0.0, -1.0);

        // 1. Static Minecraft Arena (1 single batched draw call!)
        let id = Mat4::identity();
        gl.uniform_matrix4fv_with_f32_array(Some(&self.u_model), false, &id.0);
        gl.uniform_matrix4fv_with_f32_array(Some(&self.u_mvp), false, &vp.0);
        gl.uniform3f(Some(&self.u_tint), 1.0, 1.0, 1.0);
        gl.uniform1f(Some(&self.u_repeat), 1.0);
        gl.bind_vertex_array(Some(&self.arena_vao));
        gl.draw_arrays(GL::TRIANGLES, 0, self.arena_vert_count);

        // Switch to unit cube for dynamic entities
        gl.bind_vertex_array(Some(&self.cube_vao));
        gl.uniform1f(Some(&self.u_repeat), 0.0);

        // 2. Drifting Blocky Minecraft Clouds
        gl.uniform1f(Some(&self.u_force_unlit), 1.0);
        for (cpos, csize) in &sim.map.clouds {
            let drift_x = ((cpos.x + sim.world_time * 0.85 + 75.0) % 150.0) - 75.0;
            self.draw_cube_tile(
                &vp,
                Vec3::new(drift_x, cpos.y, cpos.z),
                *csize,
                0.0,
                Tile::Cloud,
                [1.0, 1.0, 1.0],
            );
        }
        gl.uniform1f(Some(&self.u_force_unlit), 0.0);

        // 3. Remote Opponent (articulated Minecraft tactical soldier + hurt flash!)
        if remote.alive {
            self.draw_player_mesh(&vp, remote);
        }

        // 4. Bullet Tracers (bright golden pixel beams)
        gl.uniform1f(Some(&self.u_force_unlit), 1.0);
        for tr in &sim.tracers {
            let delta = tr.end.sub(tr.start);
            let len = delta.len();
            if len < 0.05 {
                continue;
            }
            let mid = tr.start.lerp(tr.end, 0.5);
            let dir = delta.scale(1.0 / len);
            let yaw = dir.x.atan2(-dir.z);
            let pitch = dir.y.clamp(-1.0, 1.0).asin();
            let model = Mat4::translation(mid)
                .mul(&Mat4::rotation_y(-yaw))
                .mul(&Mat4::rotation_x(pitch))
                .mul(&Mat4::scale(Vec3::new(0.032, 0.032, len)));
            self.draw_model_tile(&vp, &model, Tile::White, [1.0, 0.90, 0.36]);
        }

        // 5. Voxel Particles (impact chips, blood sparks, TNT bursts, flash sparks!)
        for pt in &sim.particles {
            let shrink = (pt.ttl / 0.25).min(1.0);
            let s = pt.size * shrink;
            self.draw_cube_tile(&vp, pt.pos, Vec3::new(s, s, s), pt.ttl * 6.0, Tile::White, pt.color);
        }
        gl.uniform1f(Some(&self.u_force_unlit), 0.0);

        // 6. Utility Grenades (TNT-style Frag, steel Smoke/Flash with blinking fuse!)
        for g in &sim.grenades {
            let tumble = sim.world_time * 9.0;
            let blink = g.kind == UtilityKind::Frag && ((sim.world_time * 12.0).sin() > 0.2);
            let (tile, tint) = match g.kind {
                UtilityKind::Frag => (Tile::TntSide, if blink { [1.5, 1.1, 1.0] } else { [1.0, 1.0, 1.0] }),
                UtilityKind::Smoke => (Tile::IronBlock, [0.76, 0.80, 0.84]),
                UtilityKind::Flash => (Tile::IronBlock, [1.0, 1.0, 0.96]),
            };
            let model = Mat4::translation(g.pos)
                .mul(&Mat4::rotation_y(tumble))
                .mul(&Mat4::rotation_x(tumble * 0.7))
                .mul(&Mat4::scale(Vec3::new(0.24, 0.24, 0.24)));
            if blink {
                gl.uniform1f(Some(&self.u_force_unlit), 1.0);
            }
            self.draw_model_tile(&vp, &model, tile, tint);
            if blink {
                gl.uniform1f(Some(&self.u_force_unlit), 0.0);
            }
        }

        // 7. Billowing Voxel Smoke Clouds
        for s in &sim.smokes {
            let r = s.current_radius();
            if r < 0.05 {
                continue;
            }
            let offsets = [
                (Vec3::new(0.0, r * 0.42, 0.0), 1.25, 0.12, [0.96, 0.97, 0.99]),
                (Vec3::new(r * 0.42, r * 0.56, -r * 0.22), 0.85, -0.18, [0.88, 0.90, 0.93]),
                (Vec3::new(-r * 0.36, r * 0.46, r * 0.28), 0.90, 0.22, [0.84, 0.86, 0.90]),
                (Vec3::new(0.08, r * 0.82, 0.10), 0.68, 0.10, [0.93, 0.95, 0.97]),
            ];
            for (off, sc, spin, tint) in offsets {
                self.draw_cube_tile(
                    &vp,
                    s.pos.add(off),
                    Vec3::new(r * sc, r * sc * 0.85, r * sc),
                    s.time * spin,
                    Tile::Smoke,
                    tint,
                );
            }
        }

        // 8. Soft translucent ground drop shadow beneath opponent
        if remote.alive {
            gl.enable(GL::BLEND);
            gl.blend_func(GL::SRC_ALPHA, GL::ONE_MINUS_SRC_ALPHA);
            gl.depth_mask(false);
            gl.uniform1f(Some(&self.u_alpha), 0.36);
            gl.uniform1f(Some(&self.u_force_unlit), 1.0);
            self.draw_cube_tile(
                &vp,
                Vec3::new(remote.pos.x, remote.pos.y + 0.04, remote.pos.z),
                Vec3::new(0.72, 0.02, 0.72),
                -remote.yaw,
                Tile::White,
                [0.05, 0.07, 0.06],
            );
            gl.uniform1f(Some(&self.u_force_unlit), 0.0);
            gl.uniform1f(Some(&self.u_alpha), 1.0);
            gl.depth_mask(true);
            gl.disable(GL::BLEND);
        }

        // 9. Animated Minecraft World-Border Blue Zone Cylinder (BEFORE viewmodel depth clear!)
        gl.enable(GL::BLEND);
        gl.blend_func(GL::SRC_ALPHA, GL::ONE_MINUS_SRC_ALPHA);
        gl.disable(GL::CULL_FACE);
        gl.depth_mask(false);

        gl.use_program(Some(&self.zone_prog));
        let z_model = Mat4::translation(Vec3::new(sim.zone.center_x, -0.5, sim.zone.center_z))
            .mul(&Mat4::scale(Vec3::new(sim.zone.radius.max(0.2), 1.0, sim.zone.radius.max(0.2))));
        let z_mvp = vp.mul(&z_model);
        gl.uniform_matrix4fv_with_f32_array(Some(&self.zu_model), false, &z_model.0);
        gl.uniform_matrix4fv_with_f32_array(Some(&self.zu_mvp), false, &z_mvp.0);
        gl.uniform1f(Some(&self.zu_time), sim.world_time);
        gl.bind_vertex_array(Some(&self.zone_vao));
        gl.draw_arrays(GL::TRIANGLES, 0, self.zone_vert_count);

        gl.depth_mask(true);
        gl.enable(GL::CULL_FACE);
        gl.disable(GL::BLEND);

        // 10. First-Person Multi-Part Voxel Weapon Viewmodel (NO world fog, drawn last!)
        if local.alive {
            gl.use_program(Some(&self.prog));
            gl.bind_vertex_array(Some(&self.cube_vao));
            gl.uniform1f(Some(&self.u_repeat), 0.0);
            gl.uniform1f(Some(&self.u_alpha), 1.0);
            gl.uniform1f(Some(&self.u_force_unlit), 0.0);
            self.draw_viewmodel(&proj, local);
        }

        gl.bind_vertex_array(None);
    }

    fn draw_model_tile(&self, vp: &Mat4, model: &Mat4, tile: Tile, tint: [f32; 3]) {
        let mvp = vp.mul(model);
        let (u0, v0, u1, v1) = tile_uv_rect(tile);
        self.gl.uniform_matrix4fv_with_f32_array(Some(&self.u_model), false, &model.0);
        self.gl.uniform_matrix4fv_with_f32_array(Some(&self.u_mvp), false, &mvp.0);
        self.gl.uniform3f(Some(&self.u_tint), tint[0], tint[1], tint[2]);
        self.gl.uniform4f(Some(&self.u_tile_override), u0, v0, u1, v1);
        self.gl.draw_arrays(GL::TRIANGLES, 0, 36);
    }

    fn draw_cube_tile(&self, vp: &Mat4, pos: Vec3, scale: Vec3, yaw_ccw: f32, tile: Tile, tint: [f32; 3]) {
        let model = Mat4::translation(pos)
            .mul(&Mat4::rotation_y(yaw_ccw))
            .mul(&Mat4::scale(scale));
        self.draw_model_tile(vp, &model, tile, tint);
    }

    fn draw_player_mesh(&self, vp: &Mat4, p: &PlayerState) {
        let gl = &self.gl;
        gl.uniform1f(Some(&self.u_hurt_flash), p.hurt_flash);

        let crouch_scale = if p.crouched { 0.72 } else { 1.0 };
        let stride = p.walk_phase.sin() * 0.28 * p.move_speed_ratio();
        let yaw_mat = Mat4::rotation_y(-p.yaw); // Fixed sign so enemy faces exact aim yaw!
        let forward = Vec3::new(p.yaw.sin(), 0.0, -p.yaw.cos());
        let right = Vec3::new(p.yaw.cos(), 0.0, p.yaw.sin());

        // Legs (textured pants + boots)
        let leg_h = 0.78 * crouch_scale;
        let leg_y = leg_h * 0.5;
        let l_leg = p.pos.add(right.scale(-0.13)).add(forward.scale(stride)).add(Vec3::new(0.0, leg_y, 0.0));
        let r_leg = p.pos.add(right.scale(0.13)).add(forward.scale(-stride)).add(Vec3::new(0.0, leg_y, 0.0));
        let swing_l = p.walk_phase.sin() * 0.45 * p.move_speed_ratio();
        let ml = Mat4::translation(l_leg).mul(&yaw_mat).mul(&Mat4::rotation_x(swing_l)).mul(&Mat4::scale(Vec3::new(0.22, leg_h, 0.22)));
        let mr = Mat4::translation(r_leg).mul(&yaw_mat).mul(&Mat4::rotation_x(-swing_l)).mul(&Mat4::scale(Vec3::new(0.22, leg_h, 0.22)));
        self.draw_model_tile(vp, &ml, Tile::Pants, [1.0, 1.0, 1.0]);
        self.draw_model_tile(vp, &mr, Tile::Pants, [1.0, 1.0, 1.0]);

        // Torso (tactical vest + front emblem facing -Z toward look dir!)
        let torso_h = 0.66 * crouch_scale;
        let torso_y = leg_h + torso_h * 0.5;
        let torso_m = Mat4::translation(p.pos.add(Vec3::new(0.0, torso_y, 0.0)))
            .mul(&yaw_mat)
            .mul(&Mat4::scale(Vec3::new(0.50, torso_h, 0.26)));
        self.draw_model_tile(vp, &torso_m, Tile::TorsoFront, [1.0, 1.0, 1.0]);

        // Head (Steve-proportion cube + pixel-art face on front -Z face + slightly larger helmet layer!)
        let head_y = leg_h + torso_h + 0.17;
        let head_base = Mat4::translation(p.pos.add(Vec3::new(0.0, head_y, 0.0)))
            .mul(&yaw_mat)
            .mul(&Mat4::rotation_x(p.pitch * 0.45));
        self.draw_model_tile(vp, &head_base.mul(&Mat4::scale(Vec3::new(0.32, 0.32, 0.32))), Tile::Skin, [1.0, 1.0, 1.0]);
        // Pixel face decal plate slightly forward on -Z face
        let face_m = head_base
            .mul(&Mat4::translation(Vec3::new(0.0, 0.0, -0.163)))
            .mul(&Mat4::scale(Vec3::new(0.31, 0.31, 0.015)));
        self.draw_model_tile(vp, &face_m, Tile::HeadFront, [1.0, 1.0, 1.0]);
        // Overhanging tactical Minecraft helmet crown
        let helm_m = head_base
            .mul(&Mat4::translation(Vec3::new(0.0, 0.10, 0.0)))
            .mul(&Mat4::scale(Vec3::new(0.36, 0.16, 0.36)));
        self.draw_model_tile(vp, &helm_m, Tile::HelmetTop, [1.0, 1.0, 1.0]);

        // Arms & Equipped Weapon pitched along actual aim!
        let shoulder_y = leg_h + torso_h * 0.80;
        let arm_pivot = Mat4::translation(p.pos.add(Vec3::new(0.0, shoulder_y, 0.0)))
            .mul(&yaw_mat)
            .mul(&Mat4::rotation_x(p.pitch * 0.7));

        // Left & right sleeves reaching forward holding weapon
        let l_arm = arm_pivot
            .mul(&Mat4::translation(Vec3::new(-0.26, -0.05, -0.22)))
            .mul(&Mat4::rotation_x(1.35))
            .mul(&Mat4::scale(Vec3::new(0.16, 0.44, 0.16)));
        let r_arm = arm_pivot
            .mul(&Mat4::translation(Vec3::new(0.28, -0.06, -0.20)))
            .mul(&Mat4::rotation_x(1.42))
            .mul(&Mat4::scale(Vec3::new(0.16, 0.44, 0.16)));
        self.draw_model_tile(vp, &l_arm, Tile::Sleeve, [1.0, 1.0, 1.0]);
        self.draw_model_tile(vp, &r_arm, Tile::Sleeve, [1.0, 1.0, 1.0]);

        // Multi-part gun held in right hand
        let gun_root = arm_pivot.mul(&Mat4::translation(Vec3::new(0.20, -0.04, -0.44)));
        self.draw_weapon_parts(vp, &gun_root, p.active_weapon_id(), p.muzzle_flash > 0.0);

        gl.uniform1f(Some(&self.u_hurt_flash), 0.0);
    }

    fn draw_viewmodel(&self, proj: &Mat4, p: &PlayerState) {
        let gl = &self.gl;
        gl.clear(GL::DEPTH_BUFFER_BIT);
        gl.uniform1f(Some(&self.u_fog_enabled), 0.0);
        gl.uniform1f(Some(&self.u_hurt_flash), 0.0);
        gl.uniform3f(Some(&self.u_cam_pos), 0.0, 0.0, 0.0);

        let ads_t = if p.ads { 1.0 } else { 0.0 };
        let bob_x = p.walk_phase.cos() * 0.014 * p.move_speed_ratio() * (1.0 - ads_t * 0.75);
        let bob_y = (p.walk_phase * 2.0).sin().abs() * 0.014 * p.move_speed_ratio() * (1.0 - ads_t * 0.75);
        let kick_z = p.recoil_pitch.abs() * 0.24;
        let reload_t = if p.reload_timer > 0.0 { 1.0 } else { 0.0 };
        let reload_drop = -0.18 * reload_t;
        let reload_tilt = 0.42 * reload_t;

        let x = 0.24 * (1.0 - ads_t) + bob_x;
        let y = -0.22 + 0.075 * ads_t - bob_y + reload_drop;
        let z = -0.46 + kick_z;

        let root = Mat4::translation(Vec3::new(x, y, z))
            .mul(&Mat4::rotation_x(p.recoil_pitch * 0.75 - reload_tilt));

        // Blocky Minecraft right arm/hand reaching up from lower-right to grip stock
        let r_hand = root
            .mul(&Mat4::translation(Vec3::new(0.055, -0.105, 0.24)))
            .mul(&Mat4::rotation_x(1.72))
            .mul(&Mat4::scale(Vec3::new(0.095, 0.30, 0.095)));
        self.draw_model_tile(proj, &r_hand, Tile::Sleeve, [1.0, 1.0, 1.0]);

        // Left support hand (shifted forward for rifles/SMGs/shotguns)
        let is_pistol = matches!(
            p.active_weapon_id(),
            WeaponId::Pistol | WeaponId::Revolver | WeaponId::MachinePistol | WeaponId::HeavyPistol
        );
        if !is_pistol {
            let l_hand = root
                .mul(&Mat4::translation(Vec3::new(-0.085, -0.095, -0.01)))
                .mul(&Mat4::rotation_x(1.80))
                .mul(&Mat4::scale(Vec3::new(0.088, 0.28, 0.088)));
            self.draw_model_tile(proj, &l_hand, Tile::Sleeve, [1.0, 1.0, 1.0]);
        }

        self.draw_weapon_parts(proj, &root, p.active_weapon_id(), p.muzzle_flash > 0.0);

        gl.uniform1f(Some(&self.u_fog_enabled), 1.0);
    }

    fn draw_weapon_parts(&self, vp: &Mat4, root: &Mat4, id: WeaponId, flash: bool) {
        let part = |ox: f32, oy: f32, oz: f32, sx: f32, sy: f32, sz: f32, tile: Tile, tint: [f32; 3]| {
            let m = root
                .mul(&Mat4::translation(Vec3::new(ox, oy, oz)))
                .mul(&Mat4::scale(Vec3::new(sx, sy, sz)));
            self.draw_model_tile(vp, &m, tile, tint);
        };

        let muzzle_z = match id {
            WeaponId::AssaultRifle => {
                // AK-47 Tactical: metal receiver, wood stock & handguard, curved mag, barrel, sight
                part(0.0, 0.0, 0.02, 0.068, 0.086, 0.30, Tile::GunMetal, [1.0, 1.0, 1.0]);
                part(0.0, -0.008, 0.26, 0.058, 0.072, 0.22, Tile::GunWood, [1.0, 1.0, 1.0]); // stock
                part(0.0, -0.004, -0.18, 0.064, 0.072, 0.16, Tile::GunWood, [1.0, 1.0, 1.0]); // handguard
                part(0.0, 0.012, -0.34, 0.032, 0.032, 0.20, Tile::GunDark, [1.0, 1.0, 1.0]); // barrel
                part(0.0, -0.095, -0.05, 0.044, 0.13, 0.075, Tile::GunDark, [1.0, 1.0, 1.0]); // mag
                part(0.0, 0.056, -0.02, 0.024, 0.026, 0.06, Tile::GunDark, [1.0, 1.0, 1.0]); // rear sight
                part(0.0, 0.044, -0.39, 0.014, 0.022, 0.016, Tile::SightGreen, [1.0, 1.0, 1.0]);
                -0.46
            }
            WeaponId::Smg => {
                // MP5-K compact tactical SMG
                part(0.0, 0.0, 0.0, 0.066, 0.09, 0.28, Tile::GunDark, [1.0, 1.0, 1.0]);
                part(0.0, 0.012, -0.20, 0.036, 0.036, 0.14, Tile::GunMetal, [1.0, 1.0, 1.0]);
                part(0.0, -0.095, -0.06, 0.04, 0.13, 0.05, Tile::GunMetal, [1.0, 1.0, 1.0]);
                part(0.0, -0.075, -0.15, 0.038, 0.08, 0.042, Tile::GunDark, [1.0, 1.0, 1.0]); // foregrip
                part(0.0, 0.062, -0.04, 0.022, 0.03, 0.05, Tile::SightGreen, [1.0, 1.0, 1.0]);
                -0.30
            }
            WeaponId::Dmr => {
                // MK14 EBR marksman rifle with scope!
                part(0.0, 0.0, 0.02, 0.064, 0.082, 0.42, Tile::Sandstone, [0.72, 0.74, 0.62]);
                part(0.0, 0.012, -0.34, 0.030, 0.030, 0.36, Tile::GunDark, [1.0, 1.0, 1.0]);
                part(0.0, 0.082, -0.02, 0.052, 0.052, 0.22, Tile::GunMetal, [1.0, 1.0, 1.0]); // scope
                part(0.0, 0.082, -0.135, 0.042, 0.042, 0.016, Tile::SightGreen, [1.0, 1.0, 1.0]);
                part(0.0, -0.078, -0.04, 0.042, 0.10, 0.068, Tile::GunDark, [1.0, 1.0, 1.0]);
                -0.55
            }
            WeaponId::Shotgun => {
                // M870 Pump Breacher
                part(0.0, 0.01, 0.02, 0.072, 0.084, 0.30, Tile::GunMetal, [1.0, 1.0, 1.0]);
                part(0.0, -0.012, 0.26, 0.064, 0.082, 0.22, Tile::GunWood, [1.0, 1.0, 1.0]);
                part(0.0, 0.026, -0.26, 0.036, 0.036, 0.34, Tile::GunDark, [1.0, 1.0, 1.0]); // top barrel
                part(0.0, -0.012, -0.24, 0.034, 0.034, 0.28, Tile::GunDark, [1.0, 1.0, 1.0]); // tube mag
                part(0.0, -0.024, -0.19, 0.072, 0.056, 0.16, Tile::GunWood, [1.0, 1.0, 1.0]); // pump!
                part(0.0, 0.055, -0.40, 0.018, 0.024, 0.022, Tile::SightGreen, [1.0, 1.0, 1.0]);
                -0.46
            }
            WeaponId::Revolver | WeaponId::HeavyPistol => {
                part(0.0, 0.02, -0.06, 0.056, 0.064, 0.28, Tile::IronBlock, [0.92, 0.94, 0.96]);
                part(0.0, -0.055, 0.06, 0.048, 0.11, 0.075, Tile::GunWood, [1.0, 1.0, 1.0]);
                part(0.0, 0.062, -0.18, 0.016, 0.024, 0.02, Tile::SightGreen, [1.0, 1.0, 1.0]);
                -0.23
            }
            WeaponId::Pistol | WeaponId::MachinePistol => {
                part(0.0, 0.02, -0.04, 0.052, 0.058, 0.24, Tile::GunMetal, [1.0, 1.0, 1.0]);
                part(0.0, -0.055, 0.05, 0.044, 0.105, 0.065, Tile::GunDark, [1.0, 1.0, 1.0]);
                part(0.0, 0.058, -0.14, 0.016, 0.024, 0.02, Tile::SightGreen, [1.0, 1.0, 1.0]);
                -0.19
            }
        };

        // Crisp glowing voxel muzzle flash burst!
        if flash {
            self.gl.uniform1f(Some(&self.u_force_unlit), 1.0);
            part(0.0, 0.02, muzzle_z, 0.12, 0.12, 0.08, Tile::White, [1.0, 0.92, 0.42]);
            part(0.0, 0.02, muzzle_z - 0.04, 0.22, 0.04, 0.04, Tile::White, [1.0, 0.65, 0.18]);
            part(0.0, 0.02, muzzle_z - 0.04, 0.04, 0.22, 0.04, Tile::White, [1.0, 0.65, 0.18]);
            self.gl.uniform1f(Some(&self.u_force_unlit), 0.0);
        }
    }
}

fn create_voxel_vao(
    gl: &GL,
    data: &[f32],
) -> Result<(WebGlVertexArrayObject, WebGlBuffer), String> {
    let vao = gl.create_vertex_array().ok_or("create_vertex_array")?;
    let vbo = gl.create_buffer().ok_or("create_buffer")?;
    gl.bind_vertex_array(Some(&vao));
    gl.bind_buffer(GL::ARRAY_BUFFER, Some(&vbo));
    unsafe {
        let view = js_sys::Float32Array::view(data);
        gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &view, GL::STATIC_DRAW);
    }
    let stride = 13 * 4;
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_with_i32(0, 3, GL::FLOAT, false, stride, 0);
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_with_i32(1, 3, GL::FLOAT, false, stride, 3 * 4);
    gl.enable_vertex_attrib_array(2);
    gl.vertex_attrib_pointer_with_i32(2, 2, GL::FLOAT, false, stride, 6 * 4);
    gl.enable_vertex_attrib_array(3);
    gl.vertex_attrib_pointer_with_i32(3, 4, GL::FLOAT, false, stride, 8 * 4);
    gl.enable_vertex_attrib_array(4);
    gl.vertex_attrib_pointer_with_i32(4, 1, GL::FLOAT, false, stride, 12 * 4);
    gl.bind_vertex_array(None);
    Ok((vao, vbo))
}

#[allow(clippy::too_many_arguments)]
fn push_box_verts(
    out: &mut Vec<f32>,
    min: Vec3,
    max: Vec3,
    tile_top: Tile,
    tile_side: Tile,
    tile_bottom: Tile,
    unlit: f32,
    tile_scale: f32,
    world_tile_uv: bool,
) {
    let (x0, y0, z0) = (min.x, min.y, min.z);
    let (x1, y1, z1) = (max.x, max.y, max.z);
    let dx = ((x1 - x0) / tile_scale).max(0.1);
    let dy = ((y1 - y0) / tile_scale).max(0.1);
    let dz = ((z1 - z0) / tile_scale).max(0.1);

    let (ux, vy, uz) = if world_tile_uv {
        (dx, dy, dz)
    } else {
        (1.0, 1.0, 1.0)
    };

    let side_r = tile_uv_rect(tile_side);
    let top_r = tile_uv_rect(tile_top);
    let bot_r = tile_uv_rect(tile_bottom);

    let faces: [([f32; 3], [[f32; 3]; 4], [[f32; 2]; 4], (f32, f32, f32, f32)); 6] = [
        // +Z front (bottom v=0, top v=vy)
        ([0.0, 0.0, 1.0], [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], [[0.0, 0.0], [ux, 0.0], [ux, vy], [0.0, vy]], side_r),
        // -Z back
        ([0.0, 0.0, -1.0], [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]], [[0.0, 0.0], [ux, 0.0], [ux, vy], [0.0, vy]], side_r),
        // +X right
        ([1.0, 0.0, 0.0], [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]], [[0.0, 0.0], [uz, 0.0], [uz, vy], [0.0, vy]], side_r),
        // -X left
        ([-1.0, 0.0, 0.0], [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], [[0.0, 0.0], [uz, 0.0], [uz, vy], [0.0, vy]], side_r),
        // +Y top
        ([0.0, 1.0, 0.0], [[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]], [[0.0, 0.0], [ux, 0.0], [ux, uz], [0.0, uz]], top_r),
        // -Y bottom
        ([0.0, -1.0, 0.0], [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [[0.0, 0.0], [ux, 0.0], [ux, uz], [0.0, uz]], bot_r),
    ];

    for (n, v, uv, r) in faces {
        let idx = [0, 1, 2, 0, 2, 3];
        for i in idx {
            out.extend_from_slice(&[
                v[i][0], v[i][1], v[i][2],
                n[0], n[1], n[2],
                uv[i][0], uv[i][1],
                r.0, r.1, r.2, r.3,
                unlit,
            ]);
        }
    }
}

fn invert_mat4(mat: &Mat4) -> Option<Mat4> {
    let m = &mat.0;
    let mut inv = [0.0_f32; 16];

    inv[0] = m[5]*m[10]*m[15] - m[5]*m[11]*m[14] - m[9]*m[6]*m[15] + m[9]*m[7]*m[14] + m[13]*m[6]*m[11] - m[13]*m[7]*m[10];
    inv[4] = -m[4]*m[10]*m[15] + m[4]*m[11]*m[14] + m[8]*m[6]*m[15] - m[8]*m[7]*m[14] - m[12]*m[6]*m[11] + m[12]*m[7]*m[10];
    inv[8] = m[4]*m[9]*m[15] - m[4]*m[11]*m[13] - m[8]*m[5]*m[15] + m[8]*m[7]*m[13] + m[12]*m[5]*m[11] - m[12]*m[7]*m[9];
    inv[12] = -m[4]*m[9]*m[14] + m[4]*m[10]*m[13] + m[8]*m[5]*m[14] - m[8]*m[6]*m[13] - m[12]*m[5]*m[10] + m[12]*m[6]*m[9];

    inv[1] = -m[1]*m[10]*m[15] + m[1]*m[11]*m[14] + m[9]*m[2]*m[15] - m[9]*m[3]*m[14] - m[13]*m[2]*m[11] + m[13]*m[3]*m[10];
    inv[5] = m[0]*m[10]*m[15] - m[0]*m[11]*m[14] - m[8]*m[2]*m[15] + m[8]*m[3]*m[14] + m[12]*m[2]*m[11] - m[12]*m[3]*m[10];
    inv[9] = -m[0]*m[9]*m[15] + m[0]*m[11]*m[13] + m[8]*m[1]*m[15] - m[8]*m[3]*m[13] - m[12]*m[1]*m[11] + m[12]*m[3]*m[9];
    inv[13] = m[0]*m[9]*m[14] - m[0]*m[10]*m[13] - m[8]*m[1]*m[14] + m[8]*m[2]*m[13] + m[12]*m[1]*m[10] - m[12]*m[2]*m[9];

    inv[2] = m[1]*m[6]*m[15] - m[1]*m[7]*m[14] - m[5]*m[2]*m[15] + m[5]*m[3]*m[14] + m[13]*m[2]*m[7] - m[13]*m[3]*m[6];
    inv[6] = -m[0]*m[6]*m[15] + m[0]*m[7]*m[14] + m[4]*m[2]*m[15] - m[4]*m[3]*m[14] - m[12]*m[2]*m[7] + m[12]*m[3]*m[6];
    inv[10] = m[0]*m[5]*m[15] - m[0]*m[7]*m[13] - m[4]*m[1]*m[15] + m[4]*m[3]*m[13] + m[12]*m[1]*m[7] - m[12]*m[3]*m[5];
    inv[14] = -m[0]*m[5]*m[14] + m[0]*m[6]*m[13] + m[4]*m[1]*m[14] - m[4]*m[2]*m[13] - m[12]*m[1]*m[6] + m[12]*m[2]*m[5];

    inv[3] = -m[1]*m[6]*m[11] + m[1]*m[7]*m[10] + m[5]*m[2]*m[11] - m[5]*m[3]*m[10] - m[9]*m[2]*m[7] + m[9]*m[3]*m[6];
    inv[7] = m[0]*m[6]*m[11] - m[0]*m[7]*m[10] - m[4]*m[2]*m[11] + m[4]*m[3]*m[10] + m[8]*m[2]*m[7] - m[8]*m[3]*m[6];
    inv[11] = -m[0]*m[5]*m[11] + m[0]*m[7]*m[9] + m[4]*m[1]*m[11] - m[4]*m[3]*m[9] - m[8]*m[1]*m[7] + m[8]*m[3]*m[5];
    inv[15] = m[0]*m[5]*m[10] - m[0]*m[6]*m[9] - m[4]*m[1]*m[10] + m[4]*m[2]*m[9] + m[8]*m[1]*m[6] - m[8]*m[2]*m[5];

    let det = m[0]*inv[0] + m[1]*inv[4] + m[2]*inv[8] + m[3]*inv[12];
    if det.abs() < 1e-8 {
        return None;
    }
    let inv_det = 1.0 / det;
    for v in &mut inv {
        *v *= inv_det;
    }
    Some(Mat4(inv))
}

fn compile_shader(gl: &GL, kind: u32, src: &str) -> Result<WebGlShader, String> {
    let sh = gl.create_shader(kind).ok_or("create_shader")?;
    gl.shader_source(&sh, src);
    gl.compile_shader(&sh);
    if gl.get_shader_parameter(&sh, GL::COMPILE_STATUS).as_bool().unwrap_or(false) {
        Ok(sh)
    } else {
        Err(gl.get_shader_info_log(&sh).unwrap_or_else(|| "shader error".into()))
    }
}

fn link_program(gl: &GL, vsrc: &str, fsrc: &str) -> Result<WebGlProgram, String> {
    let vs = compile_shader(gl, GL::VERTEX_SHADER, vsrc)?;
    let fs = compile_shader(gl, GL::FRAGMENT_SHADER, fsrc)?;
    let p = gl.create_program().ok_or("create_program")?;
    gl.attach_shader(&p, &vs);
    gl.attach_shader(&p, &fs);
    gl.link_program(&p);
    if gl.get_program_parameter(&p, GL::LINK_STATUS).as_bool().unwrap_or(false) {
        Ok(p)
    } else {
        Err(gl.get_program_info_log(&p).unwrap_or_else(|| "link error".into()))
    }
}
