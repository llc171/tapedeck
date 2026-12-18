//! The portable cassette player of the immersive mode, in 3D: a brushed
//! metal body that holds the playing tape behind a clear door. The door
//! swings open, the tape slides out of it and the next one in, and the
//! door shuts; the keys on top go down, the spindles turn with the reels,
//! the volume wheel follows the volume and a light keeps time with the music.
//!
//! Sizes are in the world units of the tapes (`TAPE`), with the player's
//! front facing +z and its center at the origin.

use std::f32::consts::TAU;

use super::*;

/// Body width, height and depth.
const W: f32 = 3.42;
const H: f32 = 2.67;
const D: f32 = 0.95;
const BODY_R: f32 = 0.24;
/// On screen the player, tilted to show its top, is about this tall for its width.
pub(crate) const ASPECT: f32 = 0.84;

/// The tape compartment, a little larger than a tape, and the height of its center.
const WELL: Vec2 = vec2(TAPE.x + 0.14, TAPE.y + 0.14);
const WELL_Y: f32 = 0.19;
/// The door: thickness, width of its frame around the glass, and how far it opens.
const LID_T: f32 = 0.07;
const LID_FRAME: f32 = 0.11;
const LID_OPEN: f32 = 0.8;
/// Depth of a seated tape's center, just behind the door, and of the compartment floor.
const TAPE_Z: f32 = D / 2.0 - LID_T - 0.02 - TAPE.z / 2.0;
const FLOOR_Z: f32 = TAPE_Z - TAPE.z / 2.0 - 0.03;
/// Reel hubs of a seated tape, where the spindles come up.
const SPINDLE_X: f32 = 82.0 / FACE_W * TAPE.x;
const SPINDLE_Y: f32 = WELL_Y + TAPE.y / 2.0 - 143.0 / FACE_H * TAPE.y;

const LED: Vec2 = vec2(W / 2.0 - 0.32, -H / 2.0 + 0.25);
const WHEEL: Vec2 = vec2(W / 2.0 - 0.04, 0.42);
const WHEEL_R: f32 = 0.34;
/// Keys along the top, left to right: their centers, and the deck key each
/// one is (see `App::press`): stop / eject, play, rewind, fast forward.
const KEYS: [(f32, usize, &str); 4] = [(0.05, 3, "STOP/EJ"), (0.5, 1, "PLAY"), (0.95, 0, "REW"), (1.4, 2, "FF")];
const JACK_X: f32 = -W / 2.0 + 0.45;

/// Pixels per unit of the printed front.
const PPU: f32 = 300.0;

const SIDE: Color = Color::new(0.15, 0.155, 0.17, 1.0);
const SILVER: Color = Color::new(0.8, 0.81, 0.83, 1.0);
const GRAPHITE: Color = Color::new(0.1, 0.105, 0.115, 1.0);
const PIT: Color = Color::new(0.045, 0.045, 0.05, 1.0);
const PRINT: Color = Color::new(0.12, 0.13, 0.15, 1.0);

