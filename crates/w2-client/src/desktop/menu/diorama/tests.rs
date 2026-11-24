use super::scene::{Mulberry, Scene, make_heights};
use super::*;
use crate::menu_art::sprites::{RawFrame, RawSheet};

fn solid(width: usize, height: usize, rgba: [u8; 4]) -> Rgba {
    Rgba::new(width, height, rgba.repeat(width * height)).unwrap()
}

fn sheet(frames: usize, width: u32, height: u32, flags: u16) -> Sheet {
    RawSheet {
        frames: (0..frames)
            .map(|_| RawFrame {
                left: -(width as i32) / 2,
                top: -(height as i32) / 2,
                width,
                height,
                rgba: [200, 100, 50, 255].repeat((width * height) as usize),
            })
            .collect(),
        box_size: (0, 0),
        flags,
    }
    .normalise()
    .unwrap()
}

fn theme() -> ThemeArt {
    ThemeArt {
        key: "test".to_owned(),
        soil: solid(8, 8, [90, 60, 30, 255]),
        grass: Some(solid(64, 6, [30, 160, 40, 255])),
        sky: Some(solid(8, 32, [40, 60, 120, 255])),
        back: None,
        debris: Some(sheet(4, 3, 3, 0)),
        waves: Some(sheet(12, 64, 10, 0)),
        fill: Some(solid(16, 16, [20, 30, 90, 255])),
        objects: vec![("rock".to_owned(), solid(20, 30, [128, 128, 128, 255]))],
        skipped: Vec::new(),
    }
}

fn gfx() -> GfxArt {
    let mut gfx = GfxArt::default();
    for &(_, name) in sprites::WORM_ANIMS {
        gfx.anims.insert(name, sheet(6, 20, 26, 2));
    }
    for &(_, name) in sprites::EFFECTS {
        gfx.fx.insert(name, sheet(8, 40, 40, 0));
    }
    gfx
}

#[test]
fn mulberry_matches_the_prototype() {
    let mut rand = Mulberry::new(12345);
    let values = [rand.next(), rand.next(), rand.next()];
    let expected = [0.9797282677609473, 0.3067522644996643, 0.484205421525985];
    for (value, expected) in values.into_iter().zip(expected) {
        assert!((value - expected).abs() < 1e-15, "{value} != {expected}");
    }
    let mut rand = Mulberry::new(4_000_000_000);
    assert!((rand.next() - 0.6919068221468478).abs() < 1e-15);
}

#[test]
fn heights_match_the_prototype() {
    for (seed, expected) in [
        (
            7,
            [
                456.0,
                323.3752051390763,
                216.9865267741254,
                285.74202927230084,
            ],
        ),
        (
            99,
            [
                456.0,
                323.8433953516392,
                428.5114880594908,
                282.6326673796677,
            ],
        ),
    ] {
        let heights = make_heights(200, 480, seed);
        for (index, expected) in [0, 50, 104, 150].into_iter().zip(expected) {
            assert!(
                (heights[index] - expected).abs() < 1e-9,
                "seed {seed} x {index}"
            );
        }
    }
}

fn built(seed: u32) -> Scene {
    let art = theme();
    let mut scene = Scene::new(&art, seed);
    scene.resize(640, 480, &art);
    scene
}

#[test]
fn the_island_is_soil_under_grass_with_worms_on_top() {
    let scene = built(7);
    assert_eq!((scene.land.width, scene.land.height), (576, 480));
    assert_eq!((scene.land_x, scene.water_y), (32.0, 384.0));
    assert!(scene.land_dirty);
    // Same seed, same island.
    assert_eq!(built(7).land, scene.land);
    assert_ne!(built(8).land, scene.land);
    let x = scene.land_x + 288.0;
    let top = scene.surface(x, 0.0);
    assert!(top < 480.0);
    let at = |y: f64| {
        let i = ((y as usize) * scene.land.width + 288) * 4;
        scene.land.pixels[i..i + 4].to_vec()
    };
    assert_eq!(at(top + 1.0), [30, 160, 40, 255], "grass on top");
    assert_eq!(at(479.0), [90, 60, 30, 255], "soil below");
    assert!(top > 0.0 && at(top - 1.0)[3] == 0, "sky above");
    assert!(!scene.worms.is_empty() && scene.worms.len() <= 6);
    for worm in &scene.worms {
        assert_eq!(worm.y, scene.surface(worm.x, 0.0) - 1.0);
        assert!(worm.y < scene.water_y - 4.0);
    }
    assert_eq!(scene.debris.len(), 24);
}

