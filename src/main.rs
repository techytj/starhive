#![cfg_attr(windows, windows_subsystem = "windows")]
//! STARHIVE — a neon arcade shoot 'em up.
//!
//! The rules run on a fixed 600x800 play-field. Each frame renders that field
//! plus whatever else the window has room for into a supersampled target with
//! depth, then a finishing pass adds bloom, grading and a vignette.

#[cfg(target_os = "android")]
mod android;
mod art;
mod font;
mod fx;
mod game;
mod grid;
mod hero;
mod input;
mod path;
mod perf;
mod r3d;
mod scores;
mod settings;
mod sfx;
mod update;

use game::{Game, H, W};
use macroquad::prelude::*;

const STEP: f32 = 1.0 / 120.0; // fixed simulation step

fn conf() -> Conf {
    // test aid: STARHIVE_WINDOW=WxH opens at a given shape
    let size = std::env::var("STARHIVE_WINDOW").ok().and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    });
    let (window_width, window_height) = size.unwrap_or((1280, 800));
    Conf {
        window_title: "STARHIVE".to_owned(),
        window_width,
        window_height,
        high_dpi: true,
        window_resizable: true,
        fullscreen: cfg!(target_os = "android"),
        // (everything is drawn into the play-field target, so the window needs no MSAA)
        sample_count: 1,
        // --bench: no vsync, so frame times show the real headroom
        platform: miniquad::conf::Platform { swap_interval: perf::bench_secs().map(|_| 0), ..Default::default() },
        ..Default::default()
    }
}

/// The glow around bright things: the two-ring bloom with a soft threshold, worked
/// out once per pixel of a quarter-size copy instead of once per screen pixel (the
/// post pass then reads it back with one smooth lookup).
const BLOOM_FS: &str = r#"#version 100
precision mediump float;
varying lowp vec2 uv;
uniform sampler2D Texture;
uniform vec2 texel;
void main() {
    vec2 q = uv;
    vec3 b = vec3(0.0);
    for (int i = 0; i < 12; i++) {
        float a = float(i) * 0.5236;
        vec2 o = vec2(cos(a), sin(a));
        vec3 s1 = texture2D(Texture, q + o * texel * 5.0).rgb;
        vec3 s2 = texture2D(Texture, q + o * texel * 13.0 + o.yx * texel * 3.0).rgb;
        vec3 s3 = texture2D(Texture, q + o * texel * 26.0).rgb;
        b += max(s1 - 0.35, 0.0) * 1.0 + max(s2 - 0.35, 0.0) * 0.7 + max(s3 - 0.45, 0.0) * 0.45;
    }
    gl_FragColor = vec4(b / 12.0 * 0.85, 1.0);
}
"#;

const POST_FS: &str = r#"#version 100
precision highp float;
varying lowp vec2 uv;
uniform sampler2D Texture;
uniform sampler2D Bloom;
uniform float lines;
uniform float crt;
uniform float time;
void main() {
    vec2 c = uv - 0.5;
    float d = dot(c, c);
    vec2 q = 0.5 + c * (1.0 + 0.030 * d * crt);
    // a trace of lens fringe toward the corners
    vec2 ca = c * d * 0.0045;
    vec3 col = vec3(texture2D(Texture, q + ca).r, texture2D(Texture, q).g, texture2D(Texture, q - ca).b);
    col += texture2D(Bloom, q).rgb;
    // grade: soft shoulder, slightly cool shadows, a little extra colour
    col = col / (1.0 + col * 0.16) * 1.13;
    float l = dot(col, vec3(0.299, 0.587, 0.114));
    col = mix(vec3(l), col, 1.10);
    col += vec3(-0.002, 0.000, 0.006) * (1.0 - l);
    float s = sin(q.y * lines * 3.14159);
    col *= 1.0 - crt * 0.13 * (1.0 - s * s);
    col *= 1.0 - d * 0.55;
    // fine grain keeps the dark gradients from banding
    float g = fract(sin(dot(uv + fract(time), vec2(12.9898, 78.233))) * 43758.5453);
    col += (g - 0.5) / 170.0;
    gl_FragColor = vec4(col, 1.0);
}
"#;