/// Where the swap of one tape for another has got to.
struct Swap {
    /// How far the door is open, 0..1.
    lid: f32,
    /// The tape leaving, and how far out of the door it has slid, 0..1.
    leaving: Option<(usize, f32)>,
    /// How far the playing tape still is from its seat, 1..0.
    arriving: f32,
    /// The stop / eject key is held down while the door opens.
    eject: bool,
    done: bool,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Points around a rounded rectangle centered at `at`, counter-clockwise,
/// with their outward normals. Every outline has the same number of points,
/// so any two can be joined into a ring.
fn rounded(w: f32, h: f32, r: f32, at: Vec2) -> Vec<(Vec2, Vec2)> {
    const SEG: usize = 8;
    let r = r.min(w / 2.0).min(h / 2.0);
    let (x, y) = (w / 2.0 - r, h / 2.0 - r);
    let corners = [(vec2(x, y), 0.0), (vec2(-x, y), FRAC_PI_2), (vec2(-x, -y), PI), (vec2(x, -y), 1.5 * PI)];
    let mut out = Vec::with_capacity(4 * (SEG + 1));
    for (c, start) in corners {
        for k in 0..=SEG {
            let a = start + FRAC_PI_2 * k as f32 / SEG as f32;
            let n = vec2(a.cos(), a.sin());
            out.push((at + c + n * r, n));
        }
    }
    out
}

/// Vertex color for a surface of color `c` facing `n` (in the space of
/// `m`): a key light from the upper left in front, a little ambient light,
/// and a highlight where the surface turns the light towards the viewer.
fn lit(m: &Mat4, n: Vec3, c: Color) -> [u8; 4] {
    let n = m.transform_vector3(n).normalize_or_zero();
    let light = vec3(-0.35, 0.75, 0.55).normalize();
    let half = (light + Vec3::Z).normalize();
    let diffuse = n.dot(light).max(0.0);
    let spec = n.dot(half).max(0.0).powi(30) * 0.35;
    let k = 0.5 + 0.5 * diffuse;
    let ch = |x: f32| ((x * k + spec).min(1.0) * 255.0) as u8;
    [ch(c.r), ch(c.g), ch(c.b), (c.a * 255.0) as u8]
}

fn scaled(c: Color, k: f32) -> Color {
    Color::new(c.r * k, c.g * k, c.b * k, c.a)
}

/// Collects lit triangles to draw as one mesh.
#[derive(Default)]
struct Builder {
    v: Vec<Vertex>,
    i: Vec<u16>,
}

impl Builder {
    fn vert(&mut self, m: &Mat4, p: Vec3, n: Vec3, c: Color, uv: Vec2) -> u16 {
        self.v.push(Vertex { position: m.transform_point3(p), uv, color: lit(m, n, c), normal: Vec4::ZERO });
        (self.v.len() - 1) as u16
    }

    /// A vertex that gives off its own light, whatever it faces.
    fn glow(&mut self, m: &Mat4, p: Vec3, c: Color) -> u16 {
        let ch = |x: f32| (x.clamp(0.0, 1.0) * 255.0) as u8;
        self.v.push(Vertex { position: m.transform_point3(p), uv: Vec2::ZERO, color: [ch(c.r), ch(c.g), ch(c.b), ch(c.a)], normal: Vec4::ZERO });
        (self.v.len() - 1) as u16
    }

    fn quad(&mut self, a: u16, b: u16, c: u16, d: u16) {
        self.i.extend([a, b, c, a, c, d]);
    }

    /// The sides of a prism over `outline`, from depth `z0` to `z1`, facing
    /// out, or in for the walls of a hole.
    fn walls(&mut self, m: &Mat4, outline: &[(Vec2, Vec2)], z0: f32, z1: f32, c: Color, inward: bool) {
        let n = outline.len();
        for k in 0..n {
            let (p, normal) = outline[k];
            let (q, normal_q) = outline[(k + 1) % n];
            let s = if inward { -1.0 } else { 1.0 };
            let (np, nq) = ((normal * s).extend(0.0), (normal_q * s).extend(0.0));
            let a = self.vert(m, p.extend(z0), np, c, Vec2::ZERO);
            let b = self.vert(m, q.extend(z0), nq, c, Vec2::ZERO);
            let cc = self.vert(m, q.extend(z1), nq, c, Vec2::ZERO);
            let d = self.vert(m, p.extend(z1), np, c, Vec2::ZERO);
            self.quad(a, b, cc, d);
        }
    }

    /// A flat cap over a convex outline at depth `z`, facing `nz` (±1).
    fn cap(&mut self, m: &Mat4, outline: &[(Vec2, Vec2)], z: f32, nz: f32, c: Color) {
        let center = outline.iter().map(|(p, _)| *p).sum::<Vec2>() / outline.len() as f32;
        let n = vec3(0.0, 0.0, nz);
        let mid = self.vert(m, center.extend(z), n, c, Vec2::ZERO);
        let first = self.v.len() as u16;
        for (p, _) in outline {
            self.vert(m, p.extend(z), n, c, Vec2::ZERO);
        }
        let count = outline.len() as u16;
        for k in 0..count {
            self.i.extend([mid, first + k, first + (k + 1) % count]);
        }
    }

