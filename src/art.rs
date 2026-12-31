//! Visual layer: neon drawing helpers, fonts, the arena, particles and HUD
//! primitives. All UI coordinates are in a 720-unit-high design space; the
//! `Ui` struct scales them to the real screen.

use macroquad::prelude::*;
use macroquad::text::{measure_text, Font, TextParams};

use lumen_brawl::game::{ARENA_START, STORM_DURATION, STORM_HOLD};
use lumen_brawl::protocol::{Phase, Snapshot, KIND_EMPTY};

pub const CYAN: Color = Color::new(0.20, 0.92, 1.00, 1.0);
pub const MAGENTA: Color = Color::new(1.00, 0.23, 0.62, 1.0);
pub const AMBER: Color = Color::new(1.00, 0.80, 0.28, 1.0);
pub const LIME: Color = Color::new(0.52, 1.00, 0.42, 1.0);
pub const HOT: Color = Color::new(1.00, 0.36, 0.28, 1.0);
pub const ICE: Color = Color::new(0.94, 0.97, 1.00, 1.0);
pub const DIM: Color = Color::new(0.60, 0.67, 0.86, 1.0);
pub const DEEP_DIM: Color = Color::new(0.37, 0.43, 0.62, 1.0);
pub const BG: Color = Color::new(0.014, 0.019, 0.052, 1.0);
pub const PANEL: Color = Color::new(0.035, 0.050, 0.125, 1.0);
pub const PLAYER_COLORS: [Color; 4] = [CYAN, MAGENTA, AMBER, LIME];

pub fn player_color(slot: usize) -> Color {
    PLAYER_COLORS[slot % PLAYER_COLORS.len()]
}

