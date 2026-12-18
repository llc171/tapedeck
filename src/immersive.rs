//! Immersive mode: the library and the deck step aside for a floating
//! player. The playing tape drifts in 3D over its own cover, its reels
//! turning, with the track, a lyric line, the progress and three keys below.
//! F10 or the FOCUS switch opens it; Esc goes back to the library.

use super::*;

/// Room around the player's contents, inside its card.
const PAD: f32 = 40.0;
const TITLE: f32 = 34.0;
const TITLE_LINE: f32 = 42.0;
/// Space between the tape and the text under it, where its shadow falls.
const TAPE_GAP: f32 = 40.0;
/// Seconds the floating tape takes to come in.
const ENTER_TIME: f64 = 0.9;
/// Seconds without input before the pointer and the hints go away.
const IDLE: f64 = 2.5;

/// Where the floating player's parts go in the current window.
struct Player {
    card: Rect,
    /// Center of the tape at rest, in window pixels.
    tape: Vec2,
    tape_w: f32,
    /// The track title, wrapped to the card.
    title: Vec<String>,
    /// Baseline of the line above the title.
    head_y: f32,
    /// Baseline of the artist and album line.
    by_y: f32,
    /// Current and next lyric line, when the track has timed lyrics.
    lyric: Option<Rect>,
    progress: Rect,
    /// Previous track, play / pause, next track.
    keys: [Rect; 3],
    /// Baseline of the format line.
    signal_y: f32,
    /// The way back to the library, top left.
    exit: Rect,
}

impl Player {
    fn tape_rect(&self) -> Rect {
        let h = self.tape_w * TAPE.y / TAPE.x;
        Rect::new(self.tape.x - self.tape_w / 2.0, self.tape.y - h / 2.0, self.tape_w, h)
    }

    fn seek_bar(&self) -> Rect {
        Rect::new(self.progress.x, self.progress.y - 6.0, self.progress.w, 15.0)
    }
}

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

impl App {
    pub(crate) fn set_immersive(&mut self, on: bool) {
        if on == self.immersive {
            return;
        }
        self.immersive = on;
        self.immersive_at = get_time();
        self.immersive_tape = None;
        // Whatever was half done in the library is put down.
        self.flipped = None;
        self.card_cursor = None;
        self.grid_card = None;
        self.show_help = false;
        self.renaming = None;
        self.drag = None;
        self.ruler_drag = false;
        self.knob_drag = None;
        self.seek_drag = None;
        if on && !self.query.is_empty() {
            // A search would leave the playing tape dimmed.
            self.query.clear();
            self.refresh_matches();
        }
        if !on {
            self.set_pointer(true);
        }
        self.dirty_state = true;
    }

    pub(crate) fn set_pointer(&mut self, visible: bool) {
        if self.pointer_hidden == visible {
            self.pointer_hidden = !visible;
            show_mouse(visible);
        }
    }

    /// How present the hints and the way out are: they fade once the
    /// mouse and keyboard have been left alone for a moment.
    fn chrome(&self) -> f32 {
        1.0 - ((get_time() - self.active_at - IDLE) as f32).clamp(0.0, 1.0)
    }