#[test]
fn booms_bite_the_island_and_fling_nearby_worms() {
    let mut scene = built(7);
    let gfx = gfx();
    let worm = scene.worms[0].clone();
    let (x, y) = (worm.x, worm.y - 4.0);
    scene.land_dirty = false;
    assert!(scene.boom(x, y, 22.0));
    assert!(scene.land_dirty);
    assert!(
        scene.surface(x, y - 22.0) > y + 20.0,
        "a hole under the blast"
    );
    assert_eq!(scene.effects.len(), 2);
    assert_eq!(scene.worms[0].anim, "fly-down");
    assert!(scene.worms[0].vy < 0.0);
    assert!(!scene.boom(x, -100.0, 10.0), "sky");
    for _ in 0..400 {
        scene.step(&gfx);
    }
    assert!(scene.effects.is_empty(), "effects expire");
    for worm in &scene.worms {
        assert!(worm.y <= scene.water_y + 10.0);
        if worm.vy == 0.0 {
            assert_eq!(
                worm.y,
                scene.surface(worm.x, worm.y - 6.0) - 1.0,
                "standing on land"
            );
        }
    }
}

#[test]
fn worms_keep_to_the_island_over_time() {
    let mut scene = built(3);
    let gfx = gfx();
    let count = scene.worms.len();
    let mut animations = std::collections::BTreeSet::new();
    for _ in 0..5000 {
        scene.step(&gfx);
        animations.extend(scene.worms.iter().map(|w| w.anim));
    }
    assert_eq!(scene.worms.len(), count, "nobody walks into the sea");
    assert!(
        animations.contains("walk") && animations.contains("land"),
        "{animations:?}"
    );
    for debris in &scene.debris {
        assert!(debris.y <= scene.water_y + 1.0);
    }
}

fn paint_slope(scene: &mut Scene, rise: i32, run: i32) {
    scene.land.pixels.fill(0);
    let centre = scene.land.width as i32 / 2;
    for x in 0..scene.land.width {
        let top =
            (240 + ((x as i32 - centre) * rise).div_euclid(run)).clamp(0, scene.h as i32) as usize;
        for y in top..scene.h {
            let i = (y * scene.land.width + x) * 4;
            scene.land.pixels[i..i + 4].copy_from_slice(&[90, 60, 30, 255]);
        }
    }
}

fn walking_scene(rise: i32, run: i32, flip: bool) -> Scene {
    let mut scene = built(7);
    paint_slope(&mut scene, rise, run);
    scene.worms.truncate(1);
    let x = scene.land_x + (scene.land.width / 2) as f64;
    let y = scene.surface(x, 0.0) - 1.0;
    let worm = &mut scene.worms[0];
    worm.x = x;
    worm.y = y;
    worm.flip = flip;
    worm.anim = "walk";
    worm.start = 0;
    worm.next = f64::INFINITY;
    scene.ticks = 7;
    scene
}

