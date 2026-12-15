#![cfg_attr(windows, windows_subsystem = "windows")]
//! STARHIVE — a neon arcade shoot 'em up.
//!
//! The game renders at a fixed 600x800 portrait "cabinet" resolution into a
//! 2x supersampled render target, then a post shader adds bloom, a touch of
//! chromatic fringe, soft scanlines and a vignette, and letterboxes the
//! result into whatever window size you have.

mod art;
mod font;
mod fx;
mod game;
mod input;
mod path;
mod scores;
mod settings;
mod sfx;

use game::{Game, H, W};
use macroquad::prelude::*;

const SS: f32 = 2.0; // supersampling factor of the play-field render target
const STEP: f32 = 1.0 / 120.0; // fixed simulation step

fn conf() -> Conf {
    Conf {
        window_title: "STARHIVE".to_owned(),
        window_width: 720,
        window_height: 960,
        high_dpi: true,
        window_resizable: true,
        sample_count: 4,
        ..Default::default()
    }
}

const POST_FS: &str = r#"#version 100
precision mediump float;
varying lowp vec2 uv;
uniform sampler2D Texture;
uniform vec2 texel;
uniform float lines;
uniform float crt;
void main() {
    vec2 c = uv - 0.5;
    float d = dot(c, c);
    vec2 q = 0.5 + c * (1.0 + 0.035 * d * crt);
    if (q.x < 0.0 || q.x > 1.0 || q.y < 0.0 || q.y > 1.0) {
        gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0);
        return;
    }
    vec2 ca = c * 0.0018 * crt;
    vec3 col;
    col.r = texture2D(Texture, q + ca).r;
    col.g = texture2D(Texture, q).g;
    col.b = texture2D(Texture, q - ca).b;

    // two-ring bloom with soft threshold
    vec3 b = vec3(0.0);
    for (int i = 0; i < 12; i++) {
        float a = float(i) * 0.5236;
        vec2 o = vec2(cos(a), sin(a));
        vec3 s1 = texture2D(Texture, q + o * texel * 5.0).rgb;
        vec3 s2 = texture2D(Texture, q + o * texel * 13.0 + o.yx * texel * 3.0).rgb;
        vec3 s3 = texture2D(Texture, q + o * texel * 26.0).rgb;
        b += max(s1 - 0.35, 0.0) * 1.0 + max(s2 - 0.35, 0.0) * 0.7 + max(s3 - 0.45, 0.0) * 0.45;
    }
    col += b / 12.0 * 0.85;

    // gentle filmic curve
    col = col / (1.0 + col * 0.12) * 1.08;

    // soft scanlines + vignette
    float s = sin(q.y * lines * 3.14159);
    col *= 1.0 - crt * 0.13 * (1.0 - s * s);
    col *= 1.0 - d * 0.75;
    gl_FragColor = vec4(col, 1.0);
}
"#;

