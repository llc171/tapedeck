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
/// How far above the player's center its door's center is, for its width.
pub(crate) const DOOR_RISE: f32 = WELL_Y / W;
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
const KEYS: [(f32, usize); 4] = [(0.05, 3), (0.5, 1), (0.95, 0), (1.4, 2)];
const JACK_X: f32 = -W / 2.0 + 0.45;
/// Height of the headphone plug's top over the top of the body.
const PLUG_TOP: f32 = 0.46;

/// Pixels per unit of the printed front.
const PPU: f32 = 300.0;

/// Rounding of the body's front and back edges.
const FILLET: f32 = 0.12;
const FILLET_SEG: usize = 4;
/// Steps of the flat faces between their outlines, so the shading can vary across them.
const FACE_STEPS: usize = 6;

/// How finely the builder's rounded shapes are cut: steps around each
/// corner, around a rounded edge, and across a flat face.
#[derive(Clone, Copy)]
struct Detail {
    corner: usize,
    fillet: usize,
    steps: usize,
}

const FULL: Detail = Detail { corner: 10, fillet: FILLET_SEG, steps: FACE_STEPS };
/// For small parts, where finer steps would not show: the keys.
const SMALL: Detail = Detail { corner: 3, fillet: 2, steps: 2 };

/// Base colors. The metal is lit by what it reflects (see `environment`).
const SILVER: Color = Color::new(0.82, 0.83, 0.85, 1.0);
const GRAPHITE: Color = Color::new(0.1, 0.105, 0.115, 1.0);
const PIT: Color = Color::new(0.035, 0.035, 0.04, 1.0);
const PRINT: Color = Color::new(0.1, 0.11, 0.13, 1.0);

/// How a surface takes the light: how much it mirrors its surroundings like
/// metal, and how glossy it is otherwise.
#[derive(Clone, Copy)]
struct Surface {
    metal: f32,
    gloss: f32,
}

const METAL: Surface = Surface { metal: 0.85, gloss: 0.4 };
const PLASTIC: Surface = Surface { metal: 0.0, gloss: 0.5 };
const MATTE: Surface = Surface { metal: 0.0, gloss: 0.06 };

const EYE: Vec3 = vec3(0.0, 0.0, PERSPECTIVE);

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
/// so any two can be joined into a band.
fn rounded(w: f32, h: f32, r: f32, at: Vec2) -> Vec<(Vec2, Vec2)> {
    rounded_n(w, h, r, at, 10)
}

/// `rounded` with `seg` steps around each corner.
fn rounded_n(w: f32, h: f32, r: f32, at: Vec2, seg: usize) -> Vec<(Vec2, Vec2)> {
    let seg = seg.max(1);
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0005);
    let (x, y) = (w / 2.0 - r, h / 2.0 - r);
    let corners = [(vec2(x, y), 0.0), (vec2(-x, y), FRAC_PI_2), (vec2(-x, -y), PI), (vec2(x, -y), 1.5 * PI)];
    let mut out = Vec::with_capacity(4 * (seg + 1));
    for (c, start) in corners {
        for k in 0..=seg {
            let a = start + FRAC_PI_2 * k as f32 / seg as f32;
            let n = vec2(a.cos(), a.sin());
            out.push((at + c + n * r, n));
        }
    }
    out
}

/// What the player reflects, by direction: a soft box in front and a little
/// below (what the front shows), a bright sky above (the top), a narrow
/// strip light on the right that runs along the rounded edges, and a dark floor.
fn environment(r: Vec3) -> f32 {
    let front = vec3(-0.25, -0.35, 0.9).normalize();
    let softbox = (-(1.0 - r.dot(front)) * 7.0).exp();
    let sky = smooth((r.y + 0.1) / 0.8);
    let strip = (-(r.x - 0.62).powi(2) / 0.008).exp() * smooth((r.y + 0.4) / 0.8);
    0.1 + 0.8 * sky + 1.3 * softbox + 0.6 * strip
}