    /// The flat band between two outlines at depth `z`; with `uv`, mapped
    /// onto the printed front of the body.
    fn ring(&mut self, m: &Mat4, outer: &[(Vec2, Vec2)], inner: &[(Vec2, Vec2)], z: f32, nz: f32, c: Color, uv: bool) {
        let n = vec3(0.0, 0.0, nz);
        let map = |p: Vec2| if uv { vec2((p.x + W / 2.0) / W, (p.y + H / 2.0) / H) } else { Vec2::ZERO };
        let count = outer.len();
        let first = self.v.len() as u16;
        for k in 0..count {
            let (p, q) = (outer[k].0, inner[k].0);
            self.vert(m, p.extend(z), n, c, map(p));
            self.vert(m, q.extend(z), n, c, map(q));
        }
        for k in 0..count as u16 {
            let next = (k + 1) % count as u16;
            let (a, b, c2, d) = (first + 2 * k, first + 2 * next, first + 2 * next + 1, first + 2 * k + 1);
            self.quad(a, b, c2, d);
        }
    }

    /// A box centered at `at`.
    fn cuboid(&mut self, m: &Mat4, at: Vec3, size: Vec3, c: Color) {
        let h = size / 2.0;
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            for s in [-1.0, 1.0] {
                let n = axis * s;
                // Two directions across the face.
                let (u, v) = if axis == Vec3::X { (Vec3::Y, Vec3::Z) } else if axis == Vec3::Y { (Vec3::Z, Vec3::X) } else { (Vec3::X, Vec3::Y) };
                let center = at + n * h;
                let (u, v) = (u * h, v * h);
                let a = self.vert(m, center - u - v, n, c, Vec2::ZERO);
                let b = self.vert(m, center + u - v, n, c, Vec2::ZERO);
                let cc = self.vert(m, center + u + v, n, c, Vec2::ZERO);
                let d = self.vert(m, center - u + v, n, c, Vec2::ZERO);
                self.quad(a, b, cc, d);
            }
        }
    }

    /// A cylinder along z from `z0` to `z1` with a cap at `z1`. With
    /// `knurl`, every other facet is darker, like the grip of a wheel, so
    /// turning it shows.
    fn cylinder(&mut self, m: &Mat4, r: f32, z0: f32, z1: f32, segs: usize, c: Color, knurl: bool) {
        let at = |a: f32, z: f32| vec3(r * a.cos(), r * a.sin(), z);
        for k in 0..segs {
            let (a0, a1) = (k as f32 / segs as f32 * TAU, (k + 1) as f32 / segs as f32 * TAU);
            let mid = (a0 + a1) / 2.0;
            let n = vec3(mid.cos(), mid.sin(), 0.0);
            let color = if knurl && k % 2 == 1 { scaled(c, 0.6) } else { c };
            let a = self.vert(m, at(a0, z0), n, color, Vec2::ZERO);
            let b = self.vert(m, at(a1, z0), n, color, Vec2::ZERO);
            let cc = self.vert(m, at(a1, z1), n, color, Vec2::ZERO);
            let d = self.vert(m, at(a0, z1), n, color, Vec2::ZERO);
            self.quad(a, b, cc, d);
        }
        let mid = self.vert(m, vec3(0.0, 0.0, z1), Vec3::Z, c, Vec2::ZERO);
        let first = self.v.len() as u16;
        for k in 0..segs {
            self.vert(m, at(k as f32 / segs as f32 * TAU, z1), Vec3::Z, c, Vec2::ZERO);
        }
        for k in 0..segs as u16 {
            self.i.extend([mid, first + k, first + (k + 1) % segs as u16]);
        }
    }

    fn flush(&mut self, texture: Option<Texture2D>) {
        if !self.v.is_empty() {
            let vertices = std::mem::take(&mut self.v);
            let indices = std::mem::take(&mut self.i);
            draw_mesh(&Mesh { vertices, indices, texture });
        }
    }
}

