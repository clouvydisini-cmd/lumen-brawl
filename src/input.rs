//! Turns raw mouse/touch/keyboard events into design-space pointers, and
//! implements the on-screen joystick plus dash button used during a round.

use macroquad::input::{get_char_pressed, touches, TouchPhase};
use macroquad::prelude::*;

use lumen_brawl::game::{PlayerInput, DASH_COST};
use lumen_brawl::protocol::{NetPlayer, Phase};

use crate::art::{alpha, mix, player_color, Align, Art, Face, Pointer, PointerPhase, Ui, BG, CYAN, DIM, ICE};

pub const JOY_RADIUS: f32 = 86.0;
const JOY_KNOB_TRAVEL: f32 = 62.0;
const DASH_RADIUS: f32 = 68.0;
const DASH_HIT_RADIUS: f32 = 82.0;

pub struct FrameInput {
    pub pointers: Vec<Pointer>,
    pub chars: Vec<char>,
    pub keys_axis: [f32; 2],
    pub space_dash: bool,
    pub backspace: bool,
    pub enter: bool,
    pub back: bool,
}

pub fn collect_input(ui: &Ui) -> FrameInput {
    let mut pointers = Vec::new();
    if cfg!(target_os = "android") {
        for touch in touches() {
            let phase = match touch.phase {
                TouchPhase::Started => PointerPhase::Started,
                TouchPhase::Moved => PointerPhase::Moved,
                TouchPhase::Stationary => PointerPhase::Stationary,
                TouchPhase::Ended => PointerPhase::Ended,
                TouchPhase::Cancelled => PointerPhase::Cancelled,
            };
            pointers.push(Pointer {
                id: touch.id,
                pos: touch.position / ui.s,
                phase,
            });
        }
    } else {
        let (mx, my) = mouse_position();
        let phase = if is_mouse_button_pressed(MouseButton::Left) {
            Some(PointerPhase::Started)
        } else if is_mouse_button_down(MouseButton::Left) {
            Some(PointerPhase::Stationary)
        } else if is_mouse_button_released(MouseButton::Left) {
            Some(PointerPhase::Ended)
        } else {
            None
        };
        if let Some(phase) = phase {
            pointers.push(Pointer {
                id: 0,
                pos: vec2(mx, my) / ui.s,
                phase,
            });
        }
    }

    let mut chars = Vec::new();
    while let Some(ch) = get_char_pressed() {
        chars.push(ch);
    }

    let mut axis = Vec2::ZERO;
    if is_key_down(KeyCode::A) || is_key_down(KeyCode::Left) {
        axis.x -= 1.0;
    }
    if is_key_down(KeyCode::D) || is_key_down(KeyCode::Right) {
        axis.x += 1.0;
    }
    if is_key_down(KeyCode::W) || is_key_down(KeyCode::Up) {
        axis.y += 1.0;
    }
    if is_key_down(KeyCode::S) || is_key_down(KeyCode::Down) {
        axis.y -= 1.0;
    }

    FrameInput {
        pointers,
        chars,
        keys_axis: [axis.x, axis.y],
        space_dash: is_key_pressed(KeyCode::Space),
        backspace: is_key_pressed(KeyCode::Backspace),
        enter: is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter),
        back: is_key_pressed(KeyCode::Escape),
    }
}

fn apply_deadzone(axis: Vec2, deadzone: f32) -> Vec2 {
    let mag = axis.length();
    if mag <= deadzone {
        Vec2::ZERO
    } else {
        axis / mag * ((mag - deadzone) / (1.0 - deadzone)).min(1.0)
    }
}

fn limit_len(v: Vec2, max_len: f32) -> Vec2 {
    let len = v.length();
    if len > max_len && len > 0.0001 {
        v / len * max_len
    } else {
        v
    }
}

/// Stateful touch controls: one finger drives the floating joystick, any new
/// tap on the dash disc fires a dash. Keyboard (WASD + Space) also works on PC.
pub struct Controls {
    joy_id: Option<u64>,
    origin: Vec2,
    pos: Vec2,
}

impl Controls {
    pub fn new(ui: &Ui) -> Self {
        let origin = Self::default_joy(ui);
        Self {
            joy_id: None,
            origin,
            pos: origin,
        }
    }

    pub fn cancel(&mut self) {
        self.joy_id = None;
    }

    fn default_joy(ui: &Ui) -> Vec2 {
        vec2(140.0, ui.h - 132.0)
    }

    fn dash_center(ui: &Ui) -> Vec2 {
        vec2(ui.w - 132.0, ui.h - 132.0)
    }

    pub fn sample(&mut self, ui: &Ui, input: &FrameInput, phase: Phase) -> PlayerInput {
        if phase != Phase::Playing {
            self.joy_id = None;
            return PlayerInput::default();
        }

        if let Some(id) = self.joy_id {
            match input.pointers.iter().find(|p| p.id == id) {
                Some(p) if !matches!(p.phase, PointerPhase::Ended | PointerPhase::Cancelled) => {
                    self.pos = p.pos;
                }
                _ => self.joy_id = None,
            }
        }
        if self.joy_id.is_none() {
            for p in &input.pointers {
                if p.started()
                    && p.pos.x < ui.w * 0.46
                    && p.pos.y > 130.0
                    && p.pos.distance(Self::dash_center(ui)) > DASH_HIT_RADIUS + 6.0
                {
                    self.joy_id = Some(p.id);
                    self.origin = p.pos;
                    self.pos = p.pos;
                    break;
                }
            }
        }

        let mut axis = Vec2::ZERO;
        if self.joy_id.is_some() {
            let raw = (self.pos - self.origin) / JOY_RADIUS;
            axis = apply_deadzone(vec2(raw.x, -raw.y), 0.14);
        } else {
            let keys = vec2(input.keys_axis[0], input.keys_axis[1]);
            if keys.length_squared() > 0.01 {
                axis = keys.normalize();
            }
        }

        let dash = input.space_dash
            || input
                .pointers
                .iter()
                .any(|p| p.started() && p.pos.distance(Self::dash_center(ui)) <= DASH_HIT_RADIUS);

        PlayerInput::from_axis(axis, dash)
    }