#[test]
fn walking_slope_poses_follow_terrain_and_facing_at_the_existing_animation_phase() {
    let art = theme();
    for (rise, run, flip, pose) in [
        (0, 1, false, "walk"),
        (0, 1, true, "walk"),
        (1, 2, false, "walk-up"),
        (1, 2, true, "walk-down"),
        (-1, 2, false, "walk-down"),
        (-1, 2, true, "walk-up"),
        (1, 8, true, "walk"),
    ] {
        // Also exercise the fallback for archives without the slope sprites.
        for variants in [true, false] {
            let mut gfx = gfx();
            if !variants {
                gfx.anims.remove("walk-up");
                gfx.anims.remove("walk-down");
            }
            let mut scene = walking_scene(rise, run, flip);
            scene.step(&gfx);
            let worm = &scene.worms[0];
            assert_eq!(
                worm.draw_animation(),
                pose,
                "rise {rise}/{run}, flip {flip}"
            );
            assert_eq!((worm.anim, worm.start), ("walk", 0));
            let ctx = ui::Context::default();
            let gfx_tex = GfxTextures::upload(&ctx, &gfx);
            let theme_tex = ThemeTextures::upload(&ctx, &art);
            let island = Tex::upload(&ctx, "island", &scene.land, TextureOptions::NEAREST);
            let mut batch = draw::Batch::new(ui::Pos2::ZERO, 1.0);
            draw::draw(
                &mut batch,
                &draw::Frame {
                    scene: &scene,
                    gfx: &gfx,
                    gfx_tex: &gfx_tex,
                    theme: &art,
                    theme_tex: &theme_tex,
                    island: &island,
                    look: (0.0, 0.0),
                },
            );
            let drawn = if variants { pose } else { "walk" };
            let meshes = batch.into_meshes();
            let mesh = meshes
                .iter()
                .find(|m| m.texture_id == gfx_tex.anims[drawn].handle.id())
                .expect("the selected walking texture is drawn");
            let sheet = &gfx.anims[drawn];
            let frame = sheet.frame_at(scene.ticks, true);
            let (cx, cy) = sheet.cell_origin(frame);
            let u = if flip { cx + sheet.cell.0 } else { cx };
            assert_eq!(
                mesh.vertices[0].uv.x,
                u as f32 / gfx_tex.anims[drawn].size.0
            );
            assert_eq!(
                mesh.vertices[0].uv.y,
                cy as f32 / gfx_tex.anims[drawn].size.1
            );
        }
    }
}

#[test]
fn walking_slope_pose_holds_on_shallow_ground_clears_on_turns_and_resets_in_air() {
    let gfx = gfx();
    let mut scene = walking_scene(1, 2, true);
    scene.step(&gfx);
    assert_eq!(scene.worms[0].draw_animation(), "walk-down");
    paint_slope(&mut scene, 1, 8);
    scene.step(&gfx);
    assert_eq!(scene.worms[0].draw_animation(), "walk-down");
    scene.worms[0].flip = false;
    scene.step(&gfx);
    assert_eq!(scene.worms[0].draw_animation(), "walk");
    scene.step(&gfx);
    assert_eq!(scene.worms[0].draw_animation(), "walk");
    paint_slope(&mut scene, 1, 2);
    scene.step(&gfx);
    assert_eq!(scene.worms[0].draw_animation(), "walk-up");
    paint_slope(&mut scene, 0, 1);
    scene.step(&gfx);
    assert_eq!(scene.worms[0].draw_animation(), "walk");
    paint_slope(&mut scene, 1, 2);
    scene.step(&gfx);
    assert_eq!(scene.worms[0].draw_animation(), "walk-up");
    scene.worms[0].vy = -2.4;
    scene.worms[0].anim = "jump";
    scene.step(&gfx);
    assert_eq!(scene.worms[0].slope_pose, 0);
    assert_eq!(scene.worms[0].draw_animation(), "jump");
}

#[test]
fn batches_share_meshes_and_snap_to_the_scale() {
    let ctx = ui::Context::default();
    let tex = Tex::sheet(&ctx, "t", &sheet(4, 10, 10, 0));
    let a = sheet(4, 10, 10, 0);
    let mut batch = draw::Batch::new(ui::pos2(0.0, 0.0), 2.0);
    batch.sprite(&a, &tex, 1, (20.4, 30.6), false, ui::Color32::WHITE);
    batch.sprite(&a, &tex, 1, (20.4, 30.6), true, ui::Color32::WHITE);
    batch.quad(
        ui::TextureId::default(),
        (0.0, 0.0),
        (1.0, 1.0),
        ui::Rect::NOTHING,
        ui::Color32::WHITE,
    );
    let meshes = batch.into_meshes();
    assert_eq!(meshes.len(), 2);
    let quad = &meshes[0].vertices;
    assert_eq!(quad.len(), 8);
    // Anchor (5, 5) at (20, 31), doubled.
    assert_eq!(quad[0].pos, ui::pos2(30.0, 52.0));
    assert_eq!(quad[2].pos, ui::pos2(50.0, 72.0));
    assert_eq!((quad[0].uv.x, quad[2].uv.x), (0.25, 0.5));
    assert_eq!((quad[4].uv.x, quad[6].uv.x), (0.5, 0.25), "mirrored");
}