impl App {
    /// The door, the tape leaving and the tape arriving, from when the tape
    /// in the deck last changed.
    fn swap(&self) -> Swap {
        let t = ((get_time() - self.immersive_load_at) as f32) / self.settings.motion().max(0.05);
        let leaving = self.immersive_prev.and_then(|id| self.index_of(id)).filter(|&i| self.current != Some(i));
        // With a tape to take out first, the new one waits for it.
        let wait = if leaving.is_some() { 0.4 } else { 0.0 };
        let lid = smooth(t / 0.35) * (1.0 - smooth((t - 0.85 - wait) / 0.3));
        let out = ((t - 0.2) / 0.5).clamp(0.0, 1.0);
        let into = ((t - 0.25 - wait) / 0.6).clamp(0.0, 1.0);
        Swap {
            lid,
            leaving: leaving.filter(|_| out < 1.0).map(|i| (i, out * out)),
            arriving: (1.0 - into).powi(3),
            eject: t < 0.4,
            done: t > 1.2 + wait,
        }
    }

    pub(crate) fn swap_done(&self) -> bool {
        self.swap().done
    }

    /// Prints the front of the player once: brushed metal, the groove around
    /// the door, the names of the keys, and the maker's line along the foot.
    fn paint_walkman_face(&self) {
        if self.walkman_face.borrow().is_some() {
            return;
        }
        let (pw, ph) = (W * PPU, H * PPU);
        let rt = render_target_ex(pw as u32, ph as u32, RenderTargetParams { sample_count: CANVAS_SAMPLES, depth: false });
        let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, pw, ph));
        cam.render_target = Some(rt.clone());
        set_camera(&cam);
        clear_background(SILVER);
        let px = |p: Vec2| vec2((p.x + W / 2.0) * PPU, (H / 2.0 - p.y) * PPU);
        let f = &self.fonts;

        // Brushed: fine horizontal streaks of light and shade.
        let (mut y, mut k) = (0.0, 0);
        while y < ph {
            let light = if k % 2 == 0 { 0.035 } else { 0.0 } + if k % 5 == 0 { 0.03 } else { 0.0 };
            draw_rectangle(0.0, y, pw, 1.5, Color::new(1.0, 1.0, 1.0, light));
            if k % 7 == 3 {
                draw_rectangle(0.0, y + 1.5, pw, 1.0, Color::new(0.0, 0.0, 0.0, 0.05));
            }
            y += 3.0;
            k += 1;
        }
        // The edges catch the light at the top and fall into shade at the foot.
        draw_rectangle(0.0, 0.0, pw, 5.0, Color::new(1.0, 1.0, 1.0, 0.45));
        draw_rectangle(0.0, ph - 6.0, pw, 6.0, Color::new(0.0, 0.0, 0.0, 0.3));

        // A dark groove around the door, lit on its outer lip.
        let tl = px(vec2(-WELL.x / 2.0, WELL_Y + WELL.y / 2.0));
        let well = Rect::new(tl.x, tl.y, WELL.x * PPU, WELL.y * PPU);
        let grow = |r: Rect, by: f32| Rect::new(r.x - by, r.y - by, r.w + 2.0 * by, r.h + 2.0 * by);
        gfx::round_rect_lines(grow(well, 4.0), 0.1 * PPU + 4.0, 8.0, Color::new(0.0, 0.0, 0.0, 0.6));
        gfx::round_rect_lines(grow(well, 10.0), 0.1 * PPU + 10.0, 2.0, Color::new(1.0, 1.0, 1.0, 0.4));

        // Key names over the keys, along the top edge.
        for (x, _, name) in KEYS {
            let c = px(vec2(x, 0.0)).x;
            f.draw(name, c - f.width(name, 12.0, true) / 2.0, tl.y - 16.0, 12.0, PRINT, true);
        }
        let jack = px(vec2(JACK_X, 0.0)).x;
        f.draw("PHONES", jack - f.width("PHONES", 12.0, true) / 2.0, tl.y - 16.0, 12.0, PRINT, true);

        // The foot: name, a rule and the tape types it takes.
        let foot = well.bottom() + 12.0;
        let x = px(vec2(-W / 2.0 + 0.3, 0.0)).x;
        f.draw("TAPEDECK", x, foot + 62.0, 46.0, PRINT, true);
        let name_w = f.width("TAPEDECK", 46.0, true);
        f.draw("STEREO CASSETTE PLAYER", x + name_w + 22.0, foot + 44.0, 15.0, PRINT, true);
        f.draw("AUTO STOP  ·  NORMAL / CrO2 / METAL", x + name_w + 22.0, foot + 64.0, 12.0, Color { a: 0.75, ..PRINT }, false);
        draw_rectangle(x, foot + 84.0, px(vec2(LED.x - 0.2, 0.0)).x - x, 2.0, Color { a: 0.6, ..PRINT });

        // The light's bezel, and its name.
        let led = px(LED);
        draw_circle(led.x, led.y, 18.0, Color::new(0.0, 0.0, 0.0, 0.55));
        gfx::ring(led.x, led.y, 18.0, 2.0, Color::new(1.0, 1.0, 1.0, 0.5));
        f.draw("PLAY", led.x - f.width("PLAY", 11.0, true) / 2.0, led.y + 40.0, 11.0, PRINT, true);

        // VOL, down the right edge by the wheel.
        let side = px(vec2(W / 2.0 - 0.075, WHEEL.y + 0.3));
        for (k, ch) in ["V", "O", "L"].into_iter().enumerate() {
            f.draw(ch, side.x - f.width(ch, 11.0, true) / 2.0, side.y + k as f32 * 13.0, 11.0, PRINT, true);
        }
        gfx::filter_tape_texture(&rt.texture);
        *self.walkman_face.borrow_mut() = Some(rt);
    }

    /// The player, floating at `center` (window pixels) `width` pixels wide,
    /// `lift` pixels above it, coming in as `enter` goes from 0 to 1.
    pub(crate) fn draw_walkman(&self, center: Vec2, width: f32, lift: f32, enter: f32) {
        self.paint_walkman_face();
        if self.current.is_some() {
            self.paint_reel_window();
        }
        let (sw, sh) = (screen_width(), screen_height());
        // The rail's perspective, over the whole window: at depth 0 one
        // world unit is 100 pixels, centered on the window.
        let fovy = 2.0 * ((sh / 200.0) / PERSPECTIVE).atan();
        let proj = Mat4::perspective_rh_gl(fovy, sw / sh, 0.1, 200.0);
        let view = Mat4::look_at_rh(vec3(0.0, 0.0, PERSPECTIVE), Vec3::ZERO, Vec3::Y);
        let cam = StageCam {
            matrix: proj * view,
            viewport: (0, 0, sw as i32, sh as i32),
            pass: self.canvas.as_ref().map(|c| c.render_pass.clone()),
        };
        set_camera(&cam);

        let t = get_time() as f32;
        let c = center - vec2(0.0, lift);
        // It comes up from below, turning to face the viewer as it settles.
        let rise = (1.0 - enter) * 1.6;
        let pos = vec3((c.x - sw / 2.0) / 100.0, (sh / 2.0 - c.y) / 100.0 - rise, 0.0);
        // Away from the middle of the window the camera sees it from the
        // side; turn it to face the camera so it keeps its shape.
        let face_x = (-pos.x / PERSPECTIVE).atan();
        let face_y = (pos.y / PERSPECTIVE).atan();
        let yaw = face_x + 0.2 * (t * 0.42).sin() + (1.0 - enter) * 0.9;
        // Tipped towards the viewer, so the keys on top show.
        let pitch = face_y + 0.3 + 0.04 * (t * 0.61 + 1.0).sin();
        let roll = 0.02 * (t * 0.33 + 2.0).sin();
        let body = Mat4::from_translation(pos)
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_rotation_x(pitch)
            * Mat4::from_rotation_z(roll)
            * Mat4::from_scale(Vec3::splat(width / (W * 100.0)));
        let swap = self.swap();
        // The door hinges along the bottom edge of the compartment.
        let hinge = vec3(0.0, WELL_Y - WELL.y / 2.0, D / 2.0);
        let lid = body * Mat4::from_translation(hinge) * Mat4::from_rotation_x(LID_OPEN * swap.lid) * Mat4::from_translation(-hinge);

        let mut b = Builder::default();
        self.build_body(&mut b, &body, swap.eject);
        build_lid(&mut b, &lid);
        b.flush(None);
        // The printed front, with a hole for the door.
        let outer = rounded(W, H, BODY_R, Vec2::ZERO);
        let opening = rounded(WELL.x, WELL.y, 0.1, vec2(0.0, WELL_Y));
        b.ring(&body, &outer, &opening, D / 2.0, 1.0, WHITE, true);
        b.flush(self.walkman_face.borrow().as_ref().map(|rt| rt.texture.clone()));

        // Tapes ride in the door: seated, or slid up and out of it.
        let seat = |k: f32| lid * Mat4::from_translation(vec3(0.0, WELL_Y + 7.0 * k, TAPE_Z + 0.08 * (k * 8.0).min(1.0)));
        let mut tapes: Vec<(usize, Mat4, bool)> = Vec::new();
        if let Some((i, k)) = swap.leaving {
            tapes.push((i, seat(k), false));
        }
        if let Some(i) = self.current {
            tapes.push((i, seat(swap.arriving), true));
        }
        let lay = self.layout();
        for pass in [Pass::Solid, Pass::Edge, Pass::Face] {
            for (i, m, _) in &tapes {
                self.draw_tape(&lay, *i, m, 1.0, false, pass);
            }
        }
        for (_, m, live) in &tapes {
            if *live {
                self.draw_reel_window(m, 1.0);
            }
        }
        for (i, m, _) in &tapes {
            self.draw_tape(&lay, *i, m, 1.0, false, Pass::Clear);
        }

        // Last, what light passes through or comes out of: the door's glass
        // and the play light.
        build_glass(&mut b, &lid);
        let playing = self.audio.is_playing();
        let light = if playing { 0.45 + 0.55 * self.level } else { 0.18 };
        let led = Color::new(self.accent.r * light, self.accent.g * light, self.accent.b * light, 1.0);
        let z = D / 2.0 + 0.004;
        let mid = b.glow(&body, LED.extend(z), Color::new(led.r + 0.3 * light, led.g + 0.3 * light, led.b + 0.3 * light, 1.0));
        let first = b.v.len() as u16;
        for k in 0..16 {
            let a = k as f32 / 16.0 * TAU;
            b.glow(&body, (LED + vec2(a.cos(), a.sin()) * 0.05).extend(z), led);
        }
        for k in 0..16u16 {
            b.i.extend([mid, first + k, first + (k + 1) % 16]);
        }
        b.flush(None);
        set_camera(&self.ui_camera());
    }

    /// The body, its compartment and spindles, the keys, the volume wheel
    /// and the headphone socket.
    fn build_body(&self, b: &mut Builder, m: &Mat4, eject: bool) {
        let outline = rounded(W, H, BODY_R, Vec2::ZERO);
        b.walls(m, &outline, -D / 2.0, D / 2.0, SIDE, false);
        b.cap(m, &outline, -D / 2.0, -1.0, SIDE);

        let well = rounded(WELL.x, WELL.y, 0.1, vec2(0.0, WELL_Y));
        b.walls(m, &well, FLOOR_Z, D / 2.0, PIT, true);
        b.cap(m, &well, FLOOR_Z, 1.0, PIT);
        // Spindles turning with the reels; seen while the door is open.
        for (x, angle) in [(-SPINDLE_X, self.reels.0), (SPINDLE_X, self.reels.1)] {
            let sm = *m * Mat4::from_translation(vec3(x, SPINDLE_Y, FLOOR_Z)) * Mat4::from_rotation_z(-angle);
            b.cylinder(&sm, 0.13, 0.0, 0.02, 20, GRAPHITE, false);
            b.cylinder(&sm, 0.07, 0.0, 0.22, 6, Color::new(0.86, 0.86, 0.84, 1.0), true);
        }

        // Keys stand up from the top; play stays down while the tape runs.
        let now = get_time();
        let playing = self.audio.is_playing();
        for (x, key, _) in KEYS {
            let latched = (key == 1 && playing) || (key == 3 && eject);
            let tapped = now - self.pressed[key] < 0.12;
            let up = if latched { 0.035 } else if tapped { 0.05 } else { 0.1 };
            let color = match key {
                1 => Color { a: 1.0, ..self.accent },
                3 => Color::new(0.22, 0.23, 0.25, 1.0),
                _ => scaled(SILVER, 0.85),
            };
            b.cuboid(m, vec3(x, H / 2.0 + up / 2.0 - 0.01, 0.04), vec3(0.36, up + 0.02, 0.42), color);
        }

        // The volume wheel stands out of the right side; a notch shows its turn.
        let wm = *m * Mat4::from_translation(vec3(WHEEL.x, WHEEL.y, -0.15)) * Mat4::from_rotation_z(-self.volume * 1.5 * PI);
        b.cylinder(&wm, WHEEL_R, 0.0, 0.3, 32, GRAPHITE, true);
        let notch = |r: f32, s: f32| vec3(r, s * 0.018, 0.302);
        let a = b.vert(&wm, notch(0.14, -1.0), Vec3::Z, SILVER, Vec2::ZERO);
        let bb = b.vert(&wm, notch(WHEEL_R - 0.03, -1.0), Vec3::Z, SILVER, Vec2::ZERO);
        let c = b.vert(&wm, notch(WHEEL_R - 0.03, 1.0), Vec3::Z, SILVER, Vec2::ZERO);
        let d = b.vert(&wm, notch(0.14, 1.0), Vec3::Z, SILVER, Vec2::ZERO);
        b.quad(a, bb, c, d);

        // Headphone socket on top: a metal collar around a dark hole.
        let jm = *m * Mat4::from_translation(vec3(JACK_X, H / 2.0, 0.04)) * Mat4::from_rotation_x(-FRAC_PI_2);
        b.cylinder(&jm, 0.12, -0.02, 0.025, 20, SILVER, false);
        b.cylinder(&jm, 0.065, -0.02, 0.028, 20, PIT, false);
    }
}

