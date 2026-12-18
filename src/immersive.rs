//! Immersive mode: the library and the deck step aside for a floating
//! player. A portable cassette player holding the playing tape drifts in 3D
//! over its cover (see `walkman.rs`). The track, a lyric line, the progress
//! and three keys sit to its right, or below it in a narrow window.
//! F10 or the FOCUS switch opens it; Esc goes back to the library.

use super::*;

/// Room around the player's contents, inside its card.
const PAD: f32 = 40.0;
const TITLE: f32 = 34.0;
const TITLE_LINE: f32 = 42.0;
/// Space between the player and the text under it, where its shadow falls.
const TAPE_GAP: f32 = 40.0;
/// Space between the player and the text beside it.
const SIDE_GAP: f32 = 88.0;
/// Narrowest text column beside the player; below that the text goes under it.
const MIN_TEXT_W: f32 = 320.0;
/// Seconds the floating player takes to come in.
const ENTER_TIME: f64 = 0.9;
/// Seconds without input before the pointer and the way out go away.
const IDLE: f64 = 2.5;

/// Where the floating player's parts go in the current window.
struct Player {
    card: Rect,
    /// Center of the 3D player at rest, in window pixels, and its width.
    tape: Vec2,
    tape_w: f32,
    /// The column the track's text and the controls go in.
    text: Rect,
    /// Text centered in its column (under the player) or set from its left
    /// edge (beside it).
    centered: bool,
    /// The track title, wrapped to the column, its size and line height.
    title: Vec<String>,
    title_size: f32,
    title_line: f32,
    /// Size of the lyric lines against the stacked layout's.
    lyric_scale: f32,
    /// Baseline of the line above the title.
    head_y: f32,
    /// Baseline of the artist and album line.
    by_y: f32,
    /// Current and next lyric line, when the track has timed lyrics.
    lyric: Option<Rect>,
    progress: Rect,
    /// Previous track, play / pause, next track.
    keys: [Rect; 3],
    /// Start of the format line's baseline; its middle when `centered`.
    signal: Vec2,
    /// The way back to the library, top left.
    exit: Rect,
}

impl Player {
    fn tape_rect(&self) -> Rect {
        let h = self.tape_w * walkman::ASPECT;
        Rect::new(self.tape.x - self.tape_w / 2.0, self.tape.y - h / 2.0, self.tape_w, h)
    }

    fn seek_bar(&self) -> Rect {
        Rect::new(self.progress.x, self.progress.y - 6.0, self.progress.w, 15.0)
    }
}

fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

/// The cover's own color, however grey, at a middle lightness: it tints
/// the light around the player and the shade at the window's edges.
fn cover_tone(avg: Option<[u8; 3]>) -> Color {
    let Some([r, g, b]) = avg else { return Color::new(0.6, 0.6, 0.62, 1.0) };
    let (h, s, _) = macroquad::color::rgb_to_hsl(Color::from_rgba(r, g, b, 255));
    macroquad::color::hsl_to_rgb(h, (s * 1.4).min(0.65), 0.6)
}

/// Radians the player turns for each pixel it is dragged, across and down.
const TURN: Vec2 = vec2(0.012, 0.008);

/// Specks of light drifting in the air.
const MOTES: u32 = 22;

/// A number in 0..1 that looks random but is always the same for `n`.
fn unit_hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297a_2d39);
    x ^= x >> 15;
    (x & 0xff_ffff) as f32 / 0x100_0000 as f32
}

/// Seconds the track's text takes to come in, and between one line's start and the next's.
const TEXT_IN: f32 = 0.5;
const TEXT_STAGGER: f32 = 0.07;
/// How long the lyrics take to move up a line.
const LYRIC_SCROLL: f64 = 0.5;