/// Loading: a hive of cells that lights up as the assets are really finished.
const LOAD_FS: &str = r#"#version 100
precision highp float;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
uniform vec4 par; // aspect, progress, time, fade
float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
vec4 hex(vec2 p) {
    vec2 r = vec2(1.0, 1.7320508);
    vec2 h = r * 0.5;
    vec2 a = mod(p, r) - h;
    vec2 b = mod(p - h, r) - h;
    vec2 g = dot(a, a) < dot(b, b) ? a : b;
    vec2 q = abs(g);
    return vec4(0.5 - max(dot(q, normalize(r)), q.x), floor((p - g) * vec2(2.0, 1.1547) + 0.5), 0.0);
}
void main() {
    vec2 p = (uv - 0.5) * vec2(par.x, 1.0);
    float far = length(p);
    vec4 h = hex(p * 13.0 + vec2(0.0, 0.5));
    vec2 id = h.yz;
    float n = hash(id);
    float reach = length(id * vec2(0.5, 0.866) / 13.0) / (length(vec2(par.x, 1.0)) * 0.5);
    float lit = smoothstep(0.0, 0.10, par.y * 1.12 - reach * 0.8 - n * 0.2);
    float edge = smoothstep(0.075, 0.03, h.x);
    float inner = smoothstep(0.05, 0.5, h.x);
    float pulse = 0.65 + 0.35 * sin(par.z * 1.8 + n * 6.28 - far * 5.0);
    float front = lit * (1.0 - lit) * 4.0;
    vec3 cool = mix(vec3(0.10, 0.45, 0.95), vec3(0.80, 0.22, 0.85), clamp(uv.y + n * 0.3 - 0.15, 0.0, 1.0));
    vec3 c = vec3(0.010, 0.012, 0.030);
    c += vec3(0.05, 0.06, 0.12) * edge * 0.7;
    c += cool * lit * (edge * 0.75 * pulse + inner * 0.10 * pulse + 0.015);
    c += vec3(0.7, 0.95, 1.0) * front * (edge + 0.25);
    c *= 1.0 - 0.75 * smoothstep(0.30, 0.02, abs(p.y)) * smoothstep(0.62, 0.30, abs(p.x));
    c *= 1.0 - far * far * 0.55;
    gl_FragColor = vec4(c * par.w, 1.0);
}
"#;

/// Android: miniquad's activity calls this when the app starts.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn quad_main() {
    main();
}

fn main() {
    // --update [check|install]: the updater without a window (testing)
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--update") {
        let install = args.get(i + 1).is_some_and(|a| a == "install");
        std::process::exit(update::headless(install));
    }
    macroquad::Window::from_config(conf(), run());
}