/// Color of a point `p` facing `n` (both in world space) for a surface of
/// color `c`: the light it reflects, a key light from the upper left, light
/// from above, and at grazing angles a little of the cover's glow behind.
fn shade(p: Vec3, n: Vec3, c: Color, s: Surface, accent: Color) -> [u8; 4] {
    let v = (EYE - p).normalize_or_zero();
    let facing = n.dot(v);
    let r = n * 2.0 * facing - v;
    let env = environment(r);
    let fresnel = (1.0 - facing.clamp(0.0, 1.0)).powi(5);
    let diffuse = n.dot(vec3(-0.35, 0.75, 0.55).normalize()).max(0.0);
    let hemi = 0.55 + 0.45 * n.y;
    let k = (0.22 * hemi + 0.62 * diffuse) * (1.0 - s.metal) + env * s.metal;
    let spec = s.gloss * (1.0 - s.metal) * env * (0.12 + 0.88 * fresnel);
    let bounce = 0.18 * fresnel + 0.1 * (-n.y).max(0.0);
    let ch = |x: f32, a: f32| ((x * k + spec + a * bounce).clamp(0.0, 1.0) * 255.0) as u8;
    [ch(c.r, accent.r), ch(c.g, accent.g), ch(c.b, accent.b), (c.a * 255.0) as u8]
}

fn scaled(c: Color, k: f32) -> Color {
    Color::new(c.r * k, c.g * k, c.b * k, c.a)
}

fn lerp_outline(a: &[(Vec2, Vec2)], b: &[(Vec2, Vec2)], t: f32) -> Vec<(Vec2, Vec2)> {
    a.iter().zip(b).map(|(&(p, n), &(q, _))| (p.lerp(q, t), n)).collect()
}

/// What one draw call can take (macroquad clamps a mesh beyond its batch
/// size, set in `window_conf`), with room left for the small shapes added
/// without a check.
const BATCH_VERTICES: usize = 9000;
const BATCH_INDICES: usize = 28_000;

/// Collects shaded triangles to draw as one mesh, drawing what it has
/// whenever the next shape would not fit in one draw call.
struct Builder {
    v: Vec<Vertex>,
    i: Vec<u16>,
    surface: Surface,
    accent: Color,
    detail: Detail,
}

impl Builder {
    fn new(accent: Color) -> Self {
        Self { v: Vec::new(), i: Vec::new(), surface: MATTE, accent, detail: FULL }
    }

    fn vert(&mut self, m: &Mat4, p: Vec3, n: Vec3, c: Color, uv: Vec2) -> u16 {
        let (p, n) = (m.transform_point3(p), m.transform_vector3(n).normalize_or_zero());
        self.v.push(Vertex { position: p, uv, color: shade(p, n, c, self.surface, self.accent), normal: Vec4::ZERO });
        (self.v.len() - 1) as u16
    }

    /// A vertex that gives off its own light, whatever it faces.
    fn glow(&mut self, m: &Mat4, p: Vec3, c: Color) -> u16 {
        let ch = |x: f32| (x.clamp(0.0, 1.0) * 255.0) as u8;
        self.v.push(Vertex { position: m.transform_point3(p), uv: Vec2::ZERO, color: [ch(c.r), ch(c.g), ch(c.b), ch(c.a)], normal: Vec4::ZERO });
        (self.v.len() - 1) as u16
    }

    /// Makes room for a shape of `vertices` and `indices`.
    fn room(&mut self, vertices: usize, indices: usize) {
        if self.v.len() + vertices > BATCH_VERTICES || self.i.len() + indices > BATCH_INDICES {
            self.flush(None);
        }
    }

    fn quad(&mut self, a: u16, b: u16, c: u16, d: u16) {
        self.i.extend([a, b, c, a, c, d]);
    }

    /// Joins rings of points and normals, all the same length, into a
    /// smooth band. With `uv`, the points are mapped onto the printed front.
    fn band(&mut self, m: &Mat4, rings: &[Vec<(Vec3, Vec3)>], colors: &[Color], uv: bool) {
        let map = |p: Vec3| if uv { vec2((p.x + W / 2.0) / W, (p.y + H / 2.0) / H) } else { Vec2::ZERO };
        let count = rings[0].len() as u16;
        self.room(rings.len() * count as usize, (rings.len() - 1) * count as usize * 6);
        let first = self.v.len() as u16;
        for (ring, &c) in rings.iter().zip(colors) {
            for &(p, n) in ring {
                self.vert(m, p, n, c, map(p));
            }
        }
        for r in 0..rings.len() as u16 - 1 {
            for k in 0..count {
                let next = (k + 1) % count;
                let (a, b) = (first + r * count + k, first + r * count + next);
                let (c, d) = (first + (r + 1) * count + next, first + (r + 1) * count + k);
                self.quad(a, b, c, d);
            }
        }
    }