    fn player(&self) -> Player {
        let (sw, sh) = (screen_width(), screen_height());
        let f = &self.fonts;
        let synced = matches!(self.lyrics, Some(Lyrics::Synced(_)));
        let lyric_h = if synced { 64.0 } else { 0.0 };
        // Under the title: artist and album, lyrics, progress and times,
        // the keys, the format line.
        let head = 24.0;
        let below = 32.0 + lyric_h + 44.0 + 64.0 + 24.0;
        let aspect = TAPE.y / TAPE.x;
        // Size the tape for a two-line title so it does not jump between tracks.
        let room_h = sh - 2.0 * SP_L - 1.5 * PAD - TAPE_GAP - (head + 2.0 * TITLE_LINE + below);
        let tape_w = (sw * 0.5).min(room_h / aspect).min(620.0).min(sw - 2.0 * SP_L - 2.0 * PAD).max(120.0);
        let card_w = (tape_w + 2.0 * PAD).max(460.0).min(sw - 2.0 * SP_L);
        let inner_w = card_w - 2.0 * PAD;
        let title = match self.current.and_then(|i| self.albums[i].tracks.get(self.track)) {
            Some(t) => f.wrap(&t.title, TITLE, true, inner_w, 2),
            None => vec!["NO TAPE IN THE DECK".into()],
        };
        let tape_h = tape_w * aspect;
        let card_h = PAD + tape_h + TAPE_GAP + head + title.len() as f32 * TITLE_LINE + below + PAD * 0.5;
        let card = Rect::new((sw - card_w) / 2.0, ((sh - card_h) / 2.0).max(SP_S), card_w, card_h);
        let x = card.x + PAD;
        let mut y = card.y + PAD + tape_h + TAPE_GAP;
        let head_y = y + 11.0;
        y += head + title.len() as f32 * TITLE_LINE;
        let by_y = y + 22.0;
        y += 32.0;
        let lyric = synced.then(|| Rect::new(x, y, inner_w, lyric_h));
        y += lyric_h;
        let progress = Rect::new(x, y + 10.0, inner_w, 3.0);
        y += 44.0;
        let c = vec2(card.center().x, y + 30.0);
        let keys = [
            Rect::new(c.x - 76.0 - 20.0, c.y - 20.0, 40.0, 40.0),
            Rect::new(c.x - 28.0, c.y - 28.0, 56.0, 56.0),
            Rect::new(c.x + 76.0 - 20.0, c.y - 20.0, 40.0, 40.0),
        ];
        y += 64.0;
        let exit_w = f.width("ESC  LIBRARY", 10.0, true) + 16.0;
        Player {
            card,
            tape: vec2(card.center().x, card.y + PAD + tape_h / 2.0),
            tape_w,
            title,
            head_y,
            by_y,
            lyric,
            progress,
            keys,
            signal_y: y + 12.0,
            exit: Rect::new(SP_L, SP_L, exit_w, 22.0),
        }
    }

    /* ---------- Input ---------- */

    pub(crate) fn input_immersive(&mut self) {
        let p = self.player();
        let mouse: Vec2 = mouse_position().into();
        let (wx, wy) = mouse_wheel();
        let wheel = if wy != 0.0 { wy } else { wx };

        // A new tape in the deck floats in again.
        let shown = self.current.map(|i| self.tapes[i].id);
        if shown != self.immersive_tape {
            self.immersive_tape = shown;
            self.immersive_at = get_time();
        }
        if let Some(i) = self.current {
            self.set_backdrop(i);
        }
        let idle = get_time() - self.active_at > IDLE;
        self.set_pointer(!idle || self.seek_drag.is_some());

        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::F10) {
            self.set_immersive(false);
            while get_char_pressed().is_some() {}
            return;
        }
        if is_key_pressed(KeyCode::F11) {
            self.fullscreen = !self.fullscreen;
            set_fullscreen(self.fullscreen);
            self.save();
        }
        if is_key_pressed(KeyCode::F5) {
            self.start_rescan();
        }
        if is_key_pressed(KeyCode::Space) {
            self.press(1);
        }
        if is_key_pressed(KeyCode::Comma) {
            self.press(0);
        }
        if is_key_pressed(KeyCode::Period) {
            self.press(2);
        }
        // With no rail to move along, the arrows work the tape in the deck:
        // up and down change track, the sides seek.
        let (up, down) = (self.repeat(KeyCode::Up), self.repeat(KeyCode::Down));
        if up != down {
            self.step_track(if down { 1 } else { -1 });
        }
        let back = self.repeat(KeyCode::Left) | self.repeat(KeyCode::LeftBracket);
        let ahead = self.repeat(KeyCode::Right) | self.repeat(KeyCode::RightBracket);
        if back != ahead {
            let step = self.settings.seek_step();
            self.seek_by(if ahead { step } else { -step });
        }
        let louder = self.repeat(KeyCode::Equal) | self.repeat(KeyCode::KpAdd);
        let quieter = self.repeat(KeyCode::Minus) | self.repeat(KeyCode::KpSubtract);
        if louder != quieter {
            self.set_volume(self.volume + if louder { 0.05 } else { -0.05 });
            self.dirty_state = true;
        }
        // The wheel turns the volume anywhere.
        if wheel != 0.0 {
            self.set_volume(self.volume + wheel.signum() * 0.05);
            self.dirty_state = true;
        }
        // Typing would start a search in the library; here it does nothing.
        while get_char_pressed().is_some() {}