async fn run() {
    font::init();
    // everything is made at start-up; the loading screen follows the real progress
    #[cfg(target_os = "android")]
    android::test_switches();
    let audio = sfx::render_all();
    let mut forge = art::Forge::start();
    let load_mat = load_material(
        ShaderSource::Glsl { vertex: art::SPRITE_VS, fragment: LOAD_FS },
        MaterialParams { uniforms: vec![UniformDesc::new("par", UniformType::Float4)], ..Default::default() },
    )
    .expect("loading shader");
    let white = Texture2D::from_rgba8(1, 1, &[255; 4]);
    let (mut shown, mut out) = (0.0f32, 1.0f32);
    let load_shot = std::env::var("STARHIVE_LOADSHOT").ok();
    loop {
        let real = forge.poll() * 0.75 + if audio.is_finished() { 0.25 } else { 0.0 };
        let dt = get_frame_time().min(0.05);
        shown += (real - shown) * (1.0 - (-dt * 7.0).exp());
        if real >= 1.0 && shown > 0.995 {
            shown = 1.0;
            out -= dt * 3.0;
        }
        draw_loading(&load_mat, &white, shown, out.max(0.0));
        if load_shot.is_some() && shown > 0.55 {
            get_screen_data().export_png(load_shot.as_ref().unwrap());
            return;
        }
        next_frame().await;
        if out <= 0.0 {
            break;
        }
    }
    let art = forge.finish();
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
    if let Some(w) = env("STARHIVE_UPDATE_PREVIEW") {
        game.debug_update(&w);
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
    let mut bench = perf::bench_secs().map(perf::Bench::new);
    if let Some(b) = bench.as_mut() {
        b.scene("attract");
    }
    if bench.is_some() {
        game.god = true;
    }
    if let Some(n) = env("STARHIVE_SCENE") {
        game.debug_scene(&n);
    }
    let autofire = env("STARHIVE_AUTOFIRE").is_some() || bench.is_some();
    let mut meter = perf::FpsMeter::new();
    let mut split = perf::Split::default();
    let mut bench_stage = 0usize;

    let mut target: Option<(u32, u32, RenderTarget, RenderTarget)> = None;
    let post = load_material(
        ShaderSource::Glsl { vertex: art::SPRITE_VS, fragment: POST_FS },
        MaterialParams {
            uniforms: vec![
                UniformDesc::new("lines", UniformType::Float1),
                UniformDesc::new("crt", UniformType::Float1),
                UniformDesc::new("time", UniformType::Float1),
            ],
            textures: vec!["Bloom".to_string()],
            ..Default::default()
        },
    )
    .expect("post shader");
    let bloom = load_material(
        ShaderSource::Glsl { vertex: art::SPRITE_VS, fragment: BLOOM_FS },
        MaterialParams { uniforms: vec![UniformDesc::new("texel", UniformType::Float2)], ..Default::default() },
    )
    .expect("bloom shader");

    let mut acc = 0.0f32;
    // test aid: run the clock faster
    let speed: f32 = std::env::var("STARHIVE_SPEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let mut frames = 0u32;
    let mut fullscreen = false;
    loop {
        if let Some(b) = bench.as_mut() {
            b.begin();
            // a quarter of the run each: attract, a swarm stage, a later stage, the boss
            let part = (((b.elapsed() / b.secs) * 4.0) as usize).min(3);
            if part != bench_stage {
                bench_stage = part;
                let (name, st) = [("attract", 0), ("stage 1", 1), ("stage 4", 4), ("boss 7", 7)][part.min(3)];
                b.scene(name);
                if st > 0 {
                    game.start_game(st);
                }
            }
        }
        meter.tick(get_frame_time());
        if frames % 300 == 299 {
            perf::log(&format!("{}  ·  {}  ·  {}", meter.label(), split.take(), game.crowd()));
        }
        if perf::toggle_pressed() {
            game.settings.show_fps = !game.settings.show_fps;
            game.settings.save();
        }
        if is_key_pressed(KeyCode::F11) {
            game.settings.fullscreen = !game.settings.fullscreen;
            game.settings.save();
        }
        if game.settings.fullscreen != fullscreen {
            fullscreen = game.settings.fullscreen;
            set_fullscreen(fullscreen);
        }
        game.poll_updater();
        if game.quit {
            break;
        }
        input.poll();
        if (is_key_pressed(KeyCode::Escape) || input.back_pressed) && game.escape() {
            game.settings.save();
            break;
        }
        if autofire {
            input.fire = true;
            input.axis_x = (get_time() as f32 * 0.9 * speed).sin();
            if game.is_free() {
                // test pilot: weaves round the arena and lets the ship aim itself
                let t = get_time() as f32 * speed;
                input.move2 = vec2((t * 1.3).cos(), (t * 1.9).sin());
                input.aim2 = Vec2::ZERO;
            } else if let Some(dx) = game.debug_boss_dx() {
                input.axis_x = (dx / 30.0).clamp(-1.0, 1.0);
            }
        }
        if frames % 120 == 0 && game.debug_log {
            if let (Some((hp, max)), true) = (game.debug_boss_hp(), autofire) {
                println!("boss hp {hp}/{max}");
            }
        }
        game.pad_name = input.pad_name.clone();
        acc += get_frame_time().min(0.1) * speed;
        let t0 = std::time::Instant::now();
        while acc >= STEP {
            game.update(STEP, &input);
            input.clear_pressed();
            acc -= STEP;
        }
        let sim = t0.elapsed().as_secs_f32();
        for (strong, weak, ms) in game.rumble.drain(..) {
            input.rumble(strong, weak, ms);
        }

        // ── the scene, supersampled, at the shape of the window ──
        let (sw, sh) = (screen_width().max(1.0), screen_height().max(1.0));
        let (vw, vh) = if sw / sh > W / H { (H * sw / sh, H) } else { (W, W * sh / sw) };
        let rect = Rect::new((W - vw) / 2.0, (H - vh) / 2.0, vw, vh);
        let dpi = screen_dpi_scale();
        let cap = if cfg!(target_os = "android") { 1920.0 * 1080.0 } else { 3840.0 * 2160.0 };
        let ss = (cap / (sw * sh * dpi * dpi)).sqrt().min(2.0) * dpi;
        let (pw, ph) = ((sw * ss) as u32, (sh * ss) as u32);
        if target.as_ref().map(|t| (t.0, t.1)) != Some((pw, ph)) {
            let big = render_target_ex(pw, ph, RenderTargetParams { sample_count: 1, depth: true });
            let small = render_target((pw / 4).max(1), (ph / 4).max(1));
            big.texture.set_filter(FilterMode::Linear);
            small.texture.set_filter(FilterMode::Linear);
            target = Some((pw, ph, big, small));
        }
        let (_, _, rt, bloom_rt) = target.as_ref().unwrap();
        let mut cam = Camera2D::from_display_rect(rect);
        cam.zoom.y = -cam.zoom.y; // render targets are y-flipped relative to the screen
        cam.target += game.shake();
        cam.render_target = Some(rt.clone());
        set_camera(&cam);
        clear_background(BLACK);
        let view = game::View { pass: rt.render_pass.raw_miniquad_id(), cam: r3d::camera(cam.matrix(), vec2(W / 2.0, H / 2.0)), rect, px: vw / pw as f32 };
        game.fit(&view);
        game.draw(&view);

        // ── bloom at quarter size ──
        let mut bcam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, 1.0, 1.0));
        bcam.zoom.y = -bcam.zoom.y;
        bcam.render_target = Some(bloom_rt.clone());
        set_camera(&bcam);
        gl_use_material(&bloom);
        bloom.set_uniform("texel", vec2(1.0 / (vw * 2.0), 1.0 / (vh * 2.0)));
        draw_texture_ex(&rt.texture, 0.0, 0.0, WHITE, DrawTextureParams { dest_size: Some(vec2(1.0, 1.0)), ..Default::default() });
        gl_use_default_material();

        // ── finish to the window ──
        set_default_camera();
        clear_background(BLACK);
        gl_use_material(&post);
        post.set_texture("Bloom", bloom_rt.texture.clone());
        post.set_uniform("lines", sh / 3.0);
        post.set_uniform("crt", if game.crt() { 1.0f32 } else { 0.0f32 });
        post.set_uniform("time", (get_time() % 10.0) as f32);
        draw_texture_ex(&rt.texture, 0.0, 0.0, WHITE, DrawTextureParams { dest_size: Some(vec2(sw, sh)), ..Default::default() });
        gl_use_default_material();

        if game.settings.show_fps {
            let t = meter.label().replace('·', "-");
            let s = 2.0;
            draw_rectangle(8.0, 8.0, font::width(&t, s) + 16.0, 7.0 * s + 12.0, Color::new(0.02, 0.03, 0.08, 0.8));
            font::text(&t, 16.0, 14.0, s, Color::new(0.6, 0.95, 1.0, 1.0));
        }
        frames += 1;
        split.add(sim, t0.elapsed().as_secs_f32() - sim);
        if let Some(b) = bench.as_mut() {
            if b.end() {
                break;
            }
        }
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
    // Android: close the activity too, back to the TV's home screen
    #[cfg(target_os = "android")]
    android::finish_app();
}

/// Wide windows get a dark cabinet surround with a soft glow, instead of flat bars.

fn draw_loading(mat: &Material, white: &Texture2D, k: f32, fade: f32) {
    let (w, h) = (screen_width(), screen_height());
    clear_background(BLACK);
    gl_use_material(mat);
    mat.set_uniform("par", vec4(w / h, k, get_time() as f32, fade));
    draw_texture_ex(white, 0.0, 0.0, WHITE, DrawTextureParams { dest_size: Some(vec2(w, h)), ..Default::default() });
    gl_use_default_material();
    let u = (w / 600.0).min(h / 500.0).min(2.2);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let c = |r: f32, g: f32, b: f32| Color::new(r, g, b, fade);
    font::center("STARHIVE", cx, cy - 44.0 * u, 6.0 * u, c(0.95, 0.98, 1.0));
    let bw = 330.0 * u;
    draw_rectangle(cx - bw / 2.0, cy + 26.0 * u, bw, 3.0 * u, Color::new(0.16, 0.20, 0.34, fade));
    draw_rectangle(cx - bw / 2.0, cy + 26.0 * u, bw * k, 3.0 * u, c(0.40, 0.85, 1.0));
    let step = ["FORGING HULLS", "GROWING THE HIVE", "CHARTING SKIES", "TUNING SYNTHESIZERS", "READY"][((k * 4.0) as usize).min(4)];
    font::text(step, cx - bw / 2.0, cy + 40.0 * u, 1.6 * u, c(0.62, 0.72, 0.92));
    font::right(&format!("{}%", (k * 100.0) as u32), cx + bw / 2.0, cy + 40.0 * u, 1.6 * u, c(0.62, 0.72, 0.92));
}