impl App {
    pub(crate) fn set_immersive(&mut self, on: bool) {
        if on == self.immersive {
            return;
        }
        self.immersive = on;
        self.immersive_at = get_time();
        self.immersive_tape = None;
        self.immersive_prev = None;
        self.immersive_text = (None, 0);
        self.walkman_drag = None;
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

    /// How present the way out is: it fades once the
    /// mouse and keyboard have been left alone for a moment.
    fn chrome(&self) -> f32 {
        1.0 - ((get_time() - self.active_at - IDLE) as f32).clamp(0.0, 1.0)
    }

    /// The playing cover's tone, crossing over from the last tape's while
    /// the tapes are swapped.
    fn tone(&self) -> Color {
        let of = |i: Option<usize>| cover_tone(i.and_then(|i| self.tapes[i].average));
        let now = of(self.current);
        let Some(prev) = self.immersive_prev.and_then(|id| self.index_of(id)) else { return now };
        let was = of(Some(prev));
        let t = ease((get_time() - self.immersive_load_at) as f32);
        Color::new(was.r + (now.r - was.r) * t, was.g + (now.g - was.g) * t, was.b + (now.b - was.b) * t, 1.0)
    }

    fn player(&self) -> Player {
        let (sw, sh) = (screen_width(), screen_height());
        let f = &self.fonts;
        let synced = matches!(self.lyrics, Some(Lyrics::Synced(_)));
        let lyric_h = if synced { 64.0 } else { 0.0 };
        // Beside the player there is room for larger type.
        let (big_title, big_line, big_lyrics) = (46.0, 54.0, 1.3);
        let aspect = walkman::ASPECT;
        let head = 24.0;
        let exit_w = f.width("ESC  LIBRARY", 10.0, true) + 16.0;
        let exit = Rect::new(SP_L, SP_L, exit_w, 22.0);
        let wrap = |w: f32, size: f32| match self.current.and_then(|i| self.albums[i].tracks.get(self.track)) {
            Some(t) => f.wrap(&t.title, size, true, w, 2),
            None => vec!["NO TAPE IN THE DECK".into()],
        };

        // Beside the player: the text, then the progress, keys and format
        // line right under it, the whole column level with the player's door.
        let card_w = (sw - 2.0 * SP_L).min(1240.0);
        let controls = 44.0 + 64.0;
        let tall = head + 2.0 * big_line + 32.0 + lyric_h * big_lyrics + 16.0 + controls;
        let tape_w = (card_w * 0.44)
            .min((sh - 2.0 * SP_L - 2.0 * PAD - TAPE_GAP) / aspect)
            .min(640.0);
        // The player sways and is drawn in perspective: give it some room.
        let sway = 0.08 * tape_w;
        let text_w = card_w - 2.0 * PAD - sway - tape_w - SIDE_GAP;
        if text_w >= MIN_TEXT_W && tape_w >= 240.0 {
            let title = wrap(text_w, big_title);
            // Room for a two-line title, so the player stays put between tracks.
            let content_h = (tape_w * aspect + TAPE_GAP).max(tall);
            let card = Rect::new((sw - card_w) / 2.0, ((sh - content_h - 2.0 * PAD) / 2.0).max(SP_S), card_w, content_h + 2.0 * PAD);
            let top = card.y + PAD;
            let tape_y = top + (content_h - TAPE_GAP) / 2.0;
            let lines = head + title.len() as f32 * big_line + 40.0 + lyric_h * big_lyrics;
            let column = lines + 24.0 + controls;
            // Centered on the door rather than the whole body, which the
            // keys on top make look lower than it is.
            let door_y = tape_y - walkman::DOOR_RISE * tape_w;
            let col_top = (door_y - column / 2.0).clamp(top, top + content_h - column);
            let bottom = col_top + column;
            let text = Rect::new(card.x + PAD + sway + tape_w + SIDE_GAP, col_top, text_w, column);
            let x = text.x;
            let head_y = col_top + 11.0;
            let mut y = col_top + head + title.len() as f32 * big_line + 6.0;
            let by_y = y + 22.0;
            y += 40.0;
            let lyric = synced.then(|| Rect::new(x, y, text_w, lyric_h * big_lyrics));
            let keys_y = bottom - 30.0;
            let keys = [
                Rect::new(x, keys_y - 20.0, 40.0, 40.0),
                Rect::new(x + 96.0 - 28.0, keys_y - 28.0, 56.0, 56.0),
                Rect::new(x + 172.0 - 20.0, keys_y - 20.0, 40.0, 40.0),
            ];
            return Player {
                card,
                tape: vec2(card.x + PAD + sway + tape_w / 2.0, tape_y),
                tape_w,
                text,
                centered: false,
                title,
                title_size: big_title,
                title_line: big_line,
                lyric_scale: big_lyrics,
                head_y,
                by_y,
                lyric,
                progress: Rect::new(x, bottom - 64.0 - 44.0 + 10.0, text_w, 3.0),
                keys,
                signal: vec2(x + 172.0 + 20.0 + SP_L, keys_y + 4.0),
                exit,
            };
        }

        // Under the player, centered: artist and album, lyrics, progress
        // and times, the keys, the format line.
        let below = 32.0 + lyric_h + 44.0 + 64.0 + 24.0;
        // Size the player for a two-line title so it does not jump between tracks.
        let room_h = sh - 2.0 * SP_L - 1.5 * PAD - TAPE_GAP - (head + 2.0 * TITLE_LINE + below);
        let tape_w = (sw * 0.5).min(room_h / aspect).min(620.0).min(sw - 2.0 * SP_L - 2.0 * PAD).max(120.0);
        let card_w = (tape_w + 2.0 * PAD).max(460.0).min(sw - 2.0 * SP_L);
        let inner_w = card_w - 2.0 * PAD;
        let title = wrap(inner_w, TITLE);
        let tape_h = tape_w * aspect;
        let card_h = PAD + tape_h + TAPE_GAP + head + title.len() as f32 * TITLE_LINE + below + PAD * 0.5;
        let card = Rect::new((sw - card_w) / 2.0, ((sh - card_h) / 2.0).max(SP_S), card_w, card_h);
        let x = card.x + PAD;
        let mut y = card.y + PAD + tape_h + TAPE_GAP;
        let text = Rect::new(x, y, inner_w, card.bottom() - y);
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
        Player {
            card,
            tape: vec2(card.center().x, card.y + PAD + tape_h / 2.0),
            tape_w,
            text,
            centered: true,
            title,
            title_size: TITLE,
            title_line: TITLE_LINE,
            lyric_scale: 1.0,
            head_y,
            by_y,
            lyric,
            progress,
            keys,
            signal: vec2(card.center().x, y + 12.0),
            exit,
        }
    }

    /* ---------- Input ---------- */

    pub(crate) fn input_immersive(&mut self) {
        let p = self.player();
        let mouse: Vec2 = mouse_position().into();
        let (wx, wy) = mouse_wheel();
        let wheel = if wy != 0.0 { wy } else { wx };

        // A new tape in the deck: the player's door opens, the old tape
        // comes out and the new one goes in.
        let shown = self.current.map(|i| self.tapes[i].id);
        if shown != self.immersive_tape {
            self.immersive_prev = self.immersive_tape;
            self.immersive_tape = shown;
            self.immersive_load_at = get_time();
        }
        // New words to show: they come in line by line, after the tape
        // when it is a new one.
        let text = (shown, self.track);
        if text != self.immersive_text {
            let new_tape = text.0 != self.immersive_text.0;
            self.immersive_text = text;
            self.immersive_text_at = get_time() + if new_tape { 0.35 } else { 0.0 };
        }
        if self.immersive_prev.is_some() && self.swap_done() {
            self.immersive_prev = None;
        }
        if let Some(i) = self.current {
            self.set_backdrop(i);
        }
        let idle = get_time() - self.active_at > IDLE;
        self.set_pointer(!idle || self.seek_drag.is_some() || self.walkman_drag.is_some());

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
            } else if let Some(k) = self.walkman_key_at(mouse) {
                // The player's own keys work like the deck's.
                self.press(k);
            } else if p.tape_rect().contains(mouse) {
                // Held, the player turns with the pointer; a click plays or pauses.
                self.walkman_drag = Some((mouse, mouse, false));
                self.walkman_spin_vel = Vec2::ZERO;
            }
        }
        self.turn_walkman(mouse);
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