#[test]
fn drifting_layers_snap_to_physical_pixels_and_anchored_ones_to_logical() {
    let ctx = ui::Context::default();
    let tex = Tex::sheet(&ctx, "t", &sheet(4, 10, 10, 0));
    let a = sheet(4, 10, 10, 0);
    // Two points per logical pixel at two pixels per point: a quarter-pixel grid.
    let mut batch = draw::Batch::new(ui::pos2(0.0, 0.0), 2.0).on_physical_grid(2.0);
    assert_eq!(batch.glide(20.4), 20.5);
    assert_eq!(batch.glide(20.1), 20.0);
    batch.gliding_sprite(&a, &tex, 1, (20.4, 30.6), ui::Color32::WHITE);
    batch.sprite(&a, &tex, 1, (20.4, 30.6), false, ui::Color32::WHITE);
    let meshes = batch.into_meshes();
    let quads = &meshes[0].vertices;
    // Anchor (5, 5): drifting top-left (15.5, 25.5), anchored (15, 26), doubled.
    assert_eq!(quads[0].pos, ui::pos2(31.0, 51.0));
    assert_eq!(quads[4].pos, ui::pos2(30.0, 52.0));
    // Without a physical grid, gliding is the original logical rounding.
    let batch = draw::Batch::new(ui::pos2(0.0, 0.0), 2.0);
    assert_eq!(batch.glide(20.4), 20.0);
}

