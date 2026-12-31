//! Authoritative simulation for Lumen Brawl.
//!
//! One `Game` runs on the host (or in solo mode) at a fixed 60 Hz. Clients
//! never simulate: they only send input and render snapshots from the host.

use macroquad::math::{vec2, Vec2};

use crate::protocol::{
    NetPlayer, Phase, Snapshot, DEFAULT_TARGET, KIND_BOT, KIND_EMPTY, KIND_HUMAN, MAX_PLAYERS,
};

pub const TICK: f32 = 1.0 / 60.0;

pub const ROUNDS_TO_WIN: u8 = 3;
pub const ARENA_START: f32 = 3.15;
pub const ARENA_END: f32 = 1.50;
pub const STORM_HOLD: f32 = 14.0;
pub const STORM_DURATION: f32 = 36.0;
pub const ROUND_MAX_TIME: f32 = 70.0;

pub const PLAYER_RADIUS: f32 = 0.20;
pub const DASH_COST: f32 = 1.0;
pub const DASH_TIME: f32 = 0.24;
pub const DASH_COOLDOWN: f32 = 0.24;
pub const DASH_SPEED: f32 = 10.5;
pub const CHARGE_START: f32 = 0.55;
pub const CHARGE_REGEN: f32 = 0.05;
pub const DUST_CHARGE: f32 = 0.36;
pub const DASH_KNOCK_BASE: f32 = 6.4;
pub const DASH_KNOCK_SPEED: f32 = 0.62;
pub const DASH_CHARGE_LOSS: f32 = 0.18;
pub const ELIM_MARGIN: f32 = 0.30;

const MOVE_ACCEL: f32 = 22.0;
const MOVE_DAMP: f32 = 3.8;
const DASH_DAMP: f32 = 2.4;
const MAX_SPEED: f32 = 5.3;
const MAX_KNOCK_SPEED: f32 = 14.0;
const BUMP_RESTITUTION: f32 = 0.92;
const STORM_PULL: f32 = 6.5;
const MAX_DUSTS_ON_FIELD: usize = 4;
const DUST_PICKUP_RADIUS: f32 = 0.44;

pub const COUNTDOWN_LEN: f32 = 2.6;
pub const ROUND_OVER_LEN: f32 = 2.8;
pub const MATCH_OVER_LEN: f32 = 5.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerInput {
    pub axis: [f32; 2],
    pub dash: bool,
}

impl PlayerInput {
    pub fn from_axis(axis: Vec2, dash: bool) -> Self {
        let mut v = axis;
        if v.length_squared() > 1.0 {
            v = v.normalize();
        }
        if !v.x.is_finite() || !v.y.is_finite() {
            v = Vec2::ZERO;
        }
        Self { axis: [v.x, v.y], dash }
    }

    pub fn axis_vec(&self) -> Vec2 {
        vec2(self.axis[0], self.axis[1])
    }
}

#[derive(Clone, Copy, Debug)]
struct Player {
    kind: u8,
    alive: bool,
    round_wins: u8,
    pos: Vec2,
    vel: Vec2,
    charge: f32,
    dash_t: f32,
    dash_cd: f32,
    dash_hit: [bool; MAX_PLAYERS],
    aim: Vec2,
    input: PlayerInput,
    bot_wobble: f32,
}

impl Player {
    fn empty() -> Self {
        Self {
            kind: KIND_EMPTY,
            alive: false,
            round_wins: 0,
            pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            charge: 0.0,
            dash_t: 0.0,
            dash_cd: 0.0,
            dash_hit: [false; MAX_PLAYERS],
            aim: Vec2::ZERO,
            input: PlayerInput::default(),
            bot_wobble: 0.0,
        }
    }

    fn new(kind: u8, wobble: f32) -> Self {
        let mut player = Self::empty();
        player.kind = kind;
        player.alive = true;
        player.charge = CHARGE_START;
        player.bot_wobble = wobble;
        player
    }

    fn active(&self) -> bool {
        self.kind != KIND_EMPTY
    }
}

#[derive(Clone, Copy, Debug)]
struct Dust {
    pos: Vec2,
}

#[derive(Clone, Copy, Debug)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }

    fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

#[derive(Clone)]
pub struct Game {
    phase: Phase,
    phase_t: f32,
    round: u8,
    round_time: f32,
    arena: f32,
    target_rounds: u8,
    winner: i8,
    tick: u32,
    players: [Player; MAX_PLAYERS],
    dusts: Vec<Dust>,
    dust_timer: f32,
    rng: Rng,
    match_decided: bool,
}