pub fn alpha(color: Color, a: f32) -> Color {
    Color::new(color.r, color.g, color.b, a)
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Bold,
    Semi,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// The design-space viewport. On a tall phone the height stays 720 and the
/// width grows (for example 1600 on a 20:9 display).
#[derive(Clone, Copy)]
pub struct Ui {
    pub w: f32,
    pub h: f32,
    pub s: f32,
}

impl Ui {
    pub fn from_screen(screen_w: f32, screen_h: f32) -> Self {
        let s = (screen_h / 720.0).max(0.01);
        Self {
            w: screen_w / s,
            h: screen_h / s,
            s,
        }
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(x * self.s, y * self.s, w * self.s, h * self.s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerPhase {
    Started,
    Moved,
    Stationary,
    Ended,
    Cancelled,
}

#[derive(Clone, Copy, Debug)]
pub struct Pointer {
    pub id: u64,
    /// Position in design units.
    pub pos: Vec2,
    pub phase: PointerPhase,
}

impl Pointer {
    pub fn is_down(&self) -> bool {
        matches!(self.phase, PointerPhase::Started | PointerPhase::Moved | PointerPhase::Stationary)
    }

    pub fn started(&self) -> bool {
        self.phase == PointerPhase::Started
    }
}

pub fn inside(rect: Rect, point: Vec2) -> bool {
    point.x >= rect.x && point.x <= rect.x + rect.w && point.y >= rect.y && point.y <= rect.y + rect.h
}

#[derive(Clone, Copy)]
pub struct ButtonStyle {
    pub accent: Color,
    pub filled: bool,
}

pub const BTN_PRIMARY: ButtonStyle = ButtonStyle { accent: CYAN, filled: true };
pub const BTN_CYAN: ButtonStyle = ButtonStyle { accent: CYAN, filled: false };
pub const BTN_MAGENTA: ButtonStyle = ButtonStyle { accent: MAGENTA, filled: false };
pub const BTN_AMBER: ButtonStyle = ButtonStyle { accent: AMBER, filled: false };
pub const BTN_LIME: ButtonStyle = ButtonStyle { accent: LIME, filled: true };
pub const BTN_DANGER: ButtonStyle = ButtonStyle { accent: HOT, filled: false };
pub const BTN_NEUTRAL: ButtonStyle = ButtonStyle { accent: DIM, filled: false };

struct Star {
    x: f32,
    y: f32,
    size: f32,
    phase: f32,
    speed: f32,
    warm: bool,
}

pub struct Art {
    bold: Font,
    semi: Font,
    stars: Vec<Star>,
}

impl Art {
    pub fn new() -> Self {
        let bold = load_ttf_font_from_bytes(include_bytes!("../assets/fonts/Rajdhani-Bold.ttf"))
            .expect("embedded bold font must load");
        let semi = load_ttf_font_from_bytes(include_bytes!("../assets/fonts/Rajdhani-SemiBold.ttf"))
            .expect("embedded semibold font must load");
        let mut seed: u32 = 0x51A7_2F19;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 8) as f32) / 16_777_216.0
        };
        let mut stars = Vec::with_capacity(130);
        for _ in 0..130 {
            stars.push(Star {
                x: next(),
                y: next(),
                size: 0.7 + next() * 1.8,
                phase: next() * std::f32::consts::TAU,
                speed: 0.5 + next() * 1.8,
                warm: next() > 0.72,
            });
        }
        Self { bold, semi, stars }
    }

    fn font(&self, face: Face) -> &Font {
        match face {
            Face::Bold => &self.bold,
            Face::Semi => &self.semi,
        }
    }

    pub fn text_w(&self, ui: &Ui, text: &str, size: f32, face: Face) -> f32 {
        let font = self.font(face);
        let font_size = ((size * ui.s).round()).max(1.0) as u16;
        measure_text(text, Some(font), font_size, 1.0).width / ui.s
    }

    /// Draw one line of text. `y` is the top of the line; `x` depends on `align`.
    pub fn text(&self, ui: &Ui, text: &str, x: f32, y: f32, size: f32, color: Color, face: Face, align: Align) -> f32 {
        let width = self.text_w(ui, text, size, face);
        let left = match align {
            Align::Left => x,
            Align::Center => x - width * 0.5,
            Align::Right => x - width,
        };
        let font = self.font(face);
        let font_size = ((size * ui.s).round()).max(1.0) as u16;
        // Callers place text by its top edge; Macroquad draws from the baseline.
        let baseline = (y + size * 0.70) * ui.s;
        draw_text_ex(
            text,
            left * ui.s,
            baseline,
            TextParams {
                font: Some(font),
                font_size,
                font_scale: 1.0,
                color,
                ..Default::default()
            },
        );
        width
    }

    /// Text with extra letter spacing, used for the logo and small labels.
    pub fn tracked(
        &self,
        ui: &Ui,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        color: Color,
        face: Face,
        tracking: f32,
        align: Align,
    ) -> f32 {
        let font = self.font(face);
        let font_size = ((size * ui.s).round()).max(1.0) as u16;
        let track = tracking * ui.s;
        let mut widths: Vec<f32> = Vec::with_capacity(text.chars().count());
        let mut total = 0.0;
        for ch in text.chars() {
            let mut buf = [0u8; 4];
            let piece = ch.encode_utf8(&mut buf);
            let w = measure_text(piece, Some(font), font_size, 1.0).width;
            widths.push(w);
            total += w + track;
        }
        if !widths.is_empty() {
            total -= track;
        }
        let mut cursor_px = x * ui.s
            - match align {
                Align::Left => 0.0,
                Align::Center => total * 0.5,
                Align::Right => total,
            };
        // Same top-edge convention as `text`: convert to a baseline here.
        let baseline = (y + size * 0.70) * ui.s;
        for (ch, w) in text.chars().zip(widths.iter()) {
            if ch != ' ' {
                let mut buf = [0u8; 4];
                let piece = ch.encode_utf8(&mut buf);
                draw_text_ex(
                    piece,
                    cursor_px,
                    baseline,
                    TextParams {
                        font: Some(font),
                        font_size,
                        font_scale: 1.0,
                        color,
                        ..Default::default()
                    },
                );
            }
            cursor_px += w + track;
        }
        total / ui.s
    }

    // ---------------------------------------------------------------------
    // Screen-space helpers (design units)
    // ---------------------------------------------------------------------

    pub fn bar(&self, ui: &Ui, x: f32, y: f32, w: f32, h: f32, color: Color) {
        draw_rectangle(x * ui.s, y * ui.s, w * ui.s, h * ui.s, color);
    }

    pub fn bar_lines(&self, ui: &Ui, x: f32, y: f32, w: f32, h: f32, thickness: f32, color: Color) {
        draw_rectangle_lines(x * ui.s, y * ui.s, w * ui.s, h * ui.s, thickness * ui.s, color);
    }

    pub fn line(&self, ui: &Ui, x1: f32, y1: f32, x2: f32, y2: f32, thickness: f32, color: Color) {
        draw_line(x1 * ui.s, y1 * ui.s, x2 * ui.s, y2 * ui.s, thickness * ui.s, color);
    }

    pub fn ui_circle(&self, ui: &Ui, x: f32, y: f32, r: f32, color: Color) {
        draw_poly(x * ui.s, y * ui.s, 44, r * ui.s, 0.0, color);
    }

    pub fn ui_ring(&self, ui: &Ui, x: f32, y: f32, r: f32, thickness: f32, color: Color) {
        draw_poly_lines(x * ui.s, y * ui.s, 64, r * ui.s, 0.0, thickness * ui.s, color);
    }

    pub fn ui_arc(
        &self,
        ui: &Ui,
        x: f32,
        y: f32,
        r: f32,
        thickness: f32,
        rotation_deg: f32,
        arc_deg: f32,
        color: Color,
    ) {
        draw_arc(x * ui.s, y * ui.s, 40, r * ui.s, rotation_deg, thickness * ui.s, arc_deg, color);
    }

    /// Dark glass panel with a thin neon border and clipped-looking corners.
    pub fn panel(&self, ui: &Ui, x: f32, y: f32, w: f32, h: f32, accent: Color, fill_alpha: f32) {
        self.bar(ui, x, y, w, h, alpha(BG, 0.86 * fill_alpha + 0.06));
        self.bar(ui, x, y, w, 46.0, alpha(PANEL, 0.55));
        self.bar_lines(ui, x, y, w, h, 1.4, alpha(accent, 0.42));
        // Corner ticks.
        let cut = 16.0;
        self.line(ui, x, y + cut, x + cut, y, 2.6, accent);
        self.line(ui, x + w - cut, y + h, x + w, y + h - cut, 2.6, accent);
        self.bar(ui, x, y + 22.0, 3.0, h - 44.0, alpha(accent, 0.75));
    }

    /// Draw a button and return true when it was activated this frame.
    pub fn button(
        &self,
        ui: &Ui,
        pointers: &[Pointer],
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        style: ButtonStyle,
        enabled: bool,
        time: f32,
        font_size: f32,
    ) -> bool {
        let rect = ui.rect(x, y, w, h);
        let hovered = enabled && pointers.iter().any(|p| p.is_down() && inside(rect, p.pos));
        let clicked = enabled && pointers.iter().any(|p| p.started() && inside(rect, p.pos));
        let accent = style.accent;

        if enabled && hovered {
            let pulse = 0.5 + 0.5 * (time * 5.0).sin();
            self.bar(ui, x - 5.0, y - 5.0, w + 10.0, h + 10.0, alpha(accent, 0.07 + 0.04 * pulse));
        }

        let fill = if style.filled {
            if enabled {
                alpha(accent, if hovered { 0.96 } else { 0.86 })
            } else {
                alpha(accent, 0.20)
            }
        } else if enabled {
            alpha(accent, if hovered { 0.22 } else { 0.09 })
        } else {
            alpha(accent, 0.035)
        };
        self.bar(ui, x, y, w, h, fill);
        let border = if enabled {
            alpha(accent, if hovered { 1.0 } else { 0.62 })
        } else {
            alpha(accent, 0.22)
        };
        self.bar_lines(ui, x, y, w, h, 1.6, border);

        // A diagonal cut at the top-right gives every button a sharp identity.
        let cut = 11.0;
        self.line(ui, x + w - cut, y, x + w, y + cut, 2.4, border);
        self.bar(ui, x, y + 13.0, 3.0, (h - 26.0).max(0.0), alpha(accent, if enabled { 0.9 } else { 0.25 }));

        let text_color = if style.filled {
            if enabled {
                Color::new(0.015, 0.025, 0.065, 1.0)
            } else {
                alpha(ICE, 0.35)
            }
        } else if enabled {
            mix(ICE, accent, if hovered { 0.35 } else { 0.10 })
        } else {
            alpha(ICE, 0.32)
        };
        let top = y + (h - font_size * 0.72) * 0.5;
        self.tracked(ui, label, x + w * 0.5, top, font_size, text_color, Face::Bold, 1.5, Align::Center);
        clicked
    }

    // ---------------------------------------------------------------------
    // Animated backdrop
    // ---------------------------------------------------------------------

    pub fn background(&self, ui: &Ui, time: f32) {
        self.bar(ui, 0.0, 0.0, ui.w, ui.h, BG);

        // Soft nebula blobs drifting slowly behind everything else.
        let blobs = [
            (0.20, 0.30, 0.58, Color::new(0.32, 0.16, 0.86, 0.115), 0.0),
            (0.80, 0.22, 0.50, Color::new(0.05, 0.48, 0.72, 0.10), 1.7),
            (0.62, 0.86, 0.55, Color::new(0.78, 0.12, 0.48, 0.075), 3.1),
            (0.06, 0.92, 0.38, Color::new(0.10, 0.55, 0.66, 0.065), 4.4),
        ];
        for (nx, ny, nr, color, phase) in blobs {
            let w = ui.w.max(960.0);
            let x = nx * ui.w + (time * 0.11 + phase).sin() * 34.0;
            let y = ny * ui.h + (time * 0.09 + phase * 1.3).cos() * 22.0;
            let r = nr * w * 0.5;
            draw_poly(x * ui.s, y * ui.s, 40, r * ui.s, 0.0, color);
        }

        // Star field with gentle parallax and twinkle.
        for star in &self.stars {
            let x = (star.x + time * 0.0022 * star.speed).fract();
            let y = (star.y + time * 0.0007 * star.speed).fract();
            let twinkle = 0.35 + 0.65 * (0.5 + 0.5 * (time * star.speed * 1.3 + star.phase).sin());
            let color = if star.warm {
                alpha(Color::new(1.0, 0.86, 0.68, 1.0), twinkle * 0.70)
            } else {
                alpha(Color::new(0.74, 0.86, 1.0, 1.0), twinkle * 0.62)
            };
            let px = x * ui.w * ui.s;
            let py = y * ui.h * ui.s;
            draw_poly(px, py, 6, star.size * ui.s, 0.0, color);
        }

        // Faint light shafts from the top corners.
        self.bar(ui, 0.0, 0.0, ui.w, 80.0, alpha(BG, 0.30));
        self.bar(ui, 0.0, ui.h - 70.0, ui.w, 70.0, alpha(BG, 0.34));
    }

    /// Hero illustration for the title screen: an arena hologram that is built
    /// purely from primitives, so it is crisp at every resolution.
    pub fn title_arena(&self, ui: &Ui, cx: f32, cy: f32, radius: f32, time: f32) {
        let s = ui.s;
        let px = cx * s;
        let py = cy * s;

        for (mul, a) in [(1.28, 0.035), (1.16, 0.05), (1.07, 0.08)] {
            draw_poly(px, py, 56, radius * mul * s, 0.0, alpha(CYAN, a));
        }
        draw_poly(px, py, 72, radius * s, 0.0, Color::new(0.026, 0.036, 0.10, 0.97));
        draw_poly(px, py, 72, radius * 0.82 * s, 0.0, alpha(Color::new(0.07, 0.10, 0.26, 1.0), 0.55));
        draw_poly(px, py, 64, radius * 0.46 * s, 0.0, alpha(CYAN, 0.035));

        // Rotating grid.
        for i in 0..12 {
            let angle = i as f32 * std::f32::consts::TAU / 12.0 + time * 0.035;
            let (sn, cs) = angle.sin_cos();
            draw_line(
                px + cs * radius * 0.24 * s,
                py + sn * radius * 0.24 * s,
                px + cs * radius * 0.93 * s,
                py + sn * radius * 0.93 * s,
                1.4 * s,
                alpha(CYAN, 0.075),
            );
        }
        for mul in [0.32, 0.55, 0.76] {
            draw_poly_lines(px, py, 72, radius * mul * s, 0.0, 1.4 * s, alpha(CYAN, 0.08));
        }

        let ring_col = mix(CYAN, MAGENTA, 0.25 + 0.12 * (time * 0.8).sin());
        draw_poly_lines(px, py, 96, radius * s, 0.0, 4.0 * s, alpha(ring_col, 0.95));
        draw_poly_lines(px + 0.0, py, 96, (radius + 7.0) * s, 0.0, 3.0 * s, alpha(ring_col, 0.30));
        draw_poly_lines(px, py, 96, (radius + 16.0) * s, 0.0, 5.0 * s, alpha(ring_col, 0.10));
        draw_poly_lines(px, py, 96, (radius - 10.0) * s, 0.0, 1.3 * s, alpha(CYAN, 0.35));

        for i in 0..56 {
            let major = i % 4 == 0;
            let angle = i as f32 * std::f32::consts::TAU / 56.0 + time * 0.05;
            let (sn, cs) = angle.sin_cos();
            let r0 = radius + 14.0;
            let r1 = r0 + if major { 14.0 } else { 5.0 };
            draw_line(
                px + cs * r0 * s,
                py + sn * r0 * s,
                px + cs * r1 * s,
                py + sn * r1 * s,
                if major { 2.5 } else { 1.2 } * s,
                alpha(ring_col, if major { 0.65 } else { 0.32 }),
            );
        }

        // Orbiting dust shards.
        for i in 0..3 {
            let angle = time * 0.25 + i as f32 * std::f32::consts::TAU / 3.0 + 0.5;
            let orbit = radius * (0.50 + 0.10 * i as f32);
            let (sn, cs) = angle.sin_cos();
            let dx = px + cs * orbit * s;
            let dy = py + sn * orbit * s;
            let pulse = 0.5 + 0.5 * (time * 2.5 + i as f32).sin();
            draw_poly(dx, dy, 28, 20.0 * s, 0.0, alpha(AMBER, 0.07 + 0.05 * pulse));
            draw_poly(dx, dy, 4, 8.0 * s, 28.0 + time * 60.0 + i as f32 * 30.0, Color::new(1.0, 0.93, 0.66, 1.0));
        }

        // Three glowing fighters circling the hologram.
        let fighters = [
            (0.54, 0.44, 0.60, 0.0, CYAN),
            (0.66, 0.40, -0.48, 2.1, MAGENTA),
            (0.46, 0.42, 0.42, 4.0, AMBER),
        ];
        for (orbit_mul, size_mul, speed, phase, color) in fighters {
            let orbit = radius * orbit_mul;
            let angle = time * speed + phase;
            let (sn, cs) = angle.sin_cos();
            let fx = px + cs * orbit * s;
            let fy = py + sn * orbit * s;
            // Tail arc, trailing behind the direction of travel.
            let tail_deg = if speed >= 0.0 { 62.0 } else { -62.0 };
            // For positive travel the tail runs backwards from the orb; for
            // negative travel a negative arc winds clockwise behind it.
            let start_deg = if speed >= 0.0 { angle.to_degrees() - tail_deg } else { angle.to_degrees() };
            let radius_tail = orbit * s;
            draw_arc(fx - cs * orbit * s, fy - sn * orbit * s, 40, radius_tail, start_deg, 9.0 * s, tail_deg, alpha(color, 0.30));
            draw_arc(fx - cs * orbit * s, fy - sn * orbit * s, 40, radius_tail, start_deg, 4.0 * s, tail_deg, alpha(mix(color, ICE, 0.5), 0.45));

            let r = radius * size_mul * 0.20;
            for (mul, a) in [(3.0, 0.05), (2.3, 0.08), (1.65, 0.14)] {
                draw_poly(fx, fy, 36, r * mul * s, 0.0, alpha(color, a));
            }
            draw_poly(fx, fy, 36, r * s, 0.0, alpha(color, 0.95));
            draw_poly(fx, fy, 36, r * 0.72 * s, 0.0, Color::new(0.03, 0.04, 0.10, 1.0));
            draw_poly(fx, fy, 36, r * 0.45 * s, 0.0, alpha(mix(color, ICE, 0.55), 0.95));
            draw_poly_lines(fx, fy, 6, r * 1.38 * s, time * 40.0 + phase * 30.0, 1.8 * s, alpha(color, 0.55));
            draw_arc(fx, fy, 30, r * 1.35 * s, -90.0 + time * 80.0, 2.0 * s, 120.0, alpha(mix(color, ICE, 0.5), 0.8));
        }

        // A soft glow behind the whole hologram.
        draw_poly(px, py, 48, radius * 1.6 * s, 0.0, alpha(CYAN, 0.018));
    }
}

// =========================================================================
// In-game world and effects
// =========================================================================

#[derive(Clone, Copy)]
struct Particle {
    pos: Vec2,
    vel: Vec2,
    life: f32,
    max_life: f32,
    size: f32,
    color: Color,
}

#[derive(Clone, Copy)]
struct ShockRing {
    pos: Vec2,
    radius: f32,
    target: f32,
    life: f32,
    max_life: f32,
    thickness: f32,
    color: Color,
}

pub struct Fx {
    trails: [Vec<Vec2>; 4],
    prev: Option<Snapshot>,
    particles: Vec<Particle>,
    rings: Vec<ShockRing>,
    pub shake: f32,
    seed: u32,
}

impl Fx {
    pub fn new() -> Self {
        Self {
            trails: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            prev: None,
            particles: Vec::new(),
            rings: Vec::new(),
            shake: 0.0,
            seed: 0x9E37_79B9,
        }
    }

    fn rand01(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((self.seed >> 8) as f32) / 16_777_216.0
    }

    fn push_particle(&mut self, particle: Particle) {
        if self.particles.len() >= 280 {
            self.particles.remove(0);
        }
        self.particles.push(particle);
    }

    fn shock(&mut self, pos: Vec2, radius: f32, target: f32, life: f32, thickness: f32, color: Color) {
        if self.rings.len() >= 48 {
            self.rings.remove(0);
        }
        self.rings.push(ShockRing {
            pos,
            radius,
            target,
            life,
            max_life: life,
            thickness,
            color,
        });
    }

    fn burst(&mut self, pos: Vec2, bias: Vec2, color: Color, count: usize, speed: f32, life: f32, size: f32) {
        for _ in 0..count {
            let angle = self.rand01() * std::f32::consts::TAU;
            let sp = speed * (0.35 + 0.65 * self.rand01());
            let l = life * (0.55 + 0.45 * self.rand01());
            let particle_size = size * (0.6 + 0.7 * self.rand01());
            self.push_particle(Particle {
                pos,
                vel: vec2(angle.cos() * sp, angle.sin() * sp) + bias * 0.22,
                life: l,
                max_life: l,
                size: particle_size,
                color,
            });
        }
    }

    /// Inspect the newest authoritative snapshot and spawn visual events for
    /// anything that changed: dash starts, knockouts, dust pickups, wins.
    pub fn update(&mut self, snap: &Snapshot, _time: f32, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        self.shake *= (-7.5 * dt).exp();
        if self.shake < 0.002 {
            self.shake = 0.0;
        }

        for p in &mut self.particles {
            p.life -= dt;
            p.pos += p.vel * dt;
            p.vel *= (1.0 - 2.3 * dt).max(0.0);
        }
        self.particles.retain(|p| p.life > 0.0);
        for ring in &mut self.rings {
            ring.life -= dt;
        }
        self.rings.retain(|ring| ring.life > 0.0);

        let phase_changed = self
            .prev
            .as_ref()
            .map(|prev| prev.phase != snap.phase || prev.round != snap.round)
            .unwrap_or(true);
        if phase_changed {
            for trail in &mut self.trails {
                trail.clear();
            }
        }

        // Trails follow the newest rendered snapshot positions.
        for slot in 0..4 {
            let p = snap.players[slot];
            if p.kind == KIND_EMPTY {
                self.trails[slot].clear();
                continue;
            }
            let pos = vec2(p.x, p.y);
            if !p.alive && snap.phase != Phase::Lobby {
                // Let the old trail fade out instead of snapping away.
                let trail = &mut self.trails[slot];
                if trail.len() > 2 {
                    trail.drain(0..2);
                } else {
                    trail.clear();
                }
                continue;
            }
            let trail = &mut self.trails[slot];
            if let Some(last) = trail.last() {
                if last.distance(pos) > 1.4 {
                    trail.clear();
                }
            }
            trail.push(pos);
            let limit = if p.dash_t > 0.0 { 26 } else { 22 };
            if trail.len() > limit {
                let excess = trail.len() - limit;
                trail.drain(0..excess);
            }
        }

        // Continuous sparks while someone is dashing.
        for slot in 0..4 {
            let p = snap.players[slot];
            if !p.alive || p.dash_t <= 0.04 || p.kind == KIND_EMPTY {
                continue;
            }
            let color = player_color(slot);
            let vel = vec2(p.vx, p.vy);
            let speed = vel.length();
            let dir = if speed > 0.01 { vel / speed } else { vec2(1.0, 0.0) };
            let perp = vec2(-dir.y, dir.x);
            for _ in 0..2 {
                let side = self.rand01() * 2.0 - 1.0;
                let life = 0.20 + 0.22 * self.rand01();
                let spark_color = if self.rand01() > 0.45 { color } else { ICE };
                let spark_vel = -dir * (1.0 + 1.8 * self.rand01()) + perp * side * 1.5;
                let spark_size = 0.032 + 0.032 * self.rand01();
                self.push_particle(Particle {
                    pos: vec2(p.x, p.y) - dir * 0.20 + perp * side * 0.06,
                    vel: spark_vel,
                    life,
                    max_life: life,
                    size: spark_size,
                    color: spark_color,
                });
            }
        }

        if let Some(prev) = self.prev.clone() {
            let same_round = prev.round == snap.round && prev.phase == snap.phase;
            for slot in 0..4 {
                let a = prev.players[slot];
                let b = snap.players[slot];
                if a.kind == KIND_EMPTY || b.kind == KIND_EMPTY {
                    continue;
                }
                let before = vec2(a.x, a.y);
                let now = vec2(b.x, b.y);
                if a.alive && b.alive && b.dash_t > 0.05 && a.dash_t <= 0.05 {
                    let color = player_color(slot);
                    self.shock(now, 0.16, 1.05, 0.34, 0.045, color);
                    self.shock(now, 0.10, 0.62, 0.26, 0.03, alpha(ICE, 0.9));
                    self.burst(now, vec2(b.vx, b.vy), color, 11, 2.6, 0.30, 0.04);
                    self.shake = self.shake.max(0.045);
                }
                if a.alive && !b.alive && matches!(snap.phase, Phase::Playing | Phase::RoundOver) {
                    let color = player_color(slot);
                    self.shock(before, 0.22, 2.1, 0.75, 0.07, color);
                    self.shock(before, 0.08, 1.25, 0.46, 0.04, ICE);
                    self.burst(before, Vec2::ZERO, color, 34, 5.0, 0.80, 0.062);
                    self.burst(before, Vec2::ZERO, ICE, 10, 3.2, 0.52, 0.04);
                    self.shake = self.shake.max(0.13);
                }
            }

            // Dust pickups: bursts at shards that disappeared this snapshot.
            if same_round
                && snap.phase == Phase::Playing
                && prev.dusts.len() > snap.dusts.len()
                && prev.dusts.len() - snap.dusts.len() <= 2
            {
                for old in &prev.dusts {
                    let still_there = snap
                        .dusts
                        .iter()
                        .any(|d| (d[0] - old[0]).abs() < 0.02 && (d[1] - old[1]).abs() < 0.02);
                    if !still_there {
                        let pos = vec2(old[0], old[1]);
                        self.burst(pos, Vec2::ZERO, AMBER, 7, 1.9, 0.36, 0.04);
                        self.shock(pos, 0.06, 0.46, 0.30, 0.026, AMBER);
                    }
                }
            }

            if prev.phase == Phase::Playing && snap.phase == Phase::RoundOver && snap.winner >= 0 {
                let winner = snap.winner as usize;
                if winner < 4 {
                    let w = snap.players[winner];
                    let color = player_color(winner);
                    self.shock(vec2(w.x, w.y), 0.10, 2.7, 0.82, 0.06, color);
                    self.burst(vec2(w.x, w.y), Vec2::ZERO, color, 20, 3.2, 0.65, 0.05);
                    self.shake = self.shake.max(0.085);
                }
            }
        }
        self.prev = Some(snap.clone());
    }

    /// Draw the arena in world space. A tall screen shows more empty space at
    /// the sides, so the arena stays centred and readable on every phone.
    pub fn draw_world(&self, snap: &Snapshot, time: f32, local_slot: Option<usize>, ui: &Ui) {
        let aspect = (ui.w / ui.h).max(0.5);
        let view_h = 8.5;
        let view_w = view_h * aspect;
        let shake_x = (time * 71.0).sin() * self.shake;
        let shake_y = (time * 93.0).cos() * self.shake * 0.75;
        push_camera_state();
        let camera = Camera2D::from_display_rect(Rect::new(
            -view_w * 0.5 + shake_x,
            -view_h * 0.5 + shake_y,
            view_w,
            view_h,
        ));
        set_camera(&camera);
        self.draw_world_space(snap, time, local_slot);
        pop_camera_state();
        set_default_camera();
    }

    fn draw_world_space(&self, snap: &Snapshot, time: f32, local_slot: Option<usize>) {
        let arena = snap.arena.clamp(0.5, 4.0);
        let in_play = snap.phase == Phase::Playing;
        let storm = ((snap.round_time - STORM_HOLD) / STORM_DURATION).clamp(0.0, 1.0);
        let pulse = 0.5 + 0.5 * (time * 5.5).sin();
        let storm_mix = if in_play {
            (0.20 + storm * 0.68 + 0.07 * pulse).clamp(0.0, 1.0)
        } else if snap.phase == Phase::Lobby {
            0.0
        } else {
            0.25
        };
        let ring_col = mix(CYAN, HOT, storm_mix);

        // Halo outside the platform.
        for (extra, a) in [(0.38, 0.028), (0.23, 0.045), (0.11, 0.075)] {
            draw_poly(0.0, 0.0, 56, arena + extra, 0.0, alpha(ring_col, a));
        }

        // Platform disc.
        draw_poly(0.0, 0.0, 72, arena, 0.0, Color::new(0.026, 0.036, 0.102, 0.97));
        draw_poly(0.0, 0.0, 64, arena * 0.84, 0.0, alpha(Color::new(0.075, 0.105, 0.27, 1.0), 0.42));
        draw_poly(0.0, 0.0, 56, arena * 0.54, 0.0, alpha(CYAN, 0.030));
        draw_poly(0.0, 0.0, 48, arena * 0.24, 0.0, alpha(CYAN, 0.030));

        // Grid: spokes that rotate slowly and a few concentric rings.
        for i in 0..12 {
            let angle = i as f32 * std::f32::consts::TAU / 12.0 + time * 0.03;
            let (sn, cs) = angle.sin_cos();
            draw_line(
                cs * arena * 0.20,
                sn * arena * 0.20,
                cs * arena * 0.94,
                sn * arena * 0.94,
                if i % 3 == 0 { 0.018 } else { 0.010 },
                alpha(CYAN, if i % 3 == 0 { 0.085 } else { 0.048 }),
            );
        }
        for mul in [0.34, 0.56, 0.76] {
            draw_poly_lines(0.0, 0.0, 72, arena * mul, 0.0, 0.013, alpha(CYAN, 0.075));
        }

        // Neon rim with layered glow.
        draw_poly_lines(0.0, 0.0, 96, arena + 0.045, 0.0, 0.10, alpha(ring_col, 0.17));
        draw_poly_lines(0.0, 0.0, 96, arena, 0.0, 0.050, alpha(ring_col, 0.96));
        draw_poly_lines(0.0, 0.0, 96, arena + 0.032, 0.0, 0.018, alpha(mix(ring_col, ICE, 0.55), 0.55));
        draw_poly_lines(0.0, 0.0, 96, arena - 0.060, 0.0, 0.012, alpha(CYAN, 0.34));

        // Rim ticks.
        for i in 0..56 {
            let major = i % 4 == 0;
            let angle = i as f32 * std::f32::consts::TAU / 56.0 + time * 0.05;
            let (sn, cs) = angle.sin_cos();
            let r0 = arena + 0.09;
            let r1 = r0 + if major { 0.12 } else { 0.045 };
            draw_line(
                cs * r0,
                sn * r0,
                cs * r1,
                sn * r1,
                if major { 0.028 } else { 0.013 },
                alpha(ring_col, if major { 0.66 } else { 0.32 }),
            );
        }

        // Three tiny satellites orbiting outside the rim.
        for i in 0..3 {
            let angle = time * 0.22 + i as f32 * std::f32::consts::TAU / 3.0;
            let pos = vec2(angle.cos(), angle.sin()) * (arena + 0.23);
            draw_poly(pos.x, pos.y, 20, 0.09, 0.0, alpha(CYAN, 0.10));
            draw_poly(pos.x, pos.y, 16, 0.038, 0.0, alpha(ICE, 0.85));
        }

        // Danger threshold just outside the rim during play.
        if in_play {
            let warning = if snap.arena <= ARENA_START - 0.02 || snap.round_time > STORM_HOLD - 3.0 {
                0.11 + 0.08 * pulse
            } else {
                0.045
            };
            draw_poly_lines(0.0, 0.0, 96, arena + 0.30, 0.0, 0.018, alpha(HOT, warning));
        }

        // Light shards on the field.
        for dust in &snap.dusts {
            let pos = vec2(dust[0], dust[1]);
            let phase = dust[0] * 2.1 + dust[1] * 3.7;
            let beat = 0.5 + 0.5 * (time * 3.2 + phase).sin();
            draw_poly(pos.x, pos.y, 32, 0.30 + 0.03 * beat, 0.0, alpha(AMBER, 0.045));
            draw_poly(pos.x, pos.y, 28, 0.18, 0.0, alpha(AMBER, 0.10));
            draw_poly_lines(pos.x, pos.y, 30, 0.19 + 0.025 * beat, 0.0, 0.018, alpha(AMBER, 0.45));
            draw_poly(pos.x, pos.y, 4, 0.115, 55.0 + time * 75.0 + phase * 30.0, Color::new(1.0, 0.92, 0.62, 1.0));
            draw_poly(pos.x, pos.y, 4, 0.050, 55.0 + time * 75.0 + phase * 30.0, Color::new(1.0, 0.99, 0.90, 1.0));
            for k in 0..4 {
                let angle = time * 2.3 + k as f32 * std::f32::consts::FRAC_PI_2 + phase;
                let orbit = 0.155 + 0.035 * (time * 3.0 + k as f32).sin();
                draw_poly(pos.x + angle.cos() * orbit, pos.y + angle.sin() * orbit, 12, 0.022, 0.0, alpha(AMBER, 0.9));
            }
        }

        // Trails.
        for slot in 0..4 {
            let trail = &self.trails[slot];
            if trail.len() < 2 {
                continue;
            }
            let color = player_color(slot);
            let dashing = snap.players[slot].dash_t > 0.05;
            let count = trail.len();
            for i in 0..(count - 1) {
                let t = (i + 1) as f32 / count as f32;
                let a = trail[i];
                let b = trail[i + 1];
                let thickness = 0.012 + 0.055 * t * t * if dashing { 1.35 } else { 1.0 };
                let c = if dashing { mix(color, ICE, 0.35 * t) } else { color };
                draw_line(a.x, a.y, b.x, b.y, thickness, alpha(c, 0.05 + 0.48 * t * t));
            }
        }

        // Shock rings.
        for ring in &self.rings {
            let frac = (ring.life / ring.max_life).clamp(0.0, 1.0);
            let k = 1.0 - frac;
            let eased = 1.0 - (1.0 - k).powi(3);
            let radius = ring.radius + (ring.target - ring.radius) * eased;
            draw_poly_lines(
                ring.pos.x,
                ring.pos.y,
                56,
                radius,
                0.0,
                ring.thickness * (0.35 + 0.65 * frac),
                alpha(ring.color, ring.color.a * frac * frac),
            );
        }

        // Particles behind the player cores.
        for p in &self.particles {
            let frac = (p.life / p.max_life).clamp(0.0, 1.0);
            let radius = p.size * (0.55 + 0.45 * frac);
            draw_poly(p.pos.x, p.pos.y, 10, radius, 0.0, alpha(p.color, p.color.a * frac.powf(0.7)));
        }

        // Players.
        let show_players = snap.phase != Phase::Lobby;
        for slot in 0..4 {
            let p = snap.players[slot];
            if p.kind == KIND_EMPTY {
                continue;
            }
            if !p.alive && show_players {
                continue;
            }
            let pos = vec2(p.x, p.y);
            let color = player_color(slot);
            let dashing = p.dash_t > 0.05;
            let light = mix(color, ICE, 0.50);

            // Soft glow stack.
            for (r, a) in [(0.54, 0.035), (0.40, 0.065), (0.31, 0.10)] {
                draw_poly(pos.x, pos.y, 36, r * if dashing { 1.12 } else { 1.0 }, 0.0, alpha(color, a));
            }
            if dashing {
                draw_poly(pos.x, pos.y, 36, 0.62, 0.0, alpha(light, 0.07));
            }

            // Local player halo.
            if local_slot == Some(slot) && show_players {
                let r = 0.365 + 0.018 * (time * 5.0).sin();
                draw_arc(pos.x, pos.y, 30, r, time * 95.0, 0.024, 140.0, alpha(color, 0.82));
                draw_arc(pos.x, pos.y, 30, r, time * 95.0 + 180.0, 0.015, 80.0, alpha(ICE, 0.42));
            }

            // Hex frame.
            draw_poly_lines(pos.x, pos.y, 6, 0.248, time * 42.0 + slot as f32 * 23.0, 0.022, alpha(color, 0.68));

            // Body.
            draw_poly(pos.x, pos.y, 36, 0.198, 0.0, alpha(color, 0.96));
            draw_poly(pos.x, pos.y, 36, 0.148, 0.0, Color::new(0.025, 0.033, 0.088, 1.0));
            draw_poly(pos.x, pos.y, 32, 0.094, 0.0, alpha(light, 0.95));
            draw_poly(pos.x, pos.y, 28, 0.046, 0.0, Color::new(0.98, 0.99, 1.0, 1.0));

            // Charge arc. It sits just outside the hex so it never hides the core.
            if show_players {
                let charge = p.charge.clamp(0.0, 1.0);
                if charge > 0.015 {
                    let full = charge >= 0.985;
                    let pulse_w = if full { 0.036 + 0.012 * (time * 7.0).sin() } else { 0.026 };
                    let arc_col = if full {
                        mix(color, ICE, 0.55 + 0.25 * (time * 7.0).sin())
                    } else {
                        alpha(color, 0.86)
                    };
                    draw_arc(pos.x, pos.y, 32, 0.285, -90.0, pulse_w, 360.0 * charge, arc_col);
                    if full {
                        draw_poly_lines(pos.x, pos.y, 36, 0.35 + 0.02 * (time * 7.0).sin(), 0.0, 0.014, alpha(light, 0.40));
                    }
                }
            }

            // Dash streaks opposite the velocity.
            if dashing {
                let vel = vec2(p.vx, p.vy);
                let speed = vel.length();
                if speed > 0.01 {
                    let dir = vel / speed;
                    let perp = vec2(-dir.y, dir.x);
                    for k in -1..=1 {
                        let off = perp * k as f32 * 0.08;
                        let start = pos - dir * 0.22 + off;
                        let end = pos - dir * (0.52 + 0.06 * (time * 40.0 + k as f32).sin().abs()) + off * 0.5;
                        draw_line(start.x, start.y, end.x, end.y, 0.034, alpha(ICE, 0.48));
                    }
                }
            }

            // A small crown diamond marks the one closest to a round win?
            // Kept off the orb: the HUD already shows round pips clearly.
        }
    }
}

/// Format a float as `m:ss` for round timers.
pub fn clock(seconds: f32) -> String {
    let secs = seconds.max(0.0).ceil() as u32;
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// Text for the top timer during a round.
pub fn storm_status(snap: &Snapshot) -> String {
    if snap.phase != Phase::Playing {
        return String::new();
    }
    if snap.round_time < STORM_HOLD {
        format!("BADAI MENYUSUT  {}", clock(STORM_HOLD - snap.round_time))
    } else if snap.round_time < STORM_HOLD + STORM_DURATION {
        format!("BADAI AKTIF  {}", clock(STORM_HOLD + STORM_DURATION - snap.round_time))
    } else {
        "BADAI KRITIS".to_owned()
    }
}