    /// Turns the player while it is held, and swings it back to its place
    /// once let go, carrying on a little in the direction it was thrown.
    fn turn_walkman(&mut self, mouse: Vec2) {
        let dt = get_frame_time().clamp(0.001, 0.1);
        if let Some((from, last, moved)) = self.walkman_drag {
            let moved = moved || mouse.distance(from) > 4.0;
            if moved {
                let d = mouse - last;
                let turn = vec2(d.x * TURN.x, d.y * TURN.y);
                self.walkman_spin += turn;
                self.walkman_spin.y = self.walkman_spin.y.clamp(-0.9, 0.9);
                self.walkman_spin_vel = self.walkman_spin_vel * 0.5 + turn / dt * 0.5;
            }
            self.walkman_drag = Some((from, mouse, moved));
            if is_mouse_button_released(MouseButton::Left) || !is_mouse_button_down(MouseButton::Left) {
                self.walkman_drag = None;
                if moved {
                    // Back the short way round, however far it was spun.
                    self.walkman_spin.x = (self.walkman_spin.x + PI).rem_euclid(std::f32::consts::TAU) - PI;
                    self.walkman_spin_vel = self.walkman_spin_vel.clamp_length_max(14.0);
                } else {
                    self.press(1);
                }
            }
            return;
        }
        // A spring a little short of critically damped: it settles with
        // the faintest overshoot.
        const STIFF: f32 = 30.0;
        const DAMP: f32 = 8.5;
        self.walkman_spin_vel += (-self.walkman_spin * STIFF - self.walkman_spin_vel * DAMP) * dt;
        self.walkman_spin += self.walkman_spin_vel * dt;
        if self.walkman_spin.length() < 0.0005 && self.walkman_spin_vel.length() < 0.001 {
            self.walkman_spin = Vec2::ZERO;
            self.walkman_spin_vel = Vec2::ZERO;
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

        // Shade the top and bottom of the cover, in a deep version of its
        // tone rather than plain black, so the edges keep its color.
        let tone = self.tone();
        let deep = |c: f32| (c * 0.12 * 255.0) as u8;
        let shade = |x: f32, y: f32, a: u8| Vertex { position: vec3(x, y, 0.0), uv: Vec2::ZERO, color: [deep(tone.r), deep(tone.g), deep(tone.b), a], normal: Vec4::ZERO };
        for (y0, y1, a0, a1) in [(0.0, sh * 0.35, 160, 0), (sh * 0.55, sh, 0, 220)] {
            let vertices = vec![shade(0.0, y0, a0), shade(sw, y0, a0), shade(sw, y1, a1), shade(0.0, y1, a1)];
            draw_mesh(&Mesh { vertices, indices: vec![0, 1, 2, 0, 2, 3], texture: None });
        }
        self.draw_motes(tone, enter);
        let beat = if self.audio.is_playing() { self.beat } else { 0.0 };
        if self.current.is_some() {
            // The player lights the air around it in its cover's tone,
            // a little brighter on the beat.
            self.radial_glow_in(p.tape, p.tape_w * 1.3, (0.28 + 0.12 * beat) * enter, tone);
        }

        {
            let t = now as f32;
            // Bobbing gently, in pixels above its resting height, and
            // hopping a little on the beat.
            let lift = 6.0 + 6.0 * (t * 0.9).sin() + 5.0 * beat;
            let h = p.tape_w * walkman::ASPECT;
            // A soft shadow below that tightens and darkens as the player comes down.
            let spread = 1.0 - lift / 40.0;
            let dark = 1.25 - lift / 24.0;
            let shadow_y = p.tape.y + h / 2.0 + TAPE_GAP * 0.45;
            for (k, a) in [(1.0, 0.10), (0.78, 0.12), (0.56, 0.16)] {
                let rx = p.tape_w * 0.46 * k * spread;
                draw_ellipse(p.tape.x, shadow_y, rx, 7.0 * k, 0.0, Color::new(0.0, 0.0, 0.0, a * dark * enter));
            }
            self.draw_walkman(p.tape, p.tape_w, lift, enter);
        }

        // What is playing: under the player, centered, or beside it. Each
        // line rises into place and fades in a moment after the one above.
        let column = p.text;
        let since = (now - self.immersive_text_at) as f32;
        let appear = |k: usize| ease((since - TEXT_STAGGER * k as f32) / TEXT_IN);
        let put = |text: &str, y: f32, size: f32, color: Color, bold: bool, k: usize| {
            let a = appear(k);
            if a <= 0.0 {
                return;
            }
            let text = f.fit(text, size, bold, column.w);
            let x = if p.centered { column.center().x - f.width(&text, size, bold) / 2.0 } else { column.x };
            f.draw(&text, x, y + (1.0 - a) * 14.0, size, Color { a: color.a * a, ..color }, bold);
        };
        let head = match self.current {
            Some(i) => {
                let state = if self.audio.is_playing() { "NOW PLAYING" } else { "PAUSED" };
                format!("{state}  ·  A{:02} / {:02}", self.track + 1, self.albums[i].tracks.len())
            }
            None => "PRESS SPACE TO PLAY THE TAPE IN FRONT, OR ESC TO CHOOSE ONE".into(),
        };
        put(&head, p.head_y, 11.0, DIM, false, 0);
        for (k, line) in p.title.iter().enumerate() {
            put(line, p.head_y + 13.0 + p.title_size + k as f32 * p.title_line, p.title_size, INK, true, 1 + k);
        }
        let after_title = 1 + p.title.len();
        if let Some(i) = self.current {
            let a = &self.albums[i];
            let by = [a.artist.as_str(), a.album.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ");
            put(&by.to_uppercase(), p.by_y, 14.0, self.accent, false, after_title);
        }
        if let Some(r) = p.lyric {
            let a = appear(after_title + 1);
            if a > 0.0 {
                self.draw_immersive_lyric(Rect { y: r.y + (1.0 - a) * 14.0, ..r }, p.centered, p.lyric_scale, a);
            }
        }
        self.draw_immersive_progress(&p);
        self.draw_immersive_keys(&p);
        let (signal, color) = self.signal();
        let signal = f.fit(&signal, 10.0, false, column.right() - p.signal.x);
        let x = if p.centered { p.signal.x - f.width(&signal, 10.0, false) / 2.0 } else { p.signal.x };
        f.draw(&signal, x, p.signal.y, 10.0, color, false);
        if let Some(next) = self.up_next() {
            let text = f.fit(&format!("UP NEXT  {next}"), 11.0, false, sw - 2.0 * SP_L);
            let w = f.width(&text, 11.0, false);
            f.draw(&text, (sw - w) / 2.0, (p.card.bottom() + 28.0).min(sh - 40.0), 11.0, Color { a: 0.4 + 0.6 * chrome, ..DIM }, false);
        }

        // The way back, out of the way once nothing is touched.
        if chrome > 0.0 {
            let mouse: Vec2 = mouse_position().into();
            let hot = p.exit.contains(mouse);
            round_rect(p.exit, R_CHIP, Color::new(0.0, 0.0, 0.0, 0.45 * chrome));
            round_rect_lines(p.exit, R_CHIP, 1.0, Color::new(1.0, 1.0, 1.0, if hot { 0.8 } else { 0.35 } * chrome));
            let label = if hot { INK } else { DIM };
            f.draw("ESC  LIBRARY", p.exit.x + 8.0, p.exit.y + 15.0, 10.0, Color { a: chrome, ..label }, true);
        }
    }

    /// Soft specks of light in the cover's tone drifting up through the air,
    /// the nearer ones larger, brighter and quicker; each one twinkles.
    fn draw_motes(&self, tone: Color, enter: f32) {
        let (sw, sh) = (screen_width(), screen_height());
        let t = get_time() as f32;
        let span = sh + 80.0;
        for k in 0..MOTES {
            let h = |n: u32| unit_hash(k * 16 + n);
            let near = h(1);
            let speed = 5.0 + 16.0 * near;
            let x = h(2) * sw + 30.0 * (t * 0.15 * (0.5 + h(3)) + 6.0 * h(4)).sin();
            let y = sh + 40.0 - (t * speed + h(5) * span).rem_euclid(span);
            let radius = 8.0 + 24.0 * near;
            let twinkle = 0.5 + 0.5 * (t * (0.5 + h(6)) + 6.0 * h(7)).sin();
            // Fading in from the foot of the window and out before its top.
            let edge = smoothstep((sh + 40.0 - y) / 120.0) * smoothstep((y + 40.0) / 160.0);
            let glow = (0.09 + 0.16 * near) * (0.35 + 0.65 * twinkle) * edge * enter;
            if glow > 0.004 {
                self.radial_glow_in(vec2(x, y), radius, glow, tone);
            }
        }
    }

    /// Paints the inside of the floating tape's window with the reels where
    /// the track has got to.
    pub(crate) fn paint_reel_window(&self) {
        const SCALE: f32 = 2.0;
        // Painted again only when the reels have moved or the window size
        // changed (which drops the target).
        let at = [self.progress().to_bits(), self.reels.0.to_bits(), self.reels.1.to_bits()];
        if self.reel_window.borrow().is_some() && self.reel_window_at.get() == Some(at) {
            return;
        }
        self.reel_window_at.set(Some(at));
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
    pub(crate) fn draw_reel_window(&self, m: &Mat4, fade: f32) {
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
    /// When a line is done the lyrics move up: it rises away, the next one
    /// grows into its place and the one after comes up from below. `fade`
    /// dims all of it while the track's text comes in.
    fn draw_immersive_lyric(&self, r: Rect, centered: bool, scale: f32, fade: f32) {
        let Some(Lyrics::Synced(lines)) = &self.lyrics else { return };
        let f = &self.fonts;
        let (small, big) = (13.0 * scale, 20.0 * scale);
        let start = |w: f32| if centered { r.center().x - w / 2.0 } else { r.x };
        let (sung_y, next_y) = (r.y + 24.0 * scale, r.y + 50.0 * scale);
        let step = next_y - sung_y;
        let draw = |text: &str, y: f32, size: f32, bold: bool, color: Color, a: f32| {
            if a > 0.005 {
                let text = f.fit(text, size, bold, r.w);
                f.draw(&text, start(f.width(&text, size, bold)), y, size, Color { a: a * fade, ..color }, bold);
            }
        };
        let pos = self.audio.position().as_secs_f32() + 0.2;
        let focus = self.lyric_focus(lines, pos);
        let Some(line) = lines.get(focus).filter(|l| l.at <= pos) else {
            if let Some(first) = lines.first() {
                draw(&first.words, next_y, small, false, DIM, 1.0);
            }
            return;
        };
        let t = ((get_time() - self.lyric_change.1) / LYRIC_SCROLL) as f32;
        let settle = smoothstep(t);
        // How far below its place everything still is.
        let shift = (1.0 - settle) * step;

        // The line just sung, rising away in the accent.
        if settle < 1.0 && focus > 0 {
            let prev = &lines[focus - 1];
            if !prev.words.is_empty() {
                draw(&prev.words, sung_y - settle * step * 0.8, big, true, self.accent, (1.0 - settle).powi(2));
            }
        }

        // The line being sung: still small as it leaves the next line's
        // place, full size by the time it gets to its own. The small one is
        // gone before the large one shows, so the two never cross.
        let text = if line.words.is_empty() { ". . ." } else { line.words.as_str() };
        let base = sung_y + shift;
        draw(text, base, small, false, DIM, 0.6 * (1.0 - smoothstep(t / 0.3)));
        let alpha = smoothstep((t - 0.25) / 0.75);
        let fitted = f.fit(text, big, true, r.w);
        let w = f.width(&fitted, big, true);
        let x = start(w);
        f.draw(&fitted, x, base, big, Color { a: alpha * fade, ..DIM }, true);
        // Same pace as the lyrics on the stage; see `draw_lyrics`.
        let next_at = lines.get(focus + 1).map(|l| l.at).unwrap_or(line.at + 4.0);
        let gap = (next_at - line.at).max(0.1);
        let (share, per_char) = self.settings.lyric_pace();
        let sung = (0.5 + fitted.chars().count() as f32 * per_char).min(gap * share).max(0.3);
        let lit = ((pos - line.at) / sung).clamp(0.0, 1.0) * w;
        if lit > 0.0 {
            let gl = unsafe { get_internal_gl() };
            gl.quad_gl.scissor(Some((x as i32, (base - big) as i32, lit.ceil() as i32, (big * 1.4) as i32)));
            f.draw(&fitted, x, base, big, Color { a: alpha * fade, ..self.accent }, true);
            let gl = unsafe { get_internal_gl() };
            gl.quad_gl.scissor(None);
        }

        // The next line, coming up from below.
        if let Some(next) = lines.get(focus + 1).filter(|l| !l.words.is_empty()) {
            draw(&next.words, next_y + shift, small, false, DIM, 0.6 * settle);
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
            let head = vec2(bar.x + bar.w * frac, bar.center().y);
            let rad = if over { 6.0 } else { 4.0 };
            // While the tape runs the playhead breathes, and swells on the beat.
            if self.audio.is_playing() {
                let breath = 0.5 + 0.5 * (get_time() as f32 * 2.4).sin();
                let halo = rad + 3.0 + 2.0 * breath + 5.0 * self.beat;
                draw_circle(head.x, head.y, halo, Color { a: 0.12 + 0.06 * breath + 0.2 * self.beat, ..self.accent });
            }
            draw_circle(head.x, head.y, rad, self.accent);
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
                // A ring goes out from the play key on the beat.
                let beat = if playing { self.beat } else { 0.0 };
                if beat > 0.02 {
                    ring(c.x, c.y, rad + 3.0 + 9.0 * (1.0 - beat), 1.5, Color { a: 0.5 * beat, ..self.accent });
                }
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
