use macroquad::audio::{load_sound_from_bytes, play_sound_once, PlaySoundParams, Sound};
use macroquad::prelude::*;
use std::f32::consts::PI;

// --- GAME CONFIG & CONSTANTS ---
const MAX_FILAMENT: f32 = 100.0;
const GRAVITY: f32 = -9.8;

struct Spool {
    pos: Vec3,
    rot: f32,
    collected: bool,
}

struct BridgeSegment {
    p1: Vec3,
    p2: Vec3,
    color: Color,
}

struct Spark {
    pos: Vec3,
    vel: Vec3,
    life: f32,
    color: Color,
}

struct Player {
    pos: Vec3,
    vel: Vec3,
    pitch: f32,
    roll: f32,
    yaw: f32,
    rotor_speed: f32,
    rotor_angle: f32,
    yo_yo_angle: f32,
    filament: f32,
    score: u32,
    spools_collected: u32,
    combo: u32,
    total_bridges_printed: f32,
    last_extrude_pos: Option<Vec3>,
}

struct AudioBank {
    bounce: Option<Sound>,
    pickup: Option<Sound>,
    extrude: Option<Sound>,
    thrust_cooldown: f32,
    extrude_cooldown: f32,
}

enum GameState {
    Menu,
    Playing,
    GameOver,
}

// --- PROCEDURAL WAV SYNTHESIS (NO EXTERNAL FILES NEEDED) ---
fn build_wav_bytes<F>(duration_sec: f32, sample_rate: u32, mut sample_fn: F) -> Vec<u8>
where
    F: FnMut(f32, f32) -> f32,
{
    let num_samples = (duration_sec * sample_rate as f32) as u32;
    let data_bytes = num_samples * 2; // 16-bit mono PCM
    let mut bytes = Vec::with_capacity((44 + data_bytes) as usize);

    // RIFF header
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    bytes.extend_from_slice(b"WAVE");

    // fmt chunk
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&1u16.to_le_bytes()); // Mono
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // Byte rate
    bytes.extend_from_slice(&2u16.to_le_bytes()); // Block align
    bytes.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample

    // data chunk
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_bytes.to_le_bytes());

    for i in 0..num_samples {
        let t = i as f32 / sample_rate as f32;
        let phase = t / duration_sec.max(0.0001);
        let s = sample_fn(t, phase).clamp(-1.0, 1.0);
        let pcm = (s * i16::MAX as f32) as i16;
        bytes.extend_from_slice(&pcm.to_le_bytes());
    }

    bytes
}

async fn load_synth_sounds() -> AudioBank {
    let bounce_wav = build_wav_bytes(0.22, 22050, |t, p| {
        let freq = 150.0 * (-4.5 * p).exp() + 35.0;
        let env = (1.0 - p).powi(2);
        (2.0 * PI * freq * t).sin() * env * 0.65
    });

    let pickup_wav = build_wav_bytes(0.26, 22050, |t, p| {
        let freq = if p < 0.45 { 523.25 } else { 1046.5 };
        let env = (1.0 - p).powf(1.5);
        (2.0 * PI * freq * t).sin() * env * 0.55
    });

    let extrude_wav = build_wav_bytes(0.08, 22050, |t, p| {
        let env = 1.0 - p;
        let sine = (2.0 * PI * 240.0 * t).sin();
        let tri = (2.0 / PI) * (2.0 * PI * 480.0 * t).sin().asin();
        (sine * 0.6 + tri * 0.4) * env * 0.35
    });

    AudioBank {
        bounce: load_sound_from_bytes(&bounce_wav).await.ok(),
        pickup: load_sound_from_bytes(&pickup_wav).await.ok(),
        extrude: load_sound_from_bytes(&extrude_wav).await.ok(),
        thrust_cooldown: 0.0,
        extrude_cooldown: 0.0,
    }
}

fn trigger_sound(sound: &Option<Sound>, volume: f32) {
    if let Some(s) = sound {
        play_sound_once(s);
        let _ = PlaySoundParams {
            looped: false,
            volume,
        };
    }
}

// Vector Sine-wave Terrain Height Function
fn get_terrain_height(x: f32, z: f32) -> f32 {
    let mut h = (x * 0.04).sin() * (z * 0.04).cos() * 8.0;
    h += (x * 0.015).sin() * 12.0;
    if x.abs() < 15.0 && z.abs() < 50.0 {
        h = h.max(-2.0);
    }
    h
}