    /// A rounded slab over a rounded rectangle, from depth `z0` to `z1`, its
    /// front and back edges rounded by `fillet`. Returns the outlines where
    /// the rounding meets the flat back and front, which are left open.
    fn slab(&mut self, m: &Mat4, w: f32, h: f32, r: f32, at: Vec2, z: (f32, f32), fillet: f32, c: Color) -> (Vec<(Vec2, Vec2)>, Vec<(Vec2, Vec2)>) {
        let detail = self.detail;
        let ring = |theta: f32, front: bool| {
            let inset = fillet * (1.0 - theta.cos());
            let depth = if front { z.1 - fillet + fillet * theta.sin() } else { z.0 + fillet - fillet * theta.sin() };
            let nz = if front { theta.sin() } else { -theta.sin() };
            rounded_n(w - 2.0 * inset, h - 2.0 * inset, r - inset, at, detail.corner)
                .into_iter()
                .map(|(p, n)| (p.extend(depth), (n * theta.cos()).extend(nz)))
                .collect::<Vec<_>>()
        };
        let mut rings = Vec::new();
        let n = detail.fillet.max(1);
        for k in (0..=n).rev() {
            rings.push(ring(FRAC_PI_2 * k as f32 / n as f32, false));
        }
        for k in 0..=n {
            rings.push(ring(FRAC_PI_2 * k as f32 / n as f32, true));
        }
        self.band(m, &rings, &vec![c; rings.len()], false);
        let flat = |front: bool| ring(FRAC_PI_2, front).into_iter().map(|(p, _)| (p.truncate(), Vec2::ZERO)).collect();
        (flat(false), flat(true))
    }

    /// A flat face at depth `z`, facing `nz` (±1), between two outlines,
    /// in steps so that its shading can change across it.
    fn face(&mut self, m: &Mat4, outer: &[(Vec2, Vec2)], inner: &[(Vec2, Vec2)], z: f32, nz: f32, c: Color, uv: bool) {
        let steps = self.detail.steps.max(1);
        let rings: Vec<Vec<(Vec3, Vec3)>> = (0..=steps)
            .map(|k| lerp_outline(outer, inner, k as f32 / steps as f32).into_iter().map(|(p, _)| (p.extend(z), vec3(0.0, 0.0, nz))).collect())
            .collect();
        self.band(m, &rings, &vec![c; rings.len()], uv);
    }

    /// A flat face over a whole outline (filled to its middle).
    fn cap(&mut self, m: &Mat4, outline: &[(Vec2, Vec2)], z: f32, nz: f32, c: Color) {
        let center = outline.iter().map(|(p, _)| *p).sum::<Vec2>() / outline.len() as f32;
        let middle: Vec<(Vec2, Vec2)> = outline.iter().map(|&(p, n)| (center + (p - center) * 0.02, n)).collect();
        self.face(m, outline, &middle, z, nz, c, false);
    }

    /// The sides of a prism over `outline`, from depth `z0` (color `c0`) to
    /// `z1` (`c1`), facing out, or in for the walls of a hole.
    fn walls(&mut self, m: &Mat4, outline: &[(Vec2, Vec2)], z0: f32, z1: f32, c0: Color, c1: Color, inward: bool) {
        let s = if inward { -1.0 } else { 1.0 };
        let ring = |z: f32| outline.iter().map(|&(p, n)| (p.extend(z), (n * s).extend(0.0))).collect::<Vec<_>>();
        self.band(m, &[ring(z0), ring(z1)], &[c0, c1], false);
    }