#[test]
fn themes_load_in_the_background_and_cross_fade() {
    let Ok(root) = std::env::var("W2_MENU_ART_ROOT") else {
        return;
    };
    let source = Arc::new(NativeDirectory::open(root).unwrap());
    let ctx = ui::Context::default();
    let rect = ui::Rect::from_min_size(ui::Pos2::ZERO, ui::vec2(1280.0, 960.0));
    let painter = ui::Painter::new(ctx.clone(), ui::LayerId::background(), rect);
    let mut diorama = Diorama::new();
    diorama.set_source(Some(source.clone()));
    assert!(BOOT_THEMES.contains(&diorama.theme().unwrap()));
    let mut time = 0.0;
    let mut frame = |diorama: &mut Diorama| {
        time += 1.0 / 60.0;
        ctx.input_mut(|i| i.time = time);
        diorama.paint(&ctx, &painter, rect);
        time
    };
    while !diorama.ready() {
        let time = frame(&mut diorama);
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(time < 60.0, "{:?}", diorama.error());
    }
    let first = diorama.theme().unwrap().to_owned();
    let next = diorama
        .themes()
        .iter()
        .find(|t| t.key != first)
        .unwrap()
        .key
        .clone();
    diorama.set_theme(&next);
    assert_eq!(diorama.theme(), Some(next.as_str()));
    for _ in 0..240 {
        frame(&mut diorama);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(diorama.ready());
    assert_eq!(diorama.stage.as_ref().unwrap().art.key, next);
    assert_eq!(diorama.opacity, 1.0);
    assert!(diorama.boom_at(ui::pos2(640.0, 900.0), 22.0));
    assert_eq!(diorama.take_events().len(), 1);
    // Same source again: nothing reloads.
    diorama.set_source(Some(source));
    assert!(diorama.ready());
}

/// Software-rasterise the diorama's quads for a look at the result:
/// `W2_MENU_ART_ROOT=/path/to/game W2_DIORAMA_RGBA=/tmp/diorama.rgba cargo test
/// --profile ci -p w2-client --lib diorama -- --ignored --nocapture`, then
/// convert the 960×540 RGBA dump with any image tool.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn renders_a_frame_for_inspection() {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let out = std::env::var("W2_DIORAMA_RGBA").expect("W2_DIORAMA_RGBA");
    let theme = std::env::var("W2_DIORAMA_THEME").unwrap_or_else(|_| "cheese".to_owned());
    let source = NativeDirectory::open(root).unwrap();
    let art = sprites::DioramaArt::load(&source, &theme).unwrap();
    let ctx = ui::Context::default();
    let gfx_tex = GfxTextures::upload(&ctx, &art.gfx);
    let theme_tex = ThemeTextures::upload(&ctx, &art.theme);
    let (w, h) = (960, 540);
    let mut scene = Scene::new(&art.theme, 1234);
    scene.resize(w, h, &art.theme);
    for _ in 0..300 {
        scene.step(&art.gfx);
    }
    scene.boom(w as f64 * 0.62, h as f64 * 0.55, 30.0);
    for _ in 0..6 {
        scene.step(&art.gfx);
    }
    let island = Tex::upload(&ctx, "island", &scene.land, TextureOptions::NEAREST);
    let mut batch = draw::Batch::new(ui::Pos2::ZERO, 1.0);
    let started = std::time::Instant::now();
    draw::draw(
        &mut batch,
        &draw::Frame {
            scene: &scene,
            gfx: &art.gfx,
            gfx_tex: &gfx_tex,
            theme: &art.theme,
            theme_tex: &theme_tex,
            island: &island,
            look: (0.2, -0.1),
        },
    );
    let meshes = batch.into_meshes();
    println!(
        "{} meshes, {} quads, built in {:?}",
        meshes.len(),
        meshes.iter().map(|m| m.vertices.len() / 4).sum::<usize>(),
        started.elapsed()
    );
    let mut canvas = vec![0_u8; w * h * 4];
    for mesh in &meshes {
        let image = ctx.texture(mesh.texture_id);
        for quad in mesh.vertices.as_chunks::<4>().0 {
            raster(&mut canvas, (w, h), image.as_ref(), quad);
        }
    }
    std::fs::write(&out, canvas).unwrap();
    println!("wrote {w}x{h} RGBA to {out}");
}

/// Nearest-sampled, repeating, alpha-blended axis-aligned quad.
fn raster(
    canvas: &mut [u8],
    (w, h): (usize, usize),
    image: Option<&ui::ColorImage>,
    quad: &[ui::Vertex],
) {
    let (p0, p1) = (quad[0].pos, quad[2].pos);
    let (t0, t1) = (quad[0].uv, quad[2].uv);
    let tint = quad[0].color.to_array();
    let x_range = (p0.x.max(0.0) as usize)..(p1.x.min(w as f32).max(0.0) as usize);
    for y in (p0.y.max(0.0) as usize)..(p1.y.min(h as f32).max(0.0) as usize) {
        let v = t0.y + (y as f32 + 0.5 - p0.y) / (p1.y - p0.y) * (t1.y - t0.y);
        for x in x_range.clone() {
            let u = t0.x + (x as f32 + 0.5 - p0.x) / (p1.x - p0.x) * (t1.x - t0.x);
            let texel = image.map_or([255; 4], |image| {
                let tx =
                    ((u * image.size[0] as f32).floor() as i64).rem_euclid(image.size[0] as i64);
                let ty =
                    ((v * image.size[1] as f32).floor() as i64).rem_euclid(image.size[1] as i64);
                image.pixels[ty as usize * image.size[0] + tx as usize].to_array()
            });
            let alpha = f32::from(texel[3]) / 255.0 * f32::from(tint[3]) / 255.0;
            let d = (y * w + x) * 4;
            for c in 0..3 {
                let src = f32::from(texel[c]) * f32::from(tint[c]) / 255.0;
                canvas[d + c] = (src * alpha + f32::from(canvas[d + c]) * (1.0 - alpha)) as u8;
            }
            canvas[d + 3] = 255;
        }
    }
}