impl Game {
    fn blank(seed: u64) -> Self {
        Self {
            phase: Phase::Lobby,
            phase_t: 0.0,
            round: 0,
            round_time: 0.0,
            arena: ARENA_START,
            target_rounds: DEFAULT_TARGET,
            winner: -1,
            tick: 0,
            players: [Player::empty(); MAX_PLAYERS],
            dusts: Vec::new(),
            dust_timer: 1.2,
            rng: Rng::new(seed),
            match_decided: false,
        }
    }

    /// Host side of a hotspot match: slot 0 is the local human; all other slots
    /// start empty and are filled by clients that join during the lobby.
    pub fn new_host(seed: u64) -> Self {
        let mut game = Self::blank(seed);
        game.players[0] = Player::new(KIND_HUMAN, 0.0);
        game.layout_lobby();
        game
    }

    /// Single player against three bots. Bots keep their slots between matches.
    pub fn new_solo(seed: u64) -> Self {
        let mut game = Self::blank(seed);
        game.players[0] = Player::new(KIND_HUMAN, 0.0);
        for slot in 1..MAX_PLAYERS {
            game.players[slot] = Player::new(KIND_BOT, slot as f32);
        }
        game.layout_lobby();
        game
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn phase_t(&self) -> f32 {
        self.phase_t
    }

    pub fn round(&self) -> u8 {
        self.round
    }

    pub fn arena(&self) -> f32 {
        self.arena
    }

    pub fn winner(&self) -> i8 {
        self.winner
    }

    pub fn target_rounds(&self) -> u8 {
        self.target_rounds
    }

    pub fn find_free_slot(&self) -> Option<usize> {
        (0..MAX_PLAYERS).find(|&slot| self.players[slot].kind == KIND_EMPTY)
    }

    pub fn join_player(&mut self, slot: usize) -> bool {
        if slot >= MAX_PLAYERS || self.phase != Phase::Lobby || self.players[slot].active() {
            return false;
        }
        self.players[slot] = Player::new(KIND_HUMAN, 0.0);
        self.layout_lobby();
        true
    }

    pub fn remove_player(&mut self, slot: usize) {
        if slot >= MAX_PLAYERS || !self.players[slot].active() {
            return;
        }
        let was_alive = self.players[slot].alive;
        self.players[slot] = Player::empty();
        match self.phase {
            Phase::Lobby => self.layout_lobby(),
            Phase::Playing if was_alive => {
                if self.active_count() < 2 {
                    self.enter_lobby();
                } else {
                    self.check_round_end();
                }
            }
            _ => {}
        }
    }

    pub fn human_count(&self) -> usize {
        self.players
            .iter()
            .filter(|p| p.kind == KIND_HUMAN)
            .count()
    }

    pub fn active_count(&self) -> usize {
        self.players.iter().filter(|p| p.active()).count()
    }

    /// Merge an input sample into the player's pending input. `dash` is sticky
    /// until the next simulation tick consumes it, so a quick tap between two
    /// ticks is never lost.
    pub fn set_input(&mut self, slot: usize, input: PlayerInput) {
        if slot >= MAX_PLAYERS || self.players[slot].kind != KIND_HUMAN {
            return;
        }
        let clean = PlayerInput::from_axis(input.axis_vec(), input.dash);
        self.players[slot].input.axis = clean.axis;
        self.players[slot].input.dash |= clean.dash;
    }

    pub fn start_match(&mut self) -> bool {
        if self.phase != Phase::Lobby && self.phase != Phase::MatchOver {
            return false;
        }
        if self.active_count() < 2 {
            return false;
        }
        for player in &mut self.players {
            player.round_wins = 0;
        }
        self.match_decided = false;
        self.winner = -1;
        self.round = 1;
        self.begin_countdown();
        true
    }

    fn begin_countdown(&mut self) {
        self.phase = Phase::Countdown;
        self.phase_t = COUNTDOWN_LEN;
        self.reset_round();
    }

    fn enter_lobby(&mut self) {
        self.phase = Phase::Lobby;
        self.phase_t = 0.0;
        self.round = 0;
        self.round_time = 0.0;
        self.arena = ARENA_START;
        self.winner = -1;
        self.match_decided = false;
        for player in &mut self.players {
            player.round_wins = 0;
        }
        self.layout_lobby();
    }

    fn layout_lobby(&mut self) {
        self.dusts.clear();
        self.round_time = 0.0;
        self.arena = ARENA_START;
        self.winner = -1;
        let active: Vec<usize> = (0..MAX_PLAYERS).filter(|&s| self.players[s].active()).collect();
        let count = active.len().max(1) as f32;
        for (order, slot) in active.into_iter().enumerate() {
            let angle = std::f32::consts::FRAC_PI_2 + order as f32 * std::f32::consts::TAU / count;
            let pos = vec2(angle.cos(), angle.sin()) * (ARENA_START * 0.58);
            let player = &mut self.players[slot];
            player.alive = true;
            player.pos = pos;
            player.vel = Vec2::ZERO;
            player.charge = CHARGE_START;
            player.dash_t = 0.0;
            player.dash_cd = 0.0;
            player.dash_hit = [false; MAX_PLAYERS];
            player.aim = (-pos).normalize_or_zero();
            player.input = PlayerInput::default();
        }
    }

    fn reset_round(&mut self) {
        self.arena = ARENA_START;
        self.round_time = 0.0;
        self.winner = -1;
        self.dusts.clear();
        self.dust_timer = 1.1;
        let active: Vec<usize> = (0..MAX_PLAYERS).filter(|&s| self.players[s].active()).collect();
        let count = active.len().max(1) as f32;
        for (order, slot) in active.into_iter().enumerate() {
            let angle = std::f32::consts::FRAC_PI_2 + order as f32 * std::f32::consts::TAU / count;
            let pos = vec2(angle.cos(), angle.sin()) * (ARENA_START * 0.60);
            let player = &mut self.players[slot];
            player.alive = true;
            player.pos = pos;
            player.vel = Vec2::ZERO;
            player.charge = CHARGE_START;
            player.dash_t = 0.0;
            player.dash_cd = 0.0;
            player.dash_hit = [false; MAX_PLAYERS];
            player.aim = (-pos).normalize_or_zero();
            player.input = PlayerInput::default();
        }
        for slot in 0..MAX_PLAYERS {
            if !self.players[slot].active() {
                self.players[slot] = Player::empty();
            }
        }
        for _ in 0..3 {
            self.spawn_dust();
        }
    }

    /// Advance the authoritative simulation by one fixed step.
    pub fn tick(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        self.tick = self.tick.wrapping_add(1);
        match self.phase {
            Phase::Lobby => {}
            Phase::Countdown => {
                if self.active_count() < 2 {
                    self.enter_lobby();
                    return;
                }
                self.phase_t -= dt;
                if self.phase_t <= 0.0 {
                    self.phase = Phase::Playing;
                    self.phase_t = 0.0;
                }
            }
            Phase::Playing => self.simulate_playing(dt),
            Phase::RoundOver => {
                self.phase_t -= dt;
                if self.phase_t <= 0.0 {
                    if self.match_decided {
                        self.phase = Phase::MatchOver;
                        self.phase_t = MATCH_OVER_LEN;
                    } else {
                        self.round = self.round.saturating_add(1);
                        self.begin_countdown();
                    }
                }
            }
            Phase::MatchOver => {
                self.phase_t -= dt;
                if self.phase_t <= 0.0 {
                    self.enter_lobby();
                }
            }
        }
    }

    fn simulate_playing(&mut self, dt: f32) {
        if self.active_count() < 2 {
            self.enter_lobby();
            return;
        }
        self.round_time += dt;
        let shrink = ((self.round_time - STORM_HOLD) / STORM_DURATION).clamp(0.0, 1.0);
        self.arena = ARENA_START + (ARENA_END - ARENA_START) * shrink;

        self.feed_bots();

        self.dust_timer -= dt;
        if self.dust_timer <= 0.0 {
            self.spawn_dust();
            self.dust_timer = self.rng.range(1.4, 2.3);
        }
        self.keep_dusts_in_arena();

        for slot in 0..MAX_PLAYERS {
            self.update_player(slot, dt);
        }
        self.resolve_collisions();
        self.apply_storm(dt);
        self.collect_dust();

        if self.round_time >= ROUND_MAX_TIME {
            self.collapse_storm();
        }
        self.check_round_end();
    }

    fn update_player(&mut self, slot: usize, dt: f32) {
        let mut p = self.players[slot];
        if !p.active() || !p.alive {
            p.input.dash = false;
            self.players[slot] = p;
            return;
        }

        let axis = PlayerInput::from_axis(p.input.axis_vec(), false).axis_vec();
        if axis.length_squared() > 0.03 {
            p.aim = axis.normalize();
        }

        let wants_dash = p.input.dash;
        p.input.dash = false;
        if wants_dash && p.charge >= DASH_COST - 0.0001 && p.dash_cd <= 0.0 && p.dash_t <= 0.0 {
            let mut dir = p.aim;
            if dir.length_squared() < 0.01 {
                dir = (-p.pos).normalize_or_zero();
            }
            if dir.length_squared() < 0.01 {
                dir = vec2(1.0, 0.0);
            }
            let dir = dir.normalize();
            p.dash_t = DASH_TIME;
            p.dash_cd = DASH_TIME + DASH_COOLDOWN;
            p.charge = 0.0;
            p.dash_hit = [false; MAX_PLAYERS];
            p.vel = dir * DASH_SPEED;
            p.aim = dir;
        } else if wants_dash && p.charge < DASH_COST {
            // Not enough light yet. The renderer still flashes the empty gauge
            // when the local player tries, so no state changes here.
        }

        let accel = if p.kind == KIND_BOT { MOVE_ACCEL * 0.92 } else { MOVE_ACCEL };
        p.vel += axis * accel * dt;
        let damping = if p.dash_t > 0.0 { DASH_DAMP } else { MOVE_DAMP };
        p.vel *= 1.0 / (1.0 + damping * dt);
        if p.dash_t > 0.0 {
            p.dash_t = (p.dash_t - dt).max(0.0);
            if p.dash_t == 0.0 {
                p.vel = limit_speed(p.vel, MAX_SPEED);
            }
        }
        p.dash_cd = (p.dash_cd - dt).max(0.0);
        p.charge = (p.charge + CHARGE_REGEN * dt).min(1.0);
        p.pos += p.vel * dt;
        p.vel = limit_speed(p.vel, MAX_KNOCK_SPEED);
        self.players[slot] = p;
    }

    fn resolve_collisions(&mut self) {
        let min_dist = PLAYER_RADIUS * 2.0;
        for i in 0..MAX_PLAYERS {
            for j in (i + 1)..MAX_PLAYERS {
                if !self.players[i].alive || !self.players[j].alive {
                    continue;
                }
                let mut a = self.players[i];
                let mut b = self.players[j];
                let delta = b.pos - a.pos;
                let dist = delta.length();
                if dist >= min_dist {
                    continue;
                }
                let n = if dist > 0.0001 { delta / dist } else { vec2(1.0, 0.0) };
                let overlap = min_dist - dist;
                a.pos -= n * overlap * 0.5;
                b.pos += n * overlap * 0.5;

                let rel = b.vel - a.vel;
                let approach = rel.dot(n);
                if approach < 0.0 {
                    let a_dash = a.dash_t > 0.0 && !a.dash_hit[j];
                    let b_dash = b.dash_t > 0.0 && !b.dash_hit[i];
                    if a_dash {
                        a.dash_hit[j] = true;
                        let speed = a.vel.length();
                        b.vel += n * (DASH_KNOCK_BASE + speed * DASH_KNOCK_SPEED);
                        b.charge = (b.charge - DASH_CHARGE_LOSS).max(0.0);
                        a.vel *= 0.40;
                        if b_dash {
                            // A true clash: both attackers give up some speed.
                            b.dash_hit[i] = true;
                            a.vel -= n * 1.6;
                        }
                    } else if b_dash {
                        b.dash_hit[i] = true;
                        let speed = b.vel.length();
                        a.vel -= n * (DASH_KNOCK_BASE + speed * DASH_KNOCK_SPEED);
                        a.charge = (a.charge - DASH_CHARGE_LOSS).max(0.0);
                        b.vel *= 0.40;
                    } else {
                        // Ordinary bump: a small elastic exchange.
                        let impulse = -(1.0 + BUMP_RESTITUTION) * approach * 0.5;
                        a.vel -= n * impulse;
                        b.vel += n * impulse;
                    }
                }
                a.vel = limit_speed(a.vel, MAX_KNOCK_SPEED);
                b.vel = limit_speed(b.vel, MAX_KNOCK_SPEED);
                self.players[i] = a;
                self.players[j] = b;
            }
        }
    }

    fn apply_storm(&mut self, dt: f32) {
        for slot in 0..MAX_PLAYERS {
            let mut p = self.players[slot];
            if !p.active() || !p.alive {
                continue;
            }
            let dist = p.pos.length();
            if dist > self.arena && dist > 0.0001 {
                let outward = p.pos / dist;
                p.vel += outward * STORM_PULL * dt;
                p.vel = limit_speed(p.vel, MAX_KNOCK_SPEED);
            }
            if dist > self.arena + ELIM_MARGIN {
                p.alive = false;
                p.vel = Vec2::ZERO;
                p.dash_t = 0.0;
                p.input = PlayerInput::default();
            }
            self.players[slot] = p;
        }
    }

    fn collect_dust(&mut self) {
        for slot in 0..MAX_PLAYERS {
            let mut p = self.players[slot];
            if !p.active() || !p.alive {
                continue;
            }
            if let Some(index) = self
                .dusts
                .iter()
                .position(|d| d.pos.distance(p.pos) < DUST_PICKUP_RADIUS)
            {
                self.dusts.remove(index);
                p.charge = (p.charge + DUST_CHARGE).min(1.0);
                self.players[slot] = p;
                self.dust_timer = self.dust_timer.min(0.55);
            }
        }
    }

    fn collapse_storm(&mut self) {
        let alive: Vec<usize> = (0..MAX_PLAYERS)
            .filter(|&s| self.players[s].active() && self.players[s].alive)
            .collect();
        if alive.len() <= 1 {
            return;
        }
        // The player closest to the safe centre survives the collapse.
        let survivor = *alive
            .iter()
            .min_by(|&&a, &&b| {
                self.players[a]
                    .pos
                    .length_squared()
                    .partial_cmp(&self.players[b].pos.length_squared())
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(a.cmp(&b))
            })
            .expect("alive is not empty");
        for slot in alive {
            if slot != survivor {
                let p = &mut self.players[slot];
                p.alive = false;
                p.vel = Vec2::ZERO;
                p.dash_t = 0.0;
            }
        }
    }

    fn check_round_end(&mut self) {
        if self.phase != Phase::Playing {
            return;
        }
        if self.active_count() < 2 {
            self.enter_lobby();
            return;
        }
        let alive: Vec<usize> = (0..MAX_PLAYERS)
            .filter(|&s| self.players[s].active() && self.players[s].alive)
            .collect();
        if alive.len() > 1 {
            return;
        }
        if let Some(&slot) = alive.first() {
            self.winner = slot as i8;
            let wins = self.players[slot].round_wins.saturating_add(1).min(9);
            self.players[slot].round_wins = wins;
            if wins >= self.target_rounds {
                self.match_decided = true;
            }
        } else {
            self.winner = -1;
        }
        self.phase = Phase::RoundOver;
        self.phase_t = ROUND_OVER_LEN;
        for player in &mut self.players {
            player.input = PlayerInput::default();
            player.vel = Vec2::ZERO;
            if !player.alive {
                player.dash_t = 0.0;
            }
        }
    }

    fn spawn_dust(&mut self) {
        if self.dusts.len() >= MAX_DUSTS_ON_FIELD {
            return;
        }
        for _ in 0..14 {
            let angle = self.rng.range(0.0, std::f32::consts::TAU);
            let radius = self.arena * 0.80 * self.rng.unit().sqrt();
            let pos = vec2(angle.cos(), angle.sin()) * radius;
            let clear_of_players = (0..MAX_PLAYERS).all(|slot| {
                let p = self.players[slot];
                !p.active() || !p.alive || p.pos.distance(pos) > 0.62
            });
            let clear_of_dust = self.dusts.iter().all(|d| d.pos.distance(pos) > 0.55);
            if clear_of_players && clear_of_dust {
                self.dusts.push(Dust { pos });
                return;
            }
        }
    }

    fn keep_dusts_in_arena(&mut self) {
        let limit = self.arena * 0.90;
        self.dusts.retain(|d| d.pos.length() <= limit);
        while self.dusts.len() < 2 {
            let before = self.dusts.len();
            self.spawn_dust();
            if self.dusts.len() == before {
                break;
            }
        }
    }

    fn nearest_dust(&self, pos: Vec2) -> Option<Vec2> {
        self.dusts
            .iter()
            .map(|d| d.pos)
            .min_by(|a, b| {
                a.distance_squared(pos)
                    .partial_cmp(&b.distance_squared(pos))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    }

    fn feed_bots(&mut self) {
        for slot in 0..MAX_PLAYERS {
            if self.players[slot].kind == KIND_BOT && self.players[slot].alive {
                let input = self.bot_input(slot);
                self.players[slot].input.axis = input.axis;
                self.players[slot].input.dash |= input.dash;
            }
        }
    }

    fn bot_input(&self, slot: usize) -> PlayerInput {
        let p = self.players[slot];
        if !p.alive {
            return PlayerInput::default();
        }
        let arena = self.arena;
        let dist_center = p.pos.length();
        let inward = if dist_center > 0.001 {
            -p.pos / dist_center
        } else {
            vec2(1.0, 0.0)
        };
        let phase = self.tick as f32 * 0.037 + p.bot_wobble * 1.7;
        let wobble = vec2(phase.sin(), (phase * 1.31).cos()) * 0.08;

        let mut target: Option<usize> = None;
        let mut target_dist = f32::INFINITY;
        for j in 0..MAX_PLAYERS {
            if j == slot || !self.players[j].active() || !self.players[j].alive {
                continue;
            }
            let dist = p.pos.distance(self.players[j].pos);
            if dist < target_dist {
                target_dist = dist;
                target = Some(j);
            }
        }

        let has_energy = p.charge >= DASH_COST && p.dash_cd <= 0.0 && p.dash_t <= 0.0;
        let mut axis;
        let mut dash = false;

        if dist_center > arena * 0.84 {
            // Recover first. A dash aimed at the middle is the fastest way back.
            axis = inward;
            dash = has_energy && dist_center > arena + 0.005;
        } else if let Some(j) = target {
            let t = self.players[j];
            let predicted = t.pos + t.vel * 0.13;
            let to_t = predicted - p.pos;
            let dist_t = to_t.length().max(0.001);
            let edge_adv = t.pos.length() - dist_center;
            let inward_dot = to_t.dot(inward);
            let can_strike = has_energy
                && dist_t < 1.18
                && dist_t > 0.30
                && dist_center < arena * 0.80
                && edge_adv > -0.25
                && inward_dot > -0.15 * dist_t;
            if can_strike {
                axis = to_t / dist_t;
                dash = true;
            } else if p.charge >= 0.99 && dist_center < arena * 0.64 {
                // Charged and waiting: circle around the target, stay near the middle.
                let tangent = vec2(-to_t.y, to_t.x) / dist_t;
                axis = (to_t / dist_t) * 0.35 + tangent * 0.65 + inward * 0.20;
            } else {
                axis = match self.nearest_dust(p.pos) {
                    Some(dust) => (dust - p.pos).normalize_or_zero(),
                    None => (-p.pos * 0.6 + vec2(-inward.y, inward.x) * arena * 0.3).normalize_or_zero(),
                };
                if dist_center > arena * 0.72 {
                    axis = axis * 0.45 + inward * 0.85;
                }
            }
        } else {
            axis = match self.nearest_dust(p.pos) {
                Some(dust) => (dust - p.pos).normalize_or_zero(),
                None => (-p.pos * 0.6 + vec2(-inward.y, inward.x) * arena * 0.3).normalize_or_zero(),
            };
        }

        PlayerInput::from_axis(axis + wobble, dash)
    }

    /// Build the packet-friendly view of the current state.
    pub fn snapshot(&self) -> Snapshot {
        let mut players = [NetPlayer::empty(); MAX_PLAYERS];
        for (out, p) in players.iter_mut().zip(self.players.iter()) {
            *out = NetPlayer {
                kind: p.kind,
                alive: p.alive,
                round_wins: p.round_wins,
                x: p.pos.x,
                y: p.pos.y,
                vx: p.vel.x,
                vy: p.vel.y,
                charge: p.charge.clamp(0.0, 1.0),
                dash_t: p.dash_t.max(0.0),
            };
        }
        Snapshot {
            tick: self.tick,
            phase: self.phase,
            round: self.round,
            phase_t: self.phase_t,
            round_time: self.round_time,
            arena: self.arena,
            target: self.target_rounds,
            winner: self.winner,
            players,
            dusts: self.dusts.iter().map(|d| [d.pos.x, d.pos.y]).collect(),
        }
    }
}

fn limit_speed(velocity: Vec2, max_speed: f32) -> Vec2 {
    let speed_sq = velocity.length_squared();
    if speed_sq > max_speed * max_speed && speed_sq > 0.0 {
        velocity * (max_speed / speed_sq.sqrt())
    } else {
        velocity
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game_with_clients(seed: u64, clients: &[usize]) -> Game {
        let mut game = Game::new_host(seed);
        for &slot in clients {
            assert!(game.join_player(slot));
        }
        game
    }

    fn tick_until_playing(game: &mut Game) {
        for _ in 0..240 {
            game.tick(TICK);
            if game.phase() == Phase::Playing {
                return;
            }
        }
        panic!("game never reached Playing, phase = {:?}", game.phase());
    }

    #[test]
    fn host_starts_with_one_player_and_waits_for_an_opponent() {
        let mut game = Game::new_host(1);
        assert_eq!(game.phase(), Phase::Lobby);
        assert_eq!(game.human_count(), 1);
        assert!(!game.start_match());
        assert!(game.join_player(1));
        assert!(!game.join_player(1), "a slot cannot be taken twice");
        assert_eq!(game.human_count(), 2);
        assert!(game.start_match());
        assert_eq!(game.phase(), Phase::Countdown);
    }

    #[test]
    fn solo_has_three_bots_and_scoring_needs_three_rounds() {
        let mut game = Game::new_solo(7);
        assert_eq!(game.active_count(), 4);
        assert_eq!(game.human_count(), 1);
        assert!(game.start_match());
        assert_eq!(game.phase(), Phase::Countdown);
        assert_eq!(game.target_rounds(), 3);
        tick_until_playing(&mut game);
        assert_eq!(game.phase(), Phase::Playing);
    }

    #[test]
    fn dash_costs_full_charge_and_launches_the_player() {
        let mut game = game_with_clients(2, &[1]);
        game.start_match();
        tick_until_playing(&mut game);
        game.dusts.clear();
        game.set_input(0, PlayerInput::from_axis(vec2(1.0, 0.0), false));
        game.players[0].pos = vec2(-1.0, 0.0);
        game.players[0].vel = Vec2::ZERO;
        game.players[0].aim = vec2(1.0, 0.0);
        game.players[0].charge = 1.0;
        game.set_input(0, PlayerInput { axis: [1.0, 0.0], dash: true });
        game.tick(TICK);
        assert!(game.players[0].dash_t > 0.0, "dash should be active");
        assert!(
            game.players[0].vel.x > 8.0,
            "dash should launch at speed, got {:?}",
            game.players[0].vel
        );
        assert!(game.players[0].charge < 0.1, "dash should consume charge");

        // Without charge a second request does nothing.
        game.players[0].dash_t = 0.0;
        game.players[0].dash_cd = 0.0;
        game.players[0].vel = Vec2::ZERO;
        game.set_input(0, PlayerInput { axis: [1.0, 0.0], dash: true });
        game.tick(TICK);
        assert_eq!(game.players[0].dash_t, 0.0);
    }

    #[test]
    fn dash_hit_sends_the_victim_flying_further_than_a_bump() {
        let mut game = game_with_clients(3, &[1]);
        game.start_match();
        tick_until_playing(&mut game);
        // Park both players in the middle, away from the storm.
        game.players[0].pos = vec2(-0.195, 0.0);
        game.players[1].pos = vec2(0.195, 0.0);
        game.players[0].vel = vec2(8.0, 0.0);
        game.players[1].vel = Vec2::ZERO;
        game.players[0].dash_t = DASH_TIME;
        game.players[0].charge = 0.0;
        game.players[0].dash_hit = [false; MAX_PLAYERS];
        game.players[1].charge = 1.0;
        game.resolve_collisions();
        let victim_speed = game.players[1].vel.x;
        let bump = {
            let mut lab = game.clone();
            lab.players[0].dash_t = 0.0;
            lab.players[0].vel = vec2(3.0, 0.0);
            lab.players[0].pos = vec2(-0.195, 0.0);
            lab.players[1].pos = vec2(0.195, 0.0);
            lab.players[1].vel = Vec2::ZERO;
            lab.resolve_collisions();
            lab.players[1].vel.x
        };
        assert!(
            victim_speed > bump + 3.0,
            "dash hit {victim_speed} should beat bump {bump}"
        );
        assert!(victim_speed > 8.0, "dash hit should be strong, got {victim_speed}");
        assert!(game.players[1].charge < 1.0, "a dash hit drains some charge");
    }

    #[test]
    fn one_hit_marks_the_attacker_so_dash_cannot_multi_hit() {
        let mut game = game_with_clients(4, &[1]);
        game.start_match();
        tick_until_playing(&mut game);
        let p0 = Player {
            pos: vec2(-0.195, 0.0),
            vel: vec2(8.0, 0.0),
            dash_t: DASH_TIME,
            ..game.players[0]
        };
        let p1 = Player {
            pos: vec2(0.195, 0.0),
            vel: Vec2::ZERO,
            charge: 1.0,
            ..game.players[1]
        };
        game.players[0] = p0;
        game.players[1] = p1;
        game.resolve_collisions();
        let after_first = game.players[1].vel.x;
        game.players[0].pos = vec2(-0.195, 0.0);
        game.players[1].pos = vec2(0.195, 0.0);
        game.players[0].vel = vec2(8.0, 0.0);
        game.players[1].vel = Vec2::ZERO;
        game.resolve_collisions();
        assert!(
            game.players[1].vel.x < after_first,
            "second touch should not be another dash hit"
        );
    }

    #[test]
    fn being_pushed_past_the_edge_eliminates_and_awards_the_round() {
        let mut game = game_with_clients(5, &[1]);
        game.start_match();
        tick_until_playing(&mut game);
        game.players[0].pos = vec2(-0.5, 0.0);
        game.players[0].vel = Vec2::ZERO;
        game.players[1].pos = vec2(ARENA_START + ELIM_MARGIN + 0.05, 0.0);
        game.players[1].vel = vec2(1.0, 0.0);
        game.tick(TICK);
        assert!(!game.players[1].alive);
        assert_eq!(game.phase(), Phase::RoundOver);
        assert_eq!(game.winner(), 0);
        assert_eq!(game.players[0].round_wins, 1);
    }

    #[test]
    fn storm_shrinks_after_the_hold_period_and_pulls_outward() {
        let mut game = game_with_clients(6, &[1]);
        game.start_match();
        tick_until_playing(&mut game);
        assert!((game.arena() - ARENA_START).abs() < 0.001);
        // Advance to the start of the shrink without any input.
        for _ in 0..((STORM_HOLD / TICK) as usize + 2) {
            game.tick(TICK);
            if game.phase() != Phase::Playing {
                break;
            }
        }
        assert!(game.arena() < ARENA_START, "arena should start shrinking");
        let radius = game.arena();
        game.players[0].pos = vec2(radius + 0.08, 0.0);
        game.players[0].vel = Vec2::ZERO;
        game.apply_storm(TICK);
        assert!(game.players[0].vel.x > 0.0, "storm should pull outside players outward");
    }

    #[test]
    fn dust_pickup_adds_charge_and_removes_the_dust() {
        let mut game = game_with_clients(8, &[1]);
        game.start_match();
        tick_until_playing(&mut game);
        game.dusts.clear();
        game.dusts.push(Dust { pos: game.players[0].pos });
        game.players[0].charge = 0.2;
        let before = game.dusts.len();
        game.collect_dust();
        assert_eq!(game.dusts.len(), before - 1);
        assert!((game.players[0].charge - (0.2 + DUST_CHARGE)).abs() < 0.001);
    }

    #[test]
    fn disconnect_in_lobby_frees_the_slot_and_mid_round_ends_the_round() {
        let mut game = game_with_clients(9, &[1, 2]);
        game.remove_player(2);
        assert!(game.find_free_slot().is_some());
        assert_eq!(game.human_count(), 2);

        game.start_match();
        tick_until_playing(&mut game);
        game.remove_player(1);
        assert_eq!(game.human_count(), 1);
        assert_eq!(game.phase(), Phase::Lobby, "a lonely host returns to the lobby");
    }

    #[test]
    fn round_win_sequence_reaches_match_over_and_returns_to_lobby() {
        let mut game = game_with_clients(10, &[1]);
        game.start_match();
        for _ in 0..3 {
            tick_until_playing(&mut game);
            game.players[0].pos = vec2(0.0, 0.0);
            game.players[1].pos = vec2(ARENA_START + ELIM_MARGIN + 0.2, 0.0);
            game.tick(TICK);
            assert_eq!(game.phase(), Phase::RoundOver);
            for _ in 0..((ROUND_OVER_LEN / TICK) as usize + 2) {
                game.tick(TICK);
            }
        }
        assert_eq!(game.players[0].round_wins, 3);
        assert_eq!(game.phase(), Phase::MatchOver);
        for _ in 0..((MATCH_OVER_LEN / TICK) as usize + 2) {
            game.tick(TICK);
        }
        assert_eq!(game.phase(), Phase::Lobby);
        assert_eq!(game.players[0].round_wins, 0);
        assert!(game.start_match(), "a rematch can start from the lobby");
    }

    #[test]
    fn snapshot_matches_the_authoritative_state() {
        let mut game = Game::new_solo(11);
        game.start_match();
        tick_until_playing(&mut game);
        let snap = game.snapshot();
        assert_eq!(snap.phase, Phase::Playing);
        assert_eq!(snap.target, 3);
        assert_eq!(snap.players[0].kind, KIND_HUMAN);
        assert_eq!(snap.players[1].kind, KIND_BOT);
        assert!(snap.dusts.len() >= 2 && snap.dusts.len() <= MAX_DUSTS_ON_FIELD);
        assert_eq!(snap.arena, game.arena());
    }

    #[test]
    fn bots_fight_and_finish_rounds_without_help() {
        // A private bot-only lab so the test exercises real movement, dashing,
        // collisions and the shrinking storm.
        let mut game = Game::blank(0xC0FFEE);
        for slot in 0..MAX_PLAYERS {
            game.players[slot] = Player::new(KIND_BOT, slot as f32);
        }
        game.layout_lobby();
        assert!(game.start_match());
        let mut saw_round_over = false;
        let mut saw_dash = false;
        let mut winner = None;
        for _ in 0..((ROUND_MAX_TIME + STORM_HOLD + 15.0) / TICK) as usize {
            game.tick(TICK);
            if (0..MAX_PLAYERS).any(|s| game.players[s].dash_t > 0.0) {
                saw_dash = true;
            }
            if game.phase() == Phase::RoundOver {
                saw_round_over = true;
                winner = Some(game.winner());
                break;
            }
            if !matches!(game.phase(), Phase::Countdown | Phase::Playing) {
                break;
            }
        }
        assert!(saw_dash, "bots should use dash");
        assert!(saw_round_over, "a bot round should finish, phase = {:?}", game.phase());
        let winner = winner.expect("round over has a winner slot value");
        assert!(
            (0..MAX_PLAYERS as i8).contains(&winner),
            "a bot should win the round"
        );
    }
}