// 3D Wireframe Circle / Torus helper
fn draw_wireframe_circle_3d(center: Vec3, radius: f32, normal: Vec3, segments: usize, color: Color) {
    let u = if normal.x.abs() > 0.9 { Vec3::Y } else { Vec3::X };
    let tangent = normal.cross(u).normalize();
    let bitangent = normal.cross(tangent).normalize();

    let mut last_p = center + tangent * radius;
    for i in 1..=segments {
        let theta = (i as f32 / segments as f32) * 2.0 * PI;
        let p = center + tangent * theta.cos() * radius + bitangent * theta.sin() * radius;
        draw_line_3d(last_p, p, color);
        last_p = p;
    }
}

#[macroquad::main("PCP-3D Strato-Hopper: Copter-Pogo 3D Printer")]
async fn main() {
    let mut state = GameState::Menu;
    let mut audio = load_synth_sounds().await;

    macroquad::rand::srand(1337);

    let mut player = Player {
        pos: vec3(0.0, 8.0, 0.0),
        vel: vec3(0.0, 0.0, 0.0),
        pitch: 0.0,
        roll: 0.0,
        yaw: 0.0,
        rotor_speed: 0.0,
        rotor_angle: 0.0,
        yo_yo_angle: 0.0,
        filament: MAX_FILAMENT,
        score: 0,
        spools_collected: 0,
        combo: 1,
        total_bridges_printed: 0.0,
        last_extrude_pos: None,
    };

    let mut spools: Vec<Spool> = Vec::new();
    let mut bridges: Vec<BridgeSegment> = Vec::new();
    let mut sparks: Vec<Spark> = Vec::new();

    let spawn_spools = |spools_list: &mut Vec<Spool>| {
        spools_list.clear();
        for _ in 0..20 {
            let x = macroquad::rand::gen_range(-100.0, 100.0);
            let z = macroquad::rand::gen_range(-140.0, 140.0);
            let gy = get_terrain_height(x, z);
            let y = gy + macroquad::rand::gen_range(3.0, 16.0);
            spools_list.push(Spool {
                pos: vec3(x, y, z),
                rot: macroquad::rand::gen_range(0.0, 2.0 * PI),
                collected: false,
            });
        }
    };

    spawn_spools(&mut spools);

    loop {
        let dt = get_frame_time().min(0.1);
        audio.thrust_cooldown = (audio.thrust_cooldown - dt).max(0.0);
        audio.extrude_cooldown = (audio.extrude_cooldown - dt).max(0.0);

        match state {
            GameState::Menu => {
                set_default_camera();
                clear_background(Color::from_rgba(5, 7, 10, 255));

                let center_x = screen_width() / 2.0;
                draw_text("PCP-3D STRATO-HOPPER", center_x - 220.0, 180.0, 40.0, Color::from_rgba(0, 255, 204, 255));
                draw_text("VECTOR SINE-WAVE COPTER-POGO 3D PRINTER", center_x - 240.0, 220.0, 18.0, Color::from_rgba(255, 170, 0, 255));

                let instructions = [
                    "• BOUNCE: Bounces naturally on contact with terrain.",
                    "• ROTOR FLY: Hold [SPACE] to engage turboshaft flight.",
                    "• TILT AXIS: [WASD] or [Arrow Keys] to pitch/roll with Yo-Yo gyros.",
                    "• 3D PRINT BRIDGES: Hold [SHIFT] to extrude glowing bridges.",
                    "• COLLECT SPOOLS: Grab glowing neon reels for filament & combo!",
                ];

                for (i, line) in instructions.iter().enumerate() {
                    draw_text(line, center_x - 260.0, 290.0 + (i as f32 * 28.0), 16.0, Color::from_rgba(136, 204, 255, 255));
                }

                draw_text("PRESS [ENTER] OR [SPACE] TO LAUNCH", center_x - 200.0, 470.0, 20.0, Color::from_rgba(0, 255, 204, 255));

                if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
                    trigger_sound(&audio.pickup, 0.7);
                    state = GameState::Playing;
                    player.pos = vec3(0.0, 8.0, 0.0);
                    player.vel = vec3(0.0, 0.0, 0.0);
                    player.filament = MAX_FILAMENT;
                    player.score = 0;
                    player.spools_collected = 0;
                    player.combo = 1;
                    player.total_bridges_printed = 0.0;
                    player.last_extrude_pos = None;
                    bridges.clear();
                    sparks.clear();
                    spawn_spools(&mut spools);
                }
            }

            GameState::Playing => {
                let thrust_input = is_key_down(KeyCode::Space);
                let extrude_input = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);

                let mut tilt_x: f32 = 0.0; // Roll
                let mut tilt_z: f32 = 0.0; // Pitch

                if is_key_down(KeyCode::W) || is_key_down(KeyCode::Up) { tilt_z = -0.45; }
                if is_key_down(KeyCode::S) || is_key_down(KeyCode::Down) { tilt_z = 0.45; }
                if is_key_down(KeyCode::A) || is_key_down(KeyCode::Left) { tilt_x = -0.45; }
                if is_key_down(KeyCode::D) || is_key_down(KeyCode::Right) { tilt_x = 0.45; }

                if thrust_input {
                    player.rotor_speed = (player.rotor_speed + dt * 4.0).min(2.0);
                    player.vel.y += player.rotor_speed * 13.5 * dt;
                    if audio.thrust_cooldown <= 0.0 {
                        trigger_sound(&audio.extrude, 0.35);
                        audio.thrust_cooldown = 0.16;
                    }
                } else {
                    player.rotor_speed = (player.rotor_speed - dt * 2.0).max(0.0);
                    player.vel.y += GRAVITY * dt;
                }

                player.rotor_angle += player.rotor_speed * 14.0 * dt;
                player.yo_yo_angle += (tilt_x.abs() + tilt_z.abs() + 0.1) * 12.0 * dt;

                player.pitch += (tilt_z - player.pitch) * 0.1;
                player.roll += (tilt_x - player.roll) * 0.1;

                if tilt_z.abs() > 0.05 { player.vel.z += tilt_z * 40.0 * dt; }
                if tilt_x.abs() > 0.05 { player.vel.x += tilt_x * 40.0 * dt; }

                player.vel.x *= 0.96;
                player.vel.z *= 0.96;
                player.pos += player.vel * dt;

                // Terrain pogo bounce interaction
                let terrain_y = get_terrain_height(player.pos.x, player.pos.z);
                let tip_offset = -2.2;
                let tip_y = player.pos.y + tip_offset;

                if tip_y <= terrain_y {
                    player.pos.y = terrain_y - tip_offset;
                    if player.vel.y < -1.2 {
                        player.vel.y = player.vel.y.abs() * 0.72 + 3.2;
                        player.score += 50 * player.combo;
                        trigger_sound(&audio.bounce, 0.85);

                        for _ in 0..12 {
                            sparks.push(Spark {
                                pos: vec3(player.pos.x, terrain_y, player.pos.z),
                                vel: vec3(
                                    macroquad::rand::gen_range(-4.0, 4.0),
                                    macroquad::rand::gen_range(3.0, 6.5),
                                    macroquad::rand::gen_range(-4.0, 4.0),
                                ),
                                life: 1.0,
                                color: if macroquad::rand::gen_range(0.0, 1.0) > 0.5 {
                                    Color::from_rgba(0, 255, 204, 255)
                                } else {
                                    Color::from_rgba(255, 170, 0, 255)
                                },
                            });
                        }
                    } else {
                        player.vel.y = 0.0;
                    }
                }

                // 3D Printing Extrusion
                if extrude_input && player.filament > 0.0 {
                    player.filament = (player.filament - dt * 16.0).max(0.0);
                    let current_tip = vec3(player.pos.x, player.pos.y - 2.1, player.pos.z);

                    if let Some(last_p) = player.last_extrude_pos {
                        let dist = last_p.distance(current_tip);
                        if dist > 0.4 {
                            bridges.push(BridgeSegment {
                                p1: last_p,
                                p2: current_tip,
                                color: Color::from_rgba(0, 255, 204, 255),
                            });
                            player.score += (dist * 12.0 * player.combo as f32) as u32;
                            player.total_bridges_printed += dist;
                            player.last_extrude_pos = Some(current_tip);

                            if audio.extrude_cooldown <= 0.0 {
                                trigger_sound(&audio.extrude, 0.5);
                                audio.extrude_cooldown = 0.09;
                            }

                            if macroquad::rand::gen_range(0.0, 1.0) > 0.6 {
                                sparks.push(Spark {
                                    pos: current_tip,
                                    vel: vec3(
                                        macroquad::rand::gen_range(-1.5, 1.5),
                                        macroquad::rand::gen_range(0.5, 2.5),
                                        macroquad::rand::gen_range(-1.5, 1.5),
                                    ),
                                    life: 0.6,
                                    color: Color::from_rgba(255, 120, 0, 255),
                                });
                            }
                        }
                    } else {
                        player.last_extrude_pos = Some(current_tip);
                    }
                } else {
                    player.last_extrude_pos = None;
                }

                // Spool Collection
                for spool in spools.iter_mut() {
                    if !spool.collected {
                        spool.rot += 2.0 * dt;
                        if player.pos.distance(spool.pos) < 2.5 {
                            spool.collected = true;
                            player.spools_collected += 1;
                            player.filament = (player.filament + 35.0).min(MAX_FILAMENT);
                            player.combo += 1;
                            player.score += 500 * player.combo;
                            trigger_sound(&audio.pickup, 0.9);

                            for _ in 0..15 {
                                sparks.push(Spark {
                                    pos: spool.pos,
                                    vel: vec3(
                                        macroquad::rand::gen_range(-3.0, 3.0),
                                        macroquad::rand::gen_range(-2.0, 5.0),
                                        macroquad::rand::gen_range(-3.0, 3.0),
                                    ),
                                    life: 0.8,
                                    color: Color::from_rgba(255, 210, 0, 255),
                                });
                            }
                        }
                    }
                }

                for spark in sparks.iter_mut() {
                    spark.pos += spark.vel * dt;
                    spark.vel.y += GRAVITY * dt;
                    spark.life -= dt * 1.5;
                }
                sparks.retain(|s| s.life > 0.0);

                if player.pos.y < -30.0
                    || (player.filament <= 0.0 && player.spools_collected < 20 && player.pos.y < terrain_y + 1.0)
                {
                    trigger_sound(&audio.bounce, 1.0);
                    state = GameState::GameOver;
                }

                // --- 3D RENDERING (FIXED FOVY RADIANS) ---
                clear_background(Color::from_rgba(4, 7, 10, 255));

                let cam_target = vec3(player.pos.x, player.pos.y + 0.5, player.pos.z);
                let cam_pos = vec3(player.pos.x, player.pos.y + 5.0, player.pos.z + 15.0);

                set_camera(&Camera3D {
                    position: cam_pos,
                    target: cam_target,
                    up: Vec3::Y,
                    fovy: 60.0_f32.to_radians(),
                    aspect: Some(screen_width() / screen_height().max(1.0)),
                    z_near: 0.1,
                    z_far: 1000.0,
                    projection: Projection::Perspective,
                    render_target: None,
                    viewport: None,
                });

                // 1. Vector Terrain
                let view_min_x = (player.pos.x - 70.0) as i32;
                let view_max_x = (player.pos.x + 70.0) as i32;
                let view_min_z = (player.pos.z - 70.0) as i32;
                let view_max_z = (player.pos.z + 70.0) as i32;
                let step = 4;

                for x_idx in (view_min_x..view_max_x).step_by(step) {
                    for z_idx in (view_min_z..view_max_z).step_by(step) {
                        let x = x_idx as f32;
                        let z = z_idx as f32;
                        let y00 = get_terrain_height(x, z);
                        let y10 = get_terrain_height(x + step as f32, z);
                        let y01 = get_terrain_height(x, z + step as f32);

                        draw_line_3d(vec3(x, y00, z), vec3(x + step as f32, y10, z), Color::from_rgba(0, 70, 60, 100));
                        draw_line_3d(vec3(x, y00, z), vec3(x, y01, z + step as f32), Color::from_rgba(0, 70, 60, 100));
                    }
                }

                // 2. Printed Bridges
                for bridge in &bridges {
                    draw_line_3d(bridge.p1, bridge.p2, bridge.color);
                    let mid = (bridge.p1 + bridge.p2) * 0.5;
                    draw_line_3d(mid, mid + vec3(0.0, -0.6, 0.0), Color::from_rgba(0, 150, 255, 180));
                }

                // 3. Collectible Spools
                for spool in &spools {
                    if !spool.collected {
                        let ring_color = Color::from_rgba(255, 170, 0, 255);
                        draw_wireframe_circle_3d(spool.pos, 0.6, vec3(0.0, 1.0, 0.0), 12, ring_color);
                        draw_wireframe_circle_3d(spool.pos, 0.3, vec3(0.0, 1.0, 0.0), 12, ring_color);
                    }
                }

                // 4. Sparks
                for spark in &sparks {
                    draw_line_3d(spark.pos, spark.pos + spark.vel * 0.04, spark.color);
                }

                // 5. Strato-Hopper Vehicle
                let transform = Mat4::from_translation(player.pos)
                    * Mat4::from_rotation_y(player.yaw)
                    * Mat4::from_rotation_x(player.pitch)
                    * Mat4::from_rotation_z(player.roll);

                let local_draw_line = |p1: Vec3, p2: Vec3, color: Color| {
                    draw_line_3d(transform.transform_point3(p1), transform.transform_point3(p2), color);
                };

                let c_cyan = Color::from_rgba(0, 255, 204, 255);
                let c_amber = Color::from_rgba(255, 150, 0, 255);
                let c_magenta = Color::from_rgba(255, 0, 255, 255);

                local_draw_line(vec3(0.0, -2.0, 0.0), vec3(0.0, 3.5, 0.0), c_cyan);

                let spring_turns = 10;
                let mut last_spring_pt = vec3(0.0, -1.8, 0.0);
                for i in 0..=40 {
                    let t = (i as f32 / 40.0) * (spring_turns as f32 * 2.0 * PI);
                    let h = -1.8 + (i as f32 / 40.0) * 2.1;
                    let pt = vec3(t.sin() * 0.35, h, t.cos() * 0.35);
                    local_draw_line(last_spring_pt, pt, c_amber);
                    last_spring_pt = pt;
                }

                local_draw_line(vec3(0.0, -2.1, 0.0), vec3(-0.15, -2.4, -0.15), c_magenta);
                local_draw_line(vec3(0.0, -2.1, 0.0), vec3(0.15, -2.4, 0.15), c_magenta);
                local_draw_line(vec3(-0.15, -2.4, -0.15), vec3(0.0, -2.6, 0.0), c_magenta);
                local_draw_line(vec3(0.15, -2.4, 0.15), vec3(0.0, -2.6, 0.0), c_magenta);

                for i in 0..6 {
                    let a0 = (i as f32 / 6.0) * 2.0 * PI;
                    let a1 = ((i + 1) as f32 / 6.0) * 2.0 * PI;
                    local_draw_line(vec3(a0.sin() * 0.6, 2.3, a0.cos() * 0.6), vec3(a1.sin() * 0.6, 2.3, a1.cos() * 0.6), c_cyan);
                    local_draw_line(vec3(a0.sin() * 0.5, 3.1, a0.cos() * 0.5), vec3(a1.sin() * 0.5, 3.1, a1.cos() * 0.5), c_cyan);
                    local_draw_line(vec3(a0.sin() * 0.6, 2.3, a0.cos() * 0.6), vec3(a0.sin() * 0.5, 3.1, a0.cos() * 0.5), c_cyan);
                }

                let r_cos = player.rotor_angle.cos() * 2.6;
                let r_sin = player.rotor_angle.sin() * 2.6;
                local_draw_line(vec3(0.0, 3.5, 0.0), vec3(r_cos, 3.5, r_sin), c_cyan);
                local_draw_line(vec3(0.0, 3.5, 0.0), vec3(-r_cos, 3.5, -r_sin), c_cyan);

                local_draw_line(vec3(-1.1, 1.8, 0.0), vec3(1.1, 1.8, 0.0), c_cyan);
                local_draw_line(vec3(-1.1, 1.8, 0.0), vec3(-1.1, 1.8, 0.2), c_cyan);
                local_draw_line(vec3(1.1, 1.8, 0.0), vec3(1.1, 1.8, 0.2), c_cyan);

                local_draw_line(vec3(-0.75, 1.3, 0.0), vec3(-0.45, 1.3, 0.0), c_amber);
                local_draw_line(vec3(0.45, 1.3, 0.0), vec3(0.75, 1.3, 0.0), c_amber);

                let y_cos = player.yo_yo_angle.cos() * 0.35;
                let y_sin = player.yo_yo_angle.sin() * 0.35;
                local_draw_line(vec3(0.0, 2.0, 0.75), vec3(y_cos, 2.0 + y_sin, 0.75), c_magenta);
                local_draw_line(vec3(0.75, 2.0, 0.0), vec3(0.75, 2.0 + y_cos, y_sin), c_magenta);
                local_draw_line(vec3(0.0, 3.2, 0.0), vec3(y_cos, 3.2, y_sin), c_magenta);

                // --- 2D HUD OVERLAY ---
                set_default_camera();

                draw_rectangle_lines(5.0, 5.0, screen_width() - 10.0, screen_height() - 10.0, 1.5, Color::from_rgba(0, 120, 100, 255));

                draw_text("SYSTEM: PCP-3D STRATO-HOPPER", 20.0, 30.0, 16.0, Color::from_rgba(0, 255, 204, 255));
                draw_text(&format!("ALTITUDE: {:.1} m", (player.pos.y - terrain_y).max(0.0)), 20.0, 50.0, 15.0, Color::from_rgba(0, 255, 204, 255));
                draw_text(&format!("ROTOR: {} RPM", (player.rotor_speed * 4400.0) as i32), 20.0, 70.0, 15.0, Color::from_rgba(0, 255, 204, 255));
                draw_text(&format!("SPEED: {} km/h", (player.vel.length() * 3.6) as i32), 20.0, 90.0, 15.0, Color::from_rgba(0, 255, 204, 255));

                draw_text(&format!("FILAMENT: {:.0}%", player.filament), 20.0, 115.0, 14.0, Color::from_rgba(255, 170, 0, 255));
                draw_rectangle_lines(20.0, 125.0, 150.0, 12.0, 1.0, Color::from_rgba(255, 170, 0, 255));
                draw_rectangle(22.0, 127.0, (player.filament / MAX_FILAMENT) * 146.0, 8.0, Color::from_rgba(255, 170, 0, 255));

                let score_str = format!("SCORE: {:06}", player.score);
                draw_text(&score_str, screen_width() - 220.0, 30.0, 18.0, Color::from_rgba(0, 255, 204, 255));
                draw_text(&format!("SPOOLS: {} / 20", player.spools_collected), screen_width() - 220.0, 55.0, 15.0, Color::from_rgba(255, 170, 0, 255));
                draw_text(&format!("MULTIPLIER: x{}", player.combo), screen_width() - 220.0, 75.0, 15.0, Color::from_rgba(0, 255, 204, 255));

                let prompt = "[SPACE] ROTOR FLY | [SHIFT] EXTRUDE 3D BRIDGE | [WASD / ARROWS] TILT AXIS";
                draw_text(prompt, screen_width() / 2.0 - 320.0, screen_height() - 25.0, 13.0, Color::from_rgba(136, 204, 255, 255));
            }

            GameState::GameOver => {
                set_default_camera();
                clear_background(Color::from_rgba(10, 2, 4, 255));

                let center_x = screen_width() / 2.0;
                draw_text("MISSION OVER: FUEL DEPLETED / CRITICAL IMPACT", center_x - 300.0, 180.0, 22.0, Color::from_rgba(255, 50, 100, 255));
                draw_text(&format!("FINAL SCORE: {}", player.score), center_x - 140.0, 240.0, 22.0, Color::from_rgba(0, 255, 204, 255));
                draw_text(&format!("SPOOLS COLLECTED: {}", player.spools_collected), center_x - 140.0, 280.0, 16.0, Color::from_rgba(255, 170, 0, 255));
                draw_text(&format!("BRIDGES PRINTED: {:.1} m", player.total_bridges_printed), center_x - 140.0, 310.0, 16.0, Color::from_rgba(0, 200, 255, 255));

                draw_text("PRESS [ENTER] OR [SPACE] TO REDEPLOY", center_x - 190.0, 420.0, 18.0, Color::from_rgba(0, 255, 204, 255));

                if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
                    trigger_sound(&audio.pickup, 0.7);
                    state = GameState::Playing;
                    player.pos = vec3(0.0, 8.0, 0.0);
                    player.vel = vec3(0.0, 0.0, 0.0);
                    player.filament = MAX_FILAMENT;
                    player.score = 0;
                    player.spools_collected = 0;
                    player.combo = 1;
                    player.total_bridges_printed = 0.0;
                    player.last_extrude_pos = None;
                    bridges.clear();
                    sparks.clear();
                    spawn_spools(&mut spools);
                }
            }
        }

        next_frame().await;
    }
}