    /// A cylinder along z from `z0` to `z1` with a cap at `z1`. With
    /// `knurl`, every other facet is darker, like the grip of a wheel, so
    /// turning it shows.
    fn cylinder(&mut self, m: &Mat4, r: f32, z0: f32, z1: f32, segs: usize, c: Color, knurl: bool) {
        self.room(5 * segs + 1, 9 * segs);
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

    /// Clear plastic over `outline` at depth `z`: almost invisible face on,
    /// it mirrors the light more at grazing angles and where it catches the
    /// soft box.
    ///
    /// `sweep`, -1..1, follows the player's sway: a band of light slides
    /// across the glass with it, as a window's reflection would.
    fn glass(&mut self, m: &Mat4, outline: &[(Vec2, Vec2)], z: f32, sweep: f32) {
        let center = outline.iter().map(|(p, _)| *p).sum::<Vec2>() / outline.len() as f32;
        let middle: Vec<(Vec2, Vec2)> = outline.iter().map(|&(p, n)| (center + (p - center) * 0.02, n)).collect();
        let count = outline.len() as u16;
        self.room((FACE_STEPS + 1) * count as usize, FACE_STEPS * count as usize * 6);
        let first = self.v.len() as u16;
        let n = m.transform_vector3(Vec3::Z).normalize_or_zero();
        for k in 0..=FACE_STEPS {
            for (local, _) in lerp_outline(outline, &middle, k as f32 / FACE_STEPS as f32) {
                let band = (-((local.x + 0.45 * (local.y - WELL_Y) - 1.3 * sweep) / 0.22).powi(2)).exp();
                let p = m.transform_point3(local.extend(z));
                let v = (EYE - p).normalize_or_zero();
                let facing = n.dot(v);
                let r = n * 2.0 * facing - v;
                let fresnel = (1.0 - facing.clamp(0.0, 1.0)).powi(5);
                let a = (0.035 + 0.1 * (environment(r) - 0.5).max(0.0) + 0.55 * fresnel + 0.09 * band).clamp(0.0, 0.6);
                self.v.push(Vertex { position: p, uv: Vec2::ZERO, color: [235, 240, 245, (a * 255.0) as u8], normal: Vec4::ZERO });
            }
        }
        for r in 0..FACE_STEPS as u16 {
            for k in 0..count {
                let next = (k + 1) % count;
                let (a, b) = (first + r * count + k, first + r * count + next);
                let (c, d) = (first + (r + 1) * count + next, first + (r + 1) * count + k);
                self.quad(a, b, c, d);
            }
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

    /// Prints the front of the player once: brushed metal (left nearly
    /// white; the shading gives it its silver), the groove around the door,
    /// the light's bezel, two screws and the maker's line along the foot.
    fn paint_walkman_face(&self) {
        if self.walkman_face.borrow().is_some() {
            return;
        }
        let (pw, ph) = (W * PPU, H * PPU);
        let px = |p: Vec2| vec2((p.x + W / 2.0) * PPU, (H / 2.0 - p.y) * PPU);
        let f = &self.fonts;
        let tl = px(vec2(-WELL.x / 2.0, WELL_Y + WELL.y / 2.0));
        let well = Rect::new(tl.x, tl.y, WELL.x * PPU, WELL.y * PPU);
        let foot = well.bottom() + 12.0;
        let left = px(vec2(-W / 2.0 + FILLET + 0.2, 0.0)).x;
        let name_w = f.width("TAPEDECK", 46.0, true);

        // Text is laid out first and its glyphs rasterized before anything
        // is drawn, as for the tape faces: the glyph atlas must not change
        // while the target is being painted.
        let mut labels: Vec<(String, f32, f32, f32, Color, bool)> = Vec::new();
        labels.push(("TAPEDECK".into(), left, foot + 64.0, 46.0, PRINT, true));
        labels.push(("STEREO CASSETTE PLAYER".into(), left + name_w + 22.0, foot + 44.0, 15.0, PRINT, true));
        labels.push(("AUTO STOP  ·  NORMAL / CrO2 / METAL".into(), left + name_w + 22.0, foot + 64.0, 13.0, scaled(PRINT, 1.6), true));
        let led = px(LED);
        for (text, _, _, size, _, bold) in &labels {
            f.prepare_text(text, *size as u16, *bold);
        }

        let rt = render_target_ex(pw as u32, ph as u32, RenderTargetParams { sample_count: CANVAS_SAMPLES, depth: false });
        let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, pw, ph));
        cam.render_target = Some(rt.clone());
        set_camera(&cam);
        clear_background(Color::new(0.93, 0.93, 0.93, 1.0));

        // Brushed: fine horizontal streaks of uneven strength.
        let mut seed = 0x9e37_79b9u32;
        let mut y = 0.0;
        while y < ph {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let k = (seed % 1000) as f32 / 1000.0;
            let c = if k > 0.5 { Color::new(1.0, 1.0, 1.0, (k - 0.5) * 0.22) } else { Color::new(0.0, 0.0, 0.0, (0.5 - k) * 0.12) };
            draw_rectangle(0.0, y, pw, 1.0, c);
            y += 1.0 + (seed % 3) as f32;
        }

        // A dark groove around the door, with a lit lip on its outer edge.
        let grow = |r: Rect, by: f32| Rect::new(r.x - by, r.y - by, r.w + 2.0 * by, r.h + 2.0 * by);
        gfx::round_rect_lines(grow(well, 4.0), 0.1 * PPU + 4.0, 8.0, Color::new(0.0, 0.0, 0.0, 0.65));
        gfx::round_rect_lines(grow(well, 9.0), 0.1 * PPU + 9.0, 2.0, Color::new(0.0, 0.0, 0.0, 0.18));
        gfx::round_rect_lines(grow(well, 11.0), 0.1 * PPU + 11.0, 2.0, Color::new(1.0, 1.0, 1.0, 0.6));

        // A colored line under the name, and the light's bezel.
        let rule_end = px(vec2(LED.x - 0.2, 0.0)).x;
        draw_rectangle(left, foot + 82.0, rule_end - left, 4.0, Color::from_rgba(214, 92, 52, 255));
        draw_circle(led.x, led.y, 19.0, Color::new(0.0, 0.0, 0.0, 0.6));
        gfx::ring(led.x, led.y, 19.0, 2.5, Color::new(1.0, 1.0, 1.0, 0.7));
        // Two screws in the foot.
        for x in [-W / 2.0 + FILLET + 0.08, W / 2.0 - FILLET - 0.08] {
            let c = px(vec2(x, -H / 2.0 + FILLET + 0.08));
            draw_circle(c.x, c.y, 11.0, Color::new(0.0, 0.0, 0.0, 0.5));
            draw_circle(c.x, c.y, 9.0, Color::new(0.75, 0.76, 0.78, 1.0));
            draw_circle(c.x - 2.0, c.y - 2.0, 5.0, Color::new(1.0, 1.0, 1.0, 0.4));
            draw_line(c.x - 6.0, c.y, c.x + 6.0, c.y, 2.0, Color::new(0.15, 0.15, 0.17, 1.0));
            draw_line(c.x, c.y - 6.0, c.x, c.y + 6.0, 2.0, Color::new(0.15, 0.15, 0.17, 1.0));
        }
        for (text, x, y, size, color, bold) in &labels {
            f.draw(text, *x, *y, *size, *color, *bold);
        }
        // Leaving the target draws what was queued for it; only then are
        // its smaller versions made from it.
        set_default_camera();
        gfx::filter_tape_texture(&rt.texture);
        *self.walkman_face.borrow_mut() = Some(rt);
    }

    /// The deck key (see `App::press`) of the player's key under `at`, in
    /// window pixels, as the player was last drawn. A key counts from the
    /// back of its top to the foot of its front.
    pub(crate) fn walkman_key_at(&self, at: Vec2) -> Option<usize> {
        let (body, camera) = self.walkman_seen.get()?;
        let (sw, sh) = (screen_width(), screen_height());
        let screen = |p: Vec3| {
            let c = camera * body.transform_point3(p).extend(1.0);
            let n = c.truncate() / c.w.max(1e-4);
            vec2((n.x + 1.0) / 2.0 * sw, (1.0 - n.y) / 2.0 * sh)
        };
        let (half, back, front) = (0.2, 0.04 - 0.23, 0.04 + 0.23);
        let (top, foot) = (H / 2.0 + 0.12, H / 2.0 - 0.03);
        KEYS.iter()
            .find(|(x, _)| {
                let quad = [
                    screen(vec3(x - half, top, back)),
                    screen(vec3(x + half, top, back)),
                    screen(vec3(x + half, foot, front)),
                    screen(vec3(x - half, foot, front)),
                ];
                // Inside when on the same side of every edge.
                let sides = (0..4).map(|k| (quad[(k + 1) % 4] - quad[k]).perp_dot(at - quad[k]));
                let (mut pos, mut neg) = (false, false);
                for s in sides {
                    pos |= s > 0.0;
                    neg |= s < 0.0;
                }
                !(pos && neg)
            })
            .map(|&(_, key)| key)
    }

    /// The body's metal: silver for a grey cover, anodized in the cover's
    /// hue for a colorful one. It follows the accent, so it turns from one
    /// to the other as the tapes are swapped.
    fn walkman_finish(&self) -> Color {
        let (h, s, _) = macroquad::color::rgb_to_hsl(self.accent);
        let k = 0.8 * smooth((s - 0.15) / 0.3);
        let tint = macroquad::color::hsl_to_rgb(h, 0.42, 0.5);
        let mix = |a: f32, b: f32| a + (b - a) * k;
        Color::new(mix(SILVER.r, tint.r), mix(SILVER.g, tint.g), mix(SILVER.b, tint.b), 1.0)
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
        let view = Mat4::look_at_rh(EYE, Vec3::ZERO, Vec3::Y);
        let cam = StageCam {
            matrix: proj * view,
            viewport: (0, 0, sw as i32, sh as i32),
            pass: self.canvas.as_ref().map(|c| c.render_pass.clone()),
        };
        set_camera(&cam);

        let t = get_time() as f32;
        // A touch bigger on the beat.
        let beat = if self.audio.is_playing() { self.beat } else { 0.0 };
        let width = width * (1.0 + 0.012 * beat);
        let sway = (t * 0.42).sin();
        let c = center - vec2(0.0, lift);
        // It comes up from below, turning to face the viewer as it settles.
        let rise = (1.0 - enter) * 1.6;
        let pos = vec3((c.x - sw / 2.0) / 100.0, (sh / 2.0 - c.y) / 100.0 - rise, 0.0);
        // Away from the middle of the window the camera sees it from the
        // side; turn it to face the camera so it keeps its shape.
        let face_x = (-pos.x / PERSPECTIVE).atan();
        let face_y = (pos.y / PERSPECTIVE).atan();
        // On top of that, however far it has been turned by hand.
        let spin = self.walkman_spin;
        let yaw = face_x + 0.2 * sway + (1.0 - enter) * 0.9 + spin.x;
        // Tipped towards the viewer, so the keys on top show.
        let pitch = face_y + 0.3 + 0.04 * (t * 0.61 + 1.0).sin() + spin.y;
        let roll = 0.02 * (t * 0.33 + 2.0).sin();
        let body = Mat4::from_translation(pos)
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_rotation_x(pitch)
            * Mat4::from_rotation_z(roll)
            * Mat4::from_scale(Vec3::splat(width / (W * 100.0)));
        self.walkman_seen.set(Some((body, proj * view)));
        let swap = self.swap();
        // The door hinges along the bottom edge of the compartment.
        let hinge = vec3(0.0, WELL_Y - WELL.y / 2.0, D / 2.0);
        let lid = body * Mat4::from_translation(hinge) * Mat4::from_rotation_x(LID_OPEN * swap.lid) * Mat4::from_translation(-hinge);

        let finish = self.walkman_finish();
        let mut b = Builder::new(self.accent);
        let front = self.build_body(&mut b, &body, swap.eject, finish);
        build_lid(&mut b, &lid);
        build_headphones(&mut b, &body, t, sh);
        b.flush(None);
        // The printed front, with a hole for the door.
        b.surface = METAL;
        let opening = rounded(WELL.x, WELL.y, 0.1, vec2(0.0, WELL_Y));
        b.face(&body, &front, &opening, D / 2.0, 1.0, finish, true);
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
        let glass = rounded(WELL.x - 2.0 * LID_FRAME, WELL.y - 2.0 * LID_FRAME, 0.05, vec2(0.0, WELL_Y));
        b.glass(&lid, &glass, D / 2.0 - 0.012, sway);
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
    /// and the headphone socket. Returns the outline of the flat front,
    /// inside its rounded edge, for the printed face.
    fn build_body(&self, b: &mut Builder, m: &Mat4, eject: bool, finish: Color) -> Vec<(Vec2, Vec2)> {
        b.surface = METAL;
        let (back, front) = b.slab(m, W, H, BODY_R, Vec2::ZERO, (-D / 2.0, D / 2.0), FILLET, scaled(finish, 0.92));
        b.cap(m, &back, -D / 2.0, -1.0, scaled(finish, 0.8));

        // The compartment: dark, darkest at the bottom.
        b.surface = MATTE;
        let well = rounded(WELL.x, WELL.y, 0.1, vec2(0.0, WELL_Y));
        b.walls(m, &well, FLOOR_Z, D / 2.0, scaled(PIT, 0.5), scaled(PIT, 2.2), true);
        b.cap(m, &well, FLOOR_Z, 1.0, scaled(PIT, 0.7));
        // Spindles turning with the reels; seen while the door is open.
        b.surface = PLASTIC;
        for (x, angle) in [(-SPINDLE_X, self.reels.0), (SPINDLE_X, self.reels.1)] {
            let sm = *m * Mat4::from_translation(vec3(x, SPINDLE_Y, FLOOR_Z)) * Mat4::from_rotation_z(-angle);
            b.cylinder(&sm, 0.13, 0.0, 0.02, 20, GRAPHITE, false);
            b.cylinder(&sm, 0.07, 0.0, 0.22, 6, Color::new(0.86, 0.86, 0.84, 1.0), true);
        }

        // Keys stand up from the top; play stays down while the tape runs.
        let now = get_time();
        let playing = self.audio.is_playing();
        for (x, key) in KEYS {
            let latched = (key == 1 && playing) || (key == 3 && eject);
            let tapped = now - self.pressed[key] < 0.12;
            let up = if latched { 0.035 } else if tapped { 0.05 } else { 0.1 };
            let (color, surface) = match key {
                1 => (Color { a: 1.0, ..self.accent }, PLASTIC),
                3 => (Color::new(0.2, 0.21, 0.23, 1.0), PLASTIC),
                _ => (finish, METAL),
            };
            self.build_key(b, m, x, key, up, color, surface);
        }

        // The volume wheel stands out of the right side; a notch shows its turn.
        b.surface = PLASTIC;
        let wm = *m * Mat4::from_translation(vec3(WHEEL.x, WHEEL.y, -0.15)) * Mat4::from_rotation_z(-self.volume * 1.5 * PI);
        b.cylinder(&wm, WHEEL_R, 0.0, 0.3, 28, GRAPHITE, true);
        let notch = |r: f32, s: f32| vec3(r, s * 0.018, 0.302);
        let a = b.vert(&wm, notch(0.14, -1.0), Vec3::Z, SILVER, Vec2::ZERO);
        let bb = b.vert(&wm, notch(WHEEL_R - 0.03, -1.0), Vec3::Z, SILVER, Vec2::ZERO);
        let c = b.vert(&wm, notch(WHEEL_R - 0.03, 1.0), Vec3::Z, SILVER, Vec2::ZERO);
        let d = b.vert(&wm, notch(0.14, 1.0), Vec3::Z, SILVER, Vec2::ZERO);
        b.quad(a, bb, c, d);

        // Headphone socket on top: a metal collar around a dark hole.
        let jm = *m * Mat4::from_translation(vec3(JACK_X, H / 2.0, 0.04)) * Mat4::from_rotation_x(-FRAC_PI_2);
        b.surface = METAL;
        b.cylinder(&jm, 0.12, -0.02, 0.025, 16, SILVER, false);
        b.surface = MATTE;
        b.cylinder(&jm, 0.065, -0.02, 0.028, 16, PIT, false);
        front
    }

    /// A key on top of the body: a rounded cap standing `up` above it, with
    /// its symbol on top.
    #[allow(clippy::too_many_arguments)]
    fn build_key(&self, b: &mut Builder, m: &Mat4, x: f32, key: usize, up: f32, color: Color, surface: Surface) {
        // Turned so the cap's local z runs up out of the top, and its local
        // y towards the back of the player.
        let km = *m * Mat4::from_translation(vec3(x, H / 2.0 - 0.03, 0.04)) * Mat4::from_rotation_x(-FRAC_PI_2);
        let top = up + 0.03;
        b.surface = surface;
        b.detail = SMALL;
        let (_, cap) = b.slab(&km, 0.36, 0.42, 0.05, Vec2::ZERO, (0.0, top), 0.035, color);
        b.cap(&km, &cap, top, 1.0, color);
        b.detail = FULL;
        // The symbol, printed dark on the cap.
        b.surface = MATTE;
        let ink = Color::new(0.06, 0.06, 0.07, 1.0);
        let z = top + 0.002;
        let tri = |b: &mut Builder, p: [Vec2; 3]| {
            let v = p.map(|p| b.vert(&km, p.extend(z), Vec3::Z, ink, Vec2::ZERO));
            b.i.extend(v);
        };
        let s = 0.05;
        match key {
            // Eject: a triangle pointing to the back over a bar.
            3 => {
                tri(b, [vec2(-s, 0.0), vec2(s, 0.0), vec2(0.0, s)]);
                tri(b, [vec2(-s, -0.4 * s), vec2(s, -0.4 * s), vec2(s, -0.7 * s)]);
                tri(b, [vec2(-s, -0.4 * s), vec2(s, -0.7 * s), vec2(-s, -0.7 * s)]);
            }
            1 => tri(b, [vec2(-0.6 * s, -s), vec2(-0.6 * s, s), vec2(s, 0.0)]),
            0 => {
                tri(b, [vec2(0.0, -0.8 * s), vec2(0.0, 0.8 * s), vec2(-s, 0.0)]);
                tri(b, [vec2(s, -0.8 * s), vec2(s, 0.8 * s), vec2(0.0, 0.0)]);
            }
            _ => {
                tri(b, [vec2(0.0, -0.8 * s), vec2(0.0, 0.8 * s), vec2(s, 0.0)]);
                tri(b, [vec2(-s, -0.8 * s), vec2(-s, 0.8 * s), vec2(0.0, 0.0)]);
            }
        }
    }
}

/// The door: a rounded frame around its window. The glass is drawn after
/// the tapes behind it.
fn build_lid(b: &mut Builder, lid: &Mat4) {
    b.surface = PLASTIC;
    let (back, front) = b.slab(lid, WELL.x - 0.02, WELL.y - 0.02, 0.09, vec2(0.0, WELL_Y), (D / 2.0 - LID_T, D / 2.0), 0.025, GRAPHITE);
    let opening = rounded(WELL.x - 2.0 * LID_FRAME, WELL.y - 2.0 * LID_FRAME, 0.05, vec2(0.0, WELL_Y));
    b.face(lid, &front, &opening, D / 2.0, 1.0, GRAPHITE, false);
    b.face(lid, &back, &opening, D / 2.0 - LID_T, -1.0, GRAPHITE, false);
    b.walls(lid, &opening, D / 2.0 - LID_T, D / 2.0, scaled(GRAPHITE, 0.6), GRAPHITE, true);
}

/// Headphones plugged into the socket on top: the plug, and a cable that
/// leaves it straight up, bends over and goes out of the top of the window,
/// where its far end drifts a little. `t` is the time, `sh` the window's height.
fn build_headphones(b: &mut Builder, body: &Mat4, t: f32, sh: f32) {
    // The plug, standing out of the socket (local z is up out of the top).
    let jm = *body * Mat4::from_translation(vec3(JACK_X, H / 2.0, 0.04)) * Mat4::from_rotation_x(-FRAC_PI_2);
    b.surface = METAL;
    b.cylinder(&jm, 0.05, -0.02, 0.09, 20, SILVER, false);
    b.surface = PLASTIC;
    b.cylinder(&jm, 0.085, 0.09, 0.3, 24, GRAPHITE, false);
    b.cylinder(&jm, 0.055, 0.3, PLUG_TOP, 20, GRAPHITE, false);

    // The cable, in the window's space: its near end rides the player, its
    // far end is held above the top of the window.
    let start = jm.transform_point3(vec3(0.0, 0.0, PLUG_TOP - 0.01));
    let up = jm.transform_vector3(Vec3::Z);
    let scale = up.length();
    let up = up / scale;
    let z = 1.0;
    let top = (PERSPECTIVE - z) * (sh / 200.0) / PERSPECTIVE;
    let end = vec3(start.x - 1.4 + 0.3 * (t * 0.37).sin(), top + 0.9, z);
    let (p0, p1, p2, p3) = (start, start + up * 2.2, end + vec3(0.9, -2.6, 0.0), end);
    let at = |u: f32| {
        let v = 1.0 - u;
        p0 * v * v * v + p1 * 3.0 * v * v * u + p2 * 3.0 * v * u * u + p3 * u * u * u
    };
    let along = |u: f32| (p1 - p0) * 3.0 * (1.0 - u) * (1.0 - u) + (p2 - p1) * 6.0 * (1.0 - u) * u + (p3 - p2) * 3.0 * u * u;
    const STEPS: usize = 40;
    const AROUND: usize = 10;
    let r = 0.032 * scale;
    let rings: Vec<Vec<(Vec3, Vec3)>> = (0..=STEPS)
        .map(|k| {
            let u = k as f32 / STEPS as f32;
            let (p, d) = (at(u), along(u).normalize_or_zero());
            let side = d.cross(Vec3::Z).normalize_or_zero();
            let side = if side == Vec3::ZERO { Vec3::X } else { side };
            let other = d.cross(side);
            (0..AROUND)
                .map(|j| {
                    let a = j as f32 / AROUND as f32 * TAU;
                    let n = side * a.cos() + other * a.sin();
                    (p + n * r, n)
                })
                .collect()
        })
        .collect();
    b.surface = PLASTIC;
    b.band(&Mat4::IDENTITY, &rings, &vec![scaled(GRAPHITE, 0.8); rings.len()], false);
}