/// The door's frame; its glass is drawn after the tapes behind it.
fn build_lid(b: &mut Builder, lid: &Mat4) {
    let outer = rounded(WELL.x - 0.02, WELL.y - 0.02, 0.09, vec2(0.0, WELL_Y));
    let inner = rounded(WELL.x - 2.0 * LID_FRAME, WELL.y - 2.0 * LID_FRAME, 0.05, vec2(0.0, WELL_Y));
    b.ring(lid, &outer, &inner, D / 2.0, 1.0, GRAPHITE, false);
    b.ring(lid, &outer, &inner, D / 2.0 - LID_T, -1.0, GRAPHITE, false);
    b.walls(lid, &outer, D / 2.0 - LID_T, D / 2.0, GRAPHITE, false);
    b.walls(lid, &inner, D / 2.0 - LID_T, D / 2.0, scaled(GRAPHITE, 0.7), true);
}

/// The door's clear window: a faint tint and two diagonal glints.
fn build_glass(b: &mut Builder, lid: &Mat4) {
    let inner = rounded(WELL.x - 2.0 * LID_FRAME, WELL.y - 2.0 * LID_FRAME, 0.05, vec2(0.0, WELL_Y));
    let z = D / 2.0 - 0.012;
    b.cap(lid, &inner, z, 1.0, Color::new(0.75, 0.8, 0.85, 0.1));
    let (hw, hh) = ((WELL.x - 2.0 * LID_FRAME) / 2.0, (WELL.y - 2.0 * LID_FRAME) / 2.0);
    for (x0, w, a) in [(-0.9, 0.35, 0.09), (-0.4, 0.12, 0.07)] {
        let p = |x: f32, y: f32| vec3(x, WELL_Y + y, z + 0.002);
        let c = Color::new(1.0, 1.0, 1.0, a);
        let lean = 0.5;
        let v0 = b.glow(lid, p(x0 + lean, hh), c);
        let v1 = b.glow(lid, p(x0 + lean + w, hh), c);
        let v2 = b.glow(lid, p((x0 + w - lean).max(-hw), -hh), c);
        let v3 = b.glow(lid, p((x0 - lean).max(-hw), -hh), c);
        b.quad(v0, v1, v2, v3);
    }
}