        if is_mouse_button_pressed(MouseButton::Left) {
            if p.exit.contains(mouse) {
                self.set_immersive(false);
                return;
            } else if p.seek_bar().contains(mouse) && self.duration().is_some() {
                self.seek_drag = Some(0.0);
            } else if let Some(k) = p.keys.iter().position(|r| r.center().distance(mouse) <= r.w / 2.0) {
                self.press(k);
            } else if p.tape_rect().contains(mouse) {
                self.press(1);
            }
        }
        if self.seek_drag.is_some() {
            let f = ((mouse.x - p.progress.x) / p.progress.w).clamp(0.0, 1.0);
            self.seek_drag = Some(f);
            if is_mouse_button_released(MouseButton::Left) {
                if let Some(d) = self.duration() {
                    let now = self.audio.position().as_secs_f32() / d.as_secs_f32().max(0.001);
                    self.reel_rush = if f >= now { 1.0 } else { -1.0 };
                    self.audio.seek(d.mul_f32(f));
                }
                self.seek_drag = None;
            }
        }
    }

    /* ---------- Drawing ---------- */

    pub(crate) fn draw_immersive(&self) {
        let p = self.player();
        let (sw, sh) = (screen_width(), screen_height());
        let f = &self.fonts;
        let now = get_time();
        let enter = ease(((now - self.immersive_at) / ENTER_TIME) as f32);
        let chrome = self.chrome();

        // Darken the top and bottom of the cover so the card stands out.
        let shade = |x: f32, y: f32, a: u8| Vertex { position: vec3(x, y, 0.0), uv: Vec2::ZERO, color: [0, 0, 0, a], normal: Vec4::ZERO };
        for (y0, y1, a0, a1) in [(0.0, sh * 0.35, 150, 0), (sh * 0.55, sh, 0, 210)] {
            let vertices = vec![shade(0.0, y0, a0), shade(sw, y0, a0), shade(sw, y1, a1), shade(0.0, y1, a1)];
            draw_mesh(&Mesh { vertices, indices: vec![0, 1, 2, 0, 2, 3], texture: None });
        }
        if self.current.is_some() {
            // The tape lights the air around it in its cover's color.
            self.radial_glow(p.tape, p.tape_w * 1.15, 0.3 * enter);
        }

        round_rect(p.card, R_PANEL, Color::new(0.02, 0.02, 0.025, 0.55));
        round_rect_lines(p.card, R_PANEL, 1.5, Color::new(1.0, 1.0, 1.0, 0.16));

        if let Some(i) = self.current {
            let t = now as f32;
            // Bobbing gently, in pixels above its resting height.
            let lift = 6.0 + 6.0 * (t * 0.9).sin();
            let tape_h = p.tape_w * TAPE.y / TAPE.x;
            // A soft shadow on the card that tightens as the tape comes down.
            let spread = 1.0 - lift / 40.0;
            let shadow_y = p.tape.y + tape_h / 2.0 + TAPE_GAP * 0.45;
            for (k, a) in [(1.0, 0.10), (0.78, 0.12), (0.56, 0.16)] {
                let rx = p.tape_w * 0.46 * k * spread;
                draw_ellipse(p.tape.x, shadow_y, rx, 7.0 * k, 0.0, Color::new(0.0, 0.0, 0.0, a * enter));
            }
            self.draw_floating_tape(&p, i, lift, enter);
        }

        // What is playing, centered under the tape.
        let cx = p.card.center().x;
        let inner_w = p.card.w - 2.0 * PAD;
        let centered = |text: &str, y: f32, size: f32, color: Color, bold: bool| {
            let text = f.fit(text, size, bold, inner_w);
            f.draw(&text, cx - f.width(&text, size, bold) / 2.0, y, size, color, bold);
        };
        let head = match self.current {
            Some(i) => {
                let state = if self.audio.is_playing() { "NOW PLAYING" } else { "PAUSED" };
                format!("{state}  ·  A{:02} / {:02}", self.track + 1, self.albums[i].tracks.len())
            }
            None => "PRESS SPACE TO PLAY THE TAPE IN FRONT, OR ESC TO CHOOSE ONE".into(),
        };
        centered(&head, p.head_y, 11.0, DIM, false);
        for (k, line) in p.title.iter().enumerate() {
            centered(line, p.head_y + 13.0 + TITLE + k as f32 * TITLE_LINE, TITLE, INK, true);
        }
        if let Some(i) = self.current {
            let a = &self.albums[i];
            let by = [a.artist.as_str(), a.album.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ");
            centered(&by.to_uppercase(), p.by_y, 14.0, self.accent, false);
        }
        if let Some(r) = p.lyric {
            self.draw_immersive_lyric(r);
        }
        self.draw_immersive_progress(&p);
        self.draw_immersive_keys(&p);
        let (signal, color) = self.signal();
        centered(&signal, p.signal_y, 10.0, color, false);
        if let Some(next) = self.up_next() {
            let text = f.fit(&format!("UP NEXT  {next}"), 11.0, false, sw - 2.0 * SP_L);
            let w = f.width(&text, 11.0, false);
            f.draw(&text, (sw - w) / 2.0, (p.card.bottom() + 28.0).min(sh - 40.0), 11.0, Color { a: 0.4 + 0.6 * chrome, ..DIM }, false);
        }

        // The way back and the keys, out of the way once nothing is touched.
        if chrome > 0.0 {
            let mouse: Vec2 = mouse_position().into();
            let hot = p.exit.contains(mouse);
            round_rect(p.exit, R_CHIP, Color::new(0.0, 0.0, 0.0, 0.45 * chrome));
            round_rect_lines(p.exit, R_CHIP, 1.0, Color::new(1.0, 1.0, 1.0, if hot { 0.8 } else { 0.35 } * chrome));
            let label = if hot { INK } else { DIM };
            f.draw("ESC  LIBRARY", p.exit.x + 8.0, p.exit.y + 15.0, 10.0, Color { a: chrome, ..label }, true);
            let hint = "SPACE  PLAY / PAUSE     ← →  SEEK     ↑ ↓  TRACK     WHEEL  VOLUME     F11  FULLSCREEN";
            let hint = f.fit(hint, 11.0, false, sw - 2.0 * SP_L);
            let w = f.width(&hint, 11.0, false);
            f.draw(&hint, (sw - w) / 2.0, sh - SP_L, 11.0, Color { a: 0.8 * chrome, ..DIM }, false);
        }
    }

    /// The playing tape in 3D, drifting over the card.
    fn draw_floating_tape(&self, p: &Player, i: usize, lift: f32, enter: f32) {
        self.paint_reel_window();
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
        let center = p.tape - vec2(0.0, lift);
        // It comes up from below, turning to face the viewer as it settles.
        let rise = (1.0 - enter) * 1.4;
        let pos = vec3((center.x - sw / 2.0) / 100.0, (sh / 2.0 - center.y) / 100.0 - rise, 0.0);
        let scale = p.tape_w / (TAPE.x * 100.0);
        let yaw = 0.24 * (t * 0.42).sin() + (1.0 - enter) * 0.9;
        let pitch = -0.08 + 0.05 * (t * 0.61 + 1.0).sin();
        let roll = 0.025 * (t * 0.33 + 2.0).sin();
        let m = Mat4::from_translation(pos)
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_rotation_x(pitch)
            * Mat4::from_rotation_z(roll)
            * Mat4::from_scale(Vec3::splat(scale));
        let fade = 0.25 + 0.75 * enter;
        let lay = self.layout();
        for pass in [Pass::Solid, Pass::Edge, Pass::Face] {
            self.draw_tape(&lay, i, &m, fade, false, pass);
        }
        self.draw_reel_window(&m, fade);
        self.draw_tape(&lay, i, &m, fade, false, Pass::Clear);
        set_camera(&self.ui_camera());
    }

    /// Paints the inside of the floating tape's window with the reels where
    /// the track has got to.
    fn paint_reel_window(&self) {
        const SCALE: f32 = 2.0;
        let win = gfx::face_window();
        let rt = self
            .reel_window
            .borrow_mut()
            .get_or_insert_with(|| {
                let params = RenderTargetParams { sample_count: CANVAS_SAMPLES, depth: false };
                let rt = render_target_ex((win.w * SCALE) as u32, (win.h * SCALE) as u32, params);
                rt.texture.set_filter(FilterMode::Linear);
                rt
            })
            .clone();
        let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, win.w, win.h));
        cam.render_target = Some(rt);
        set_camera(&cam);
        clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
        let local = Rect::new(0.0, 0.0, win.w, win.h);
        // The supply reel on the left empties onto the take-up reel.
        let packs = gfx::face_window_packs(1.0 - self.progress());
        gfx::face_window_inside(local, packs, self.reels, false);
        let f = &self.fonts;
        for (k, text) in [(-6.0, "30"), (0.0, "0"), (6.0, "30")] {
            let x = local.center().x + k * 6.0 - f.width(text, 8.0, false) / 2.0;
            f.draw(text, x, local.y + 24.0, 8.0, Color::new(1.0, 1.0, 1.0, 0.55), false);
        }
    }

    /// Lays the painted window over the tape's printed one.
    fn draw_reel_window(&self, m: &Mat4, fade: f32) {
        let Some(rt) = self.reel_window.borrow().clone() else { return };
        let win = gfx::face_window();
        let h = TAPE / 2.0;
        let z = h.z - RECESS + 0.002;
        let at = |x: f32, y: f32| vec3(-h.x + x / FACE_W * TAPE.x, h.y - y / FACE_H * TAPE.y, z);
        let c = (255.0 * fade) as u8;
        let v = |p: Vec3, uv: Vec2| Vertex { position: m.transform_point3(p), uv, color: [c, c, c, 255], normal: Vec4::ZERO };
        let vertices = vec![
            v(at(win.x, win.y), vec2(0.0, 1.0)),
            v(at(win.right(), win.y), vec2(1.0, 1.0)),
            v(at(win.right(), win.bottom()), vec2(1.0, 0.0)),
            v(at(win.x, win.bottom()), vec2(0.0, 0.0)),
        ];
        draw_mesh(&Mesh { vertices, indices: vec![0, 1, 2, 0, 2, 3], texture: Some(rt.texture.clone()) });
    }

    /// The sung line, filling with the accent as it goes, and the next one.
    fn draw_immersive_lyric(&self, r: Rect) {
        let Some(Lyrics::Synced(lines)) = &self.lyrics else { return };
        let f = &self.fonts;
        let pos = self.audio.position().as_secs_f32() + 0.2;
        let focus = self.lyric_focus(lines, pos);
        let Some(line) = lines.get(focus).filter(|l| l.at <= pos) else {
            if let Some(first) = lines.first() {
                let text = f.fit(&first.words, 13.0, false, r.w);
                f.draw(&text, r.center().x - f.width(&text, 13.0, false) / 2.0, r.y + 50.0, 13.0, DIM, false);
            }
            return;
        };
        // A new line slides up into place and fades in.
        let t = (((get_time() - self.lyric_change.1) / 0.35) as f32).clamp(0.0, 1.0);
        let settle = 1.0 - (1.0 - t).powi(3);
        let dy = (1.0 - settle) * 12.0;
        let alpha = 0.35 + 0.65 * settle;

        let size = 20.0;
        let text = if line.words.is_empty() { ". . ." } else { line.words.as_str() };
        let text = f.fit(text, size, true, r.w);
        let w = f.width(&text, size, true);
        let (x, base) = (r.center().x - w / 2.0, r.y + 24.0 + dy);
        f.draw(&text, x, base, size, Color { a: alpha, ..DIM }, true);
        // Same pace as the lyrics on the stage; see `draw_lyrics`.
        let next_at = lines.get(focus + 1).map(|l| l.at).unwrap_or(line.at + 4.0);
        let gap = (next_at - line.at).max(0.1);
        let (share, per_char) = self.settings.lyric_pace();
        let sung = (0.5 + text.chars().count() as f32 * per_char).min(gap * share).max(0.3);
        let lit = ((pos - line.at) / sung).clamp(0.0, 1.0) * w;
        if lit > 0.0 {
            let gl = unsafe { get_internal_gl() };
            gl.quad_gl.scissor(Some((x as i32, (base - size) as i32, lit.ceil() as i32, (size * 1.4) as i32)));
            f.draw(&text, x, base, size, Color { a: alpha, ..self.accent }, true);
            let gl = unsafe { get_internal_gl() };
            gl.quad_gl.scissor(None);
        }
        if let Some(next) = lines.get(focus + 1).filter(|l| !l.words.is_empty()) {
            let text = f.fit(&next.words, 13.0, false, r.w);
            let c = Color { a: 0.6 * alpha, ..DIM };
            f.draw(&text, r.center().x - f.width(&text, 13.0, false) / 2.0, r.y + 50.0 + dy, 13.0, c, false);
        }
    }

    fn draw_immersive_progress(&self, p: &Player) {
        let f = &self.fonts;
        let bar = p.progress;
        let dur = self.duration().map(|d| d.as_secs_f32()).filter(|&d| d > 0.0);
        let pos = match (self.seek_drag, dur) {
            (Some(fr), Some(d)) => fr * d,
            _ => self.audio.position().as_secs_f32(),
        };
        let mouse: Vec2 = mouse_position().into();
        let over = self.seek_drag.is_some() || (dur.is_some() && p.seek_bar().contains(mouse));
        let h = if over { 5.0 } else { bar.h };
        let y = bar.center().y - h / 2.0;
        round_rect(Rect::new(bar.x, y, bar.w, h), h / 2.0, Color::new(1.0, 1.0, 1.0, 0.18));
        if let Some(dur) = dur {
            let frac = (pos / dur).clamp(0.0, 1.0);
            draw_rectangle(bar.x, y, bar.w * frac, h, self.accent);
            draw_circle(bar.x + bar.w * frac, bar.center().y, if over { 6.0 } else { 4.0 }, self.accent);
            if over && self.seek_drag.is_none() {
                let at = ((mouse.x - bar.x) / bar.w).clamp(0.0, 1.0);
                draw_rectangle(bar.x + bar.w * at - 0.5, bar.center().y - 6.0, 1.0, 12.0, DIM);
            }
            let left = format!("-{}", fmt_time(dur - pos));
            f.draw(&left, bar.right() - f.width(&left, 11.0, false), bar.y + 22.0, 11.0, DIM, false);
        }
        f.draw(&fmt_time(pos), bar.x, bar.y + 22.0, 11.0, INK, false);
    }

    /// Round keys: previous, play / pause in the cover's color, next.
    fn draw_immersive_keys(&self, p: &Player) {
        let mouse: Vec2 = mouse_position().into();
        let now = get_time();
        let playing = self.audio.is_playing();
        for (k, r) in p.keys.iter().enumerate() {
            let c = r.center();
            let rad = r.w / 2.0;
            let hot = c.distance(mouse) <= rad;
            let tapped = now - self.pressed[k] < 0.12;
            let rad = if tapped { rad - 2.0 } else { rad };
            let ink = if k == 1 {
                draw_circle(c.x, c.y, rad, self.accent);
                if hot {
                    draw_circle(c.x, c.y, rad, Color::new(1.0, 1.0, 1.0, 0.15));
                }
                Color::new(0.0, 0.0, 0.0, 0.8)
            } else {
                if hot {
                    draw_circle(c.x, c.y, rad, Color::new(1.0, 1.0, 1.0, 0.1));
                }
                ring(c.x, c.y, rad, 1.5, Color::new(1.0, 1.0, 1.0, if hot { 0.7 } else { 0.35 }));
                if hot { INK } else { DIM }
            };
            let pt = |x: f32, y: f32| c + vec2(x, y);
            match k {
                0 => {
                    draw_rectangle(c.x - 8.0, c.y - 6.0, 2.0, 12.0, ink);
                    draw_triangle(pt(-6.0, 0.0), pt(2.0, -6.0), pt(2.0, 6.0), ink);
                    draw_triangle(pt(1.0, 0.0), pt(8.0, -6.0), pt(8.0, 6.0), ink);
                }
                1 if playing => {
                    draw_rectangle(c.x - 7.0, c.y - 9.0, 4.5, 18.0, ink);
                    draw_rectangle(c.x + 2.5, c.y - 9.0, 4.5, 18.0, ink);
                }
                1 => draw_triangle(pt(-6.0, -10.0), pt(-6.0, 10.0), pt(10.0, 0.0), ink),
                _ => {
                    draw_triangle(pt(-8.0, -6.0), pt(-8.0, 6.0), pt(-1.0, 0.0), ink);
                    draw_triangle(pt(-2.0, -6.0), pt(-2.0, 6.0), pt(6.0, 0.0), ink);
                    draw_rectangle(c.x + 6.0, c.y - 6.0, 2.0, 12.0, ink);
                }
            }
        }
    }
}