#[macroquad::main(conf)]
async fn main() {
    // splash while assets bake
    clear_background(BLACK);
    font::center("FORGING SPRITES...", screen_width() / 2.0, screen_height() / 2.0, 3.0, Color::new(0.3, 0.9, 1.0, 1.0));
    next_frame().await;

    let audio = sfx::render_all(); // synthesises on worker threads while sprites bake
    let art = art::build();
    clear_background(BLACK);
    font::center("TUNING SYNTHESIZERS...", screen_width() / 2.0, screen_height() / 2.0, 3.0, Color::new(1.0, 0.3, 0.75, 1.0));
    next_frame().await;
    if let Ok(path) = std::env::var("STARHIVE_ICON") {
        // packaging aid: export the player ship sprite as the app icon
        art::icon_ship().get_texture_data().export_png(&path);
        return;
    }
    let rendered = audio.join().expect("audio render");
    if let Ok(dir) = std::env::var("STARHIVE_DUMP_AUDIO") {
        rendered.dump(&dir);
        return;
    }
    let sfx = sfx::Sfx::new(rendered).await;
    let mut game = Game::new(art, sfx);
    let mut input = input::Input::new();

    let env = |k: &str| std::env::var(k).ok();
    if let Some(s) = env("STARHIVE_STAGE").and_then(|s| s.parse().ok()) {
        game.start_game(s);
    }
    game.god = env("STARHIVE_GOD").is_some();
    game.debug_log = env("STARHIVE_LOG").is_some();
    if env("STARHIVE_OPERATOR").is_some() {
        game.debug_operator();
    }
    if env("STARHIVE_SHIELD").is_some() {
        game.debug_shield();
    }
    // STARHIVE_GIVE=tractor|freeze,frame : hand the player a power-up (testing)
    let give: Option<(String, u32)> = env("STARHIVE_GIVE").and_then(|s| {
        let (w, f) = s.split_once(',')?;
        Some((w.to_string(), f.parse().ok()?))
    });
    let shot: Option<(String, u32)> = env("STARHIVE_SHOT").and_then(|s| {
        let (p, f) = s.split_once(',')?;
        Some((p.to_string(), f.parse().ok()?))
    });
    let autofire = env("STARHIVE_AUTOFIRE").is_some();

    let rt = render_target((W * SS) as u32, (H * SS) as u32);
    rt.texture.set_filter(FilterMode::Linear);
    let post = load_material(
        ShaderSource::Glsl { vertex: art::SPRITE_VS, fragment: POST_FS },
        MaterialParams {
            uniforms: vec![
                UniformDesc::new("texel", UniformType::Float2),
                UniformDesc::new("lines", UniformType::Float1),
                UniformDesc::new("crt", UniformType::Float1),
            ],
            ..Default::default()
        },
    )
    .expect("post shader");

    let mut acc = 0.0f32;
    let mut frames = 0u32;
    let mut fullscreen = false;
    loop {
        if is_key_pressed(KeyCode::F11) {
            game.settings.fullscreen = !game.settings.fullscreen;
            game.settings.save();
        }
        if game.settings.fullscreen != fullscreen {
            fullscreen = game.settings.fullscreen;
            set_fullscreen(fullscreen);
        }
        if is_key_pressed(KeyCode::Escape) && game.escape() {
            game.settings.save();
            break;
        }

        input.poll();
        if autofire {
            input.fire = true;
            input.axis_x = (get_time() as f32 * 0.9).sin();
            if let Some(dx) = game.debug_boss_dx() {
                input.axis_x = (dx / 30.0).clamp(-1.0, 1.0);
            }
        }
        if frames % 120 == 0 && game.debug_log {
            if let (Some((hp, max)), true) = (game.debug_boss_hp(), autofire) {
                println!("boss hp {hp}/{max}");
            }
        }
        game.pad_name = input.pad_name.clone();
        acc += get_frame_time().min(0.1);
        while acc >= STEP {
            game.update(STEP, &input);
            input.clear_pressed();
            acc -= STEP;
        }
        for (strong, weak, ms) in game.rumble.drain(..) {
            input.rumble(strong, weak, ms);
        }

        // ── play-field into the render target ──
        let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, W, H));
        cam.zoom.y = -cam.zoom.y; // render targets are y-flipped relative to the screen
        cam.target += game.shake();
        cam.render_target = Some(rt.clone());
        set_camera(&cam);
        game.draw();

        // ── composite to the window ──
        set_default_camera();
        let (sw, sh) = (screen_width(), screen_height());
        clear_background(Color::new(0.02, 0.01, 0.04, 1.0));
        let scale = (sw / W).min(sh / H);
        let (dw, dh) = (W * scale, H * scale);
        let (dx, dy) = ((sw - dw) / 2.0, (sh - dh) / 2.0);
        draw_side_panels(dx, sh, game.art.glow.clone());

        gl_use_material(&post);
        post.set_uniform("texel", vec2(1.0 / (W * SS), 1.0 / (H * SS)));
        post.set_uniform("lines", dh / 3.0);
        post.set_uniform("crt", if game.crt() { 1.0f32 } else { 0.0f32 });
        draw_texture_ex(&rt.texture, dx, dy, WHITE, DrawTextureParams { dest_size: Some(vec2(dw, dh)), ..Default::default() });
        gl_use_default_material();
        // cabinet bezel line
        draw_rectangle_lines(dx - 2.0, dy - 2.0, dw + 4.0, dh + 4.0, 2.0, Color::new(0.35, 0.2, 0.5, 0.8));

        frames += 1;
        if let Some((what, at)) = &give {
            if frames == *at {
                game.debug_give(what);
            }
        }
        if let Some((path, at)) = &shot {
            if frames == *at {
                get_screen_data().export_png(path);
                break;
            }
        }
        next_frame().await;
    }
}

/// Wide windows get a dark cabinet surround with a soft glow, instead of flat bars.
fn draw_side_panels(dx: f32, sh: f32, glow: Texture2D) {
    if dx < 8.0 {
        return;
    }
    let sw = screen_width();
    for (x, w) in [(0.0, dx), (sw - dx, dx)] {
        let steps = 24;
        for i in 0..steps {
            let f = i as f32 / steps as f32;
            let c = Color::new(0.03 + 0.05 * f * f, 0.01 + 0.01 * f, 0.06 + 0.07 * f * f, 1.0);
            let band = w / steps as f32;
            let bx = if x == 0.0 { x + f * w } else { x + w - (f + 1.0 / steps as f32) * w };
            draw_rectangle(bx, 0.0, band + 1.0, sh, c);
        }
    }
    draw_texture_ex(
        &glow,
        dx - 120.0,
        sh * 0.1,
        Color::new(0.6, 0.2, 0.9, 0.12),
        DrawTextureParams { dest_size: Some(vec2(240.0, sh * 0.8)), ..Default::default() },
    );
    draw_texture_ex(
        &glow,
        sw - dx - 120.0,
        sh * 0.1,
        Color::new(0.2, 0.6, 1.0, 0.12),
        DrawTextureParams { dest_size: Some(vec2(240.0, sh * 0.8)), ..Default::default() },
    );
}