    pub fn draw(&self, art: &Art, ui: &Ui, local_slot: Option<usize>, local: Option<NetPlayer>, time: f32) {
        // ---- Floating joystick ----
        let active = self.joy_id.is_some();
        let center = if active { self.origin } else { Self::default_joy(ui) };
        art.ui_circle(ui, center.x, center.y, JOY_RADIUS + 8.0, alpha(CYAN, 0.025));
        art.ui_circle(ui, center.x, center.y, JOY_RADIUS, alpha(BG, if active { 0.42 } else { 0.24 }));
        art.ui_ring(ui, center.x, center.y, JOY_RADIUS, 2.2, alpha(CYAN, if active { 0.58 } else { 0.26 }));
        art.ui_ring(ui, center.x, center.y, JOY_RADIUS - 15.0, 1.0, alpha(CYAN, 0.13));
        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let dir = vec2(dx, dy);
            let a = center + dir * (JOY_RADIUS - 26.0);
            let b = center + dir * (JOY_RADIUS - 12.0);
            art.line(ui, a.x, a.y, b.x, b.y, 2.0, alpha(CYAN, if active { 0.55 } else { 0.24 }));
        }
        let offset = if active {
            limit_len(self.pos - center, JOY_KNOB_TRAVEL)
        } else {
            Vec2::ZERO
        };
        let knob = center + offset;
        art.ui_circle(ui, knob.x, knob.y, 36.0, alpha(CYAN, if active { 0.22 } else { 0.075 }));
        art.ui_ring(ui, knob.x, knob.y, 34.0, 2.4, alpha(mix(CYAN, ICE, 0.4), if active { 0.92 } else { 0.36 }));
        art.ui_circle(ui, knob.x, knob.y, 7.0, alpha(ICE, if active { 0.85 } else { 0.28 }));
        art.tracked(
            ui,
            "GERAK",
            center.x,
            center.y + JOY_RADIUS + 9.0,
            14.0,
            alpha(DIM, 0.72),
            Face::Semi,
            1.6,
            Align::Center,
        );

        // ---- Dash button ----
        let c = Self::dash_center(ui);
        let slot = local_slot.unwrap_or(0);
        let color = player_color(slot);
        let charge = local.map(|p| p.charge.clamp(0.0, 1.0)).unwrap_or(0.0);
        let alive = local.map(|p| p.alive).unwrap_or(true);
        let full = charge >= DASH_COST - 0.02 && alive;
        let beat = 0.5 + 0.5 * (time * 6.0).sin();

        if full {
            art.ui_circle(ui, c.x, c.y, DASH_RADIUS + 16.0, alpha(color, 0.05 + 0.035 * beat));
            art.ui_circle(ui, c.x, c.y, DASH_RADIUS + 7.0, alpha(color, 0.08 + 0.04 * beat));
        }
        art.ui_circle(ui, c.x, c.y, DASH_RADIUS, alpha(BG, 0.58));
        art.ui_ring(
            ui,
            c.x,
            c.y,
            DASH_RADIUS,
            3.0,
            alpha(color, if full { 0.92 } else { 0.36 }),
        );
        if charge > 0.01 {
            art.ui_arc(
                ui,
                c.x,
                c.y,
                DASH_RADIUS - 8.0,
                6.0,
                -90.0,
                360.0 * charge,
                if full { mix(color, ICE, 0.55) } else { alpha(color, 0.86) },
            );
        }
        art.ui_circle(ui, c.x, c.y, DASH_RADIUS - 18.0, alpha(color, if full { 0.15 + 0.05 * beat } else { 0.04 }));

        let cx = c.x;
        let cy = c.y - 9.0;
        let bolt = if !alive {
            alpha(DIM, 0.25)
        } else if full {
            Color::new(0.99, 1.0, 1.0, 1.0)
        } else {
            alpha(DIM, 0.60)
        };
        draw_triangle(
            vec2((cx + 12.0) * ui.s, (cy - 26.0) * ui.s),
            vec2((cx - 22.0) * ui.s, (cy + 4.0) * ui.s),
            vec2((cx + 1.0) * ui.s, (cy + 4.0) * ui.s),
            bolt,
        );
        draw_triangle(
            vec2((cx - 10.0) * ui.s, (cy + 28.0) * ui.s),
            vec2((cx + 22.0) * ui.s, (cy - 4.0) * ui.s),
            vec2((cx - 1.0) * ui.s, (cy - 4.0) * ui.s),
            bolt,
        );
        draw_rectangle((cx - 2.8) * ui.s, (cy - 5.0) * ui.s, 5.6 * ui.s, 9.0 * ui.s, bolt);

        art.tracked(
            ui,
            "DASH",
            cx,
            c.y + 24.0,
            15.0,
            if full { ICE } else { alpha(DIM, 0.82) },
            Face::Bold,
            1.8,
            Align::Center,
        );
        let sub = if !alive {
            "GUGUR".to_owned()
        } else if full {
            "SIAP".to_owned()
        } else {
            format!("{}%", (charge * 100.0).round() as i32)
        };
        art.tracked(
            ui,
            &sub,
            cx,
            c.y + DASH_RADIUS + 7.0,
            14.0,
            if full { alpha(color, 0.95) } else { alpha(DIM, 0.8) },
            Face::Semi,
            1.4,
            Align::Center,
        );
    }
}
