//! Wire format shared by the hotspot host and its clients.
//!
//! The packets are deliberately tiny, line-free UTF-8 strings of the form
//! `L1|<kind>|<fields...>`. Floats travel as scaled integers so an old phone
//! and a new phone never disagree about rounding or NaN handling.

use std::fmt::Write as _;

pub const GAME_TAG: &str = "L1";
pub const PROTOCOL_VERSION: u8 = 1;
pub const DISCOVERY_PORT: u16 = 47800;
pub const MAX_PLAYERS: usize = 4;
pub const MAX_DUSTS: usize = 5;
pub const DEFAULT_TARGET: u8 = 3;

pub const KIND_EMPTY: u8 = 0;
pub const KIND_HUMAN: u8 = 1;
pub const KIND_BOT: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    Lobby = 0,
    Countdown = 1,
    Playing = 2,
    RoundOver = 3,
    MatchOver = 4,
}

impl Phase {
    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Lobby),
            1 => Some(Self::Countdown),
            2 => Some(Self::Playing),
            3 => Some(Self::RoundOver),
            4 => Some(Self::MatchOver),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetPlayer {
    pub kind: u8,
    pub alive: bool,
    pub round_wins: u8,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub charge: f32,
    pub dash_t: f32,
}

impl NetPlayer {
    pub const fn empty() -> Self {
        Self {
            kind: KIND_EMPTY,
            alive: false,
            round_wins: 0,
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            charge: 0.0,
            dash_t: 0.0,
        }
    }

    pub fn active(&self) -> bool {
        self.kind != KIND_EMPTY
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub tick: u32,
    pub phase: Phase,
    pub round: u8,
    pub phase_t: f32,
    pub round_time: f32,
    pub arena: f32,
    pub target: u8,
    pub winner: i8,
    pub players: [NetPlayer; MAX_PLAYERS],
    pub dusts: Vec<[f32; 2]>,
}

impl Snapshot {
    pub fn empty() -> Self {
        Self {
            tick: 0,
            phase: Phase::Lobby,
            round: 0,
            phase_t: 0.0,
            round_time: 0.0,
            arena: 3.15,
            target: DEFAULT_TARGET,
            winner: -1,
            players: [NetPlayer::empty(); MAX_PLAYERS],
            dusts: Vec::new(),
        }
    }

    pub fn alive_count(&self) -> usize {
        self.players.iter().filter(|p| p.active() && p.alive).count()
    }

    pub fn active_count(&self) -> usize {
        self.players.iter().filter(|p| p.active()).count()
    }

    /// Blend two snapshots for smooth remote rendering. A change of phase or
    /// round is always shown immediately; only motion inside one round is
    /// interpolated.
    pub fn lerp(older: &Snapshot, newer: &Snapshot, t: f32) -> Snapshot {
        let t = t.clamp(0.0, 1.0);
        if older.phase != newer.phase || older.round != newer.round || newer.phase == Phase::Lobby {
            return newer.clone();
        }
        let mut out = newer.clone();
        out.phase_t = lerp_f32(older.phase_t, newer.phase_t, t);
        out.round_time = lerp_f32(older.round_time, newer.round_time, t);
        out.arena = lerp_f32(older.arena, newer.arena, t);
        for (dst, (a, b)) in out
            .players
            .iter_mut()
            .zip(older.players.iter().zip(newer.players.iter()))
        {
            if a.kind == b.kind && b.kind != KIND_EMPTY {
                dst.x = lerp_f32(a.x, b.x, t);
                dst.y = lerp_f32(a.y, b.y, t);
                dst.vx = lerp_f32(a.vx, b.vx, t);
                dst.vy = lerp_f32(a.vy, b.vy, t);
                dst.charge = lerp_f32(a.charge, b.charge, t);
                dst.dash_t = lerp_f32(a.dash_t, b.dash_t, t);
            }
        }
        if older.dusts.len() == newer.dusts.len() {
            for (dst, (a, b)) in out.dusts.iter_mut().zip(older.dusts.iter().zip(newer.dusts.iter())) {
                dst[0] = lerp_f32(a[0], b[0], t);
                dst[1] = lerp_f32(a[1], b[1], t);
            }
        }
        out
    }
}

fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[derive(Clone, Debug, PartialEq)]
pub enum ClientMsg {
    Discover,
    Join { token: u32 },
    Input { token: u32, seq: u32, ax: f32, ay: f32, dash: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectReason {
    Busy,
    Full,
    Version,
}

impl RejectReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::Full => "full",
            Self::Version => "version",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "busy" => Some(Self::Busy),
            "full" => Some(Self::Full),
            "version" => Some(Self::Version),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum HostMsg {
    Info { name: String, players: u8, max: u8, phase: Phase },
    Welcome { slot: u8, token: u32, target: u8 },
    Reject(RejectReason),
    State(Snapshot),
}

fn scaled(value: f32, scale: f32) -> i64 {
    if value.is_finite() {
        (value * scale).round() as i64
    } else {
        0
    }
}

fn clamp_i64(value: i64, lo: i64, hi: i64) -> i64 {
    value.clamp(lo, hi)
}

fn parse_f32_field(value: &str, scale: f32, lo: f32, hi: f32) -> Option<f32> {
    let raw: i64 = value.parse().ok()?;
    let converted = raw as f32 / scale;
    Some(converted.clamp(lo, hi))
}

fn parse_u32(value: &str) -> Option<u32> {
    value.parse().ok()
}

fn parse_u8(value: &str) -> Option<u8> {
    value.parse().ok()
}

fn parse_i8(value: &str) -> Option<i8> {
    value.parse().ok()
}

fn parse_bool01(value: &str) -> Option<bool> {
    match value {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

pub fn encode_client(msg: &ClientMsg) -> String {
    match msg {
        ClientMsg::Discover => format!("{GAME_TAG}|D|{PROTOCOL_VERSION}"),
        ClientMsg::Join { token } => format!("{GAME_TAG}|J|{token}"),
        ClientMsg::Input { token, seq, ax, ay, dash } => format!(
            "{GAME_TAG}|I|{token}|{seq}|{}|{}|{}",
            scaled(ax.clamp(-1.0, 1.0), 1000.0),
            scaled(ay.clamp(-1.0, 1.0), 1000.0),
            if *dash { 1 } else { 0 }
        ),
    }
}

pub fn decode_client(text: &str) -> Option<ClientMsg> {
    if text.len() > 512 {
        return None;
    }
    let parts: Vec<&str> = text.trim().split('|').collect();
    if parts.len() < 3 || parts[0] != GAME_TAG {
        return None;
    }
    match parts[1] {
        "D" if parts.len() == 3 => {
            if parse_u8(parts[2]) == Some(PROTOCOL_VERSION) {
                Some(ClientMsg::Discover)
            } else {
                None
            }
        }
        "J" if parts.len() == 3 => Some(ClientMsg::Join {
            token: parse_u32(parts[2])?,
        }),
        "I" if parts.len() == 7 => Some(ClientMsg::Input {
            token: parse_u32(parts[2])?,
            seq: parse_u32(parts[3])?,
            ax: parse_f32_field(parts[4], 1000.0, -1.0, 1.0)?,
            ay: parse_f32_field(parts[5], 1000.0, -1.0, 1.0)?,
            dash: parse_bool01(parts[6])?,
        }),
        _ => None,
    }
}

pub fn encode_host(msg: &HostMsg) -> String {
    match msg {
        HostMsg::Info { name, players, max, phase } => {
            format!("{GAME_TAG}|H|{PROTOCOL_VERSION}|{name}|{players}|{max}|{}", phase.as_u8())
        }
        HostMsg::Welcome { slot, token, target } => {
            format!("{GAME_TAG}|W|{slot}|{token}|{target}")
        }
        HostMsg::Reject(reason) => format!("{GAME_TAG}|X|{}", reason.as_str()),
        HostMsg::State(snapshot) => encode_state(snapshot),
    }
}

pub fn decode_host(text: &str) -> Option<HostMsg> {
    if text.len() > 2048 {
        return None;
    }
    let parts: Vec<&str> = text.trim().split('|').collect();
    if parts.len() < 3 || parts[0] != GAME_TAG {
        return None;
    }
    match parts[1] {
        "H" if parts.len() == 7 => {
            let version = parse_u8(parts[2])?;
            if version != PROTOCOL_VERSION {
                return None;
            }
            let name: String = parts[3]
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
                .take(16)
                .collect();
            Some(HostMsg::Info {
                name: if name.is_empty() { "LumenBrawl".to_owned() } else { name },
                players: parse_u8(parts[4])?.min(MAX_PLAYERS as u8),
                max: parse_u8(parts[5])?.clamp(1, MAX_PLAYERS as u8),
                phase: Phase::from_u8(parse_u8(parts[6])?)?,
            })
        }
        "W" if parts.len() == 5 => {
            let slot = parse_u8(parts[2])?;
            if slot as usize >= MAX_PLAYERS {
                return None;
            }
            Some(HostMsg::Welcome {
                slot,
                token: parse_u32(parts[3])?,
                target: parse_u8(parts[4])?.clamp(1, 9),
            })
        }
        "X" if parts.len() == 3 => Some(HostMsg::Reject(RejectReason::from_str(parts[2])?)),
        "S" => decode_state(&parts).map(HostMsg::State),
        _ => None,
    }
}

fn encode_state(s: &Snapshot) -> String {
    let mut out = String::with_capacity(256);
    let _ = write!(
        out,
        "{GAME_TAG}|S|{}|{}|{}|{}|{}|{}|{}|{}",
        s.tick,
        s.phase.as_u8(),
        s.round,
        clamp_i64(scaled(s.phase_t, 1000.0), 0, 60_000),
        clamp_i64(scaled(s.round_time, 1000.0), 0, 120_000),
        clamp_i64(scaled(s.arena, 1000.0), 500, 4000),
        s.target.clamp(1, 9),
        s.winner.clamp(-1, MAX_PLAYERS as i8),
    );
    for p in &s.players {
        let _ = write!(
            out,
            "|{},{},{},{},{},{},{},{},{}",
            p.kind.min(KIND_BOT),
            if p.alive { 1 } else { 0 },
            p.round_wins.min(9),
            clamp_i64(scaled(p.x, 1000.0), -12_000, 12_000),
            clamp_i64(scaled(p.y, 1000.0), -12_000, 12_000),
            clamp_i64(scaled(p.vx, 1000.0), -30_000, 30_000),
            clamp_i64(scaled(p.vy, 1000.0), -30_000, 30_000),
            clamp_i64(scaled(p.charge, 1000.0), 0, 1000),
            clamp_i64(scaled(p.dash_t, 1000.0), 0, 1000),
        );
    }
    out.push('|');
    out.push_str(&s.dusts.len().min(MAX_DUSTS).to_string());
    for dust in s.dusts.iter().take(MAX_DUSTS) {
        let _ = write!(
            out,
            ";{},{}",
            clamp_i64(scaled(dust[0], 1000.0), -10_000, 10_000),
            clamp_i64(scaled(dust[1], 1000.0), -10_000, 10_000),
        );
    }
    out
}

fn decode_state(parts: &[&str]) -> Option<Snapshot> {
    // tag, S, tick, phase, round, phase_t, round_time, arena, target, winner,
    // four players, dusts
    if parts.len() != 15 {
        return None;
    }
    let tick = parse_u32(parts[2])?;
    let phase = Phase::from_u8(parse_u8(parts[3])?)?;
    let round = parse_u8(parts[4])?.min(99);
    let phase_t = parse_f32_field(parts[5], 1000.0, 0.0, 60.0)?;
    let round_time = parse_f32_field(parts[6], 1000.0, 0.0, 120.0)?;
    let arena = parse_f32_field(parts[7], 1000.0, 0.5, 4.0)?;
    let target = parse_u8(parts[8])?.clamp(1, 9);
    let winner = parse_i8(parts[9])?;
    if !(-1..=MAX_PLAYERS as i8).contains(&winner) {
        return None;
    }
    let mut players = [NetPlayer::empty(); MAX_PLAYERS];
    for (slot, player_out) in players.iter_mut().enumerate() {
        let fields: Vec<&str> = parts[10 + slot].split(',').collect();
        if fields.len() != 9 {
            return None;
        }
        let kind = parse_u8(fields[0])?;
        if kind > KIND_BOT {
            return None;
        }
        let alive = parse_bool01(fields[1])?;
        let round_wins = parse_u8(fields[2])?.min(9);
        let x = parse_f32_field(fields[3], 1000.0, -12.0, 12.0)?;
        let y = parse_f32_field(fields[4], 1000.0, -12.0, 12.0)?;
        let vx = parse_f32_field(fields[5], 1000.0, -30.0, 30.0)?;
        let vy = parse_f32_field(fields[6], 1000.0, -30.0, 30.0)?;
        let charge = parse_f32_field(fields[7], 1000.0, 0.0, 1.0)?;
        let dash_t = parse_f32_field(fields[8], 1000.0, 0.0, 1.0)?;
        *player_out = NetPlayer {
            kind,
            alive,
            round_wins,
            x,
            y,
            vx,
            vy,
            charge,
            dash_t,
        };
    }
    let dust_fields: Vec<&str> = parts[14].split(';').collect();
    let dust_count = dust_fields.first().and_then(|v| v.parse::<usize>().ok())?;
    if dust_count > MAX_DUSTS || dust_fields.len() != dust_count + 1 {
        return None;
    }
    let mut dusts = Vec::with_capacity(dust_count);
    for field in dust_fields.iter().skip(1) {
        let pair: Vec<&str> = field.split(',').collect();
        if pair.len() != 2 {
            return None;
        }
        dusts.push([
            parse_f32_field(pair[0], 1000.0, -10.0, 10.0)?,
            parse_f32_field(pair[1], 1000.0, -10.0, 10.0)?,
        ]);
    }
    Some(Snapshot {
        tick,
        phase,
        round,
        phase_t,
        round_time,
        arena,
        target,
        winner,
        players,
        dusts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot() -> Snapshot {
        let mut s = Snapshot::empty();
        s.tick = 4242;
        s.phase = Phase::Playing;
        s.round = 2;
        s.phase_t = 1.25;
        s.round_time = 17.5;
        s.arena = 2.875;
        s.target = 3;
        s.winner = -1;
        s.players[0] = NetPlayer {
            kind: KIND_HUMAN,
            alive: true,
            round_wins: 1,
            x: 1.234,
            y: -0.75,
            vx: 4.5,
            vy: -2.25,
            charge: 0.75,
            dash_t: 0.0,
        };
        s.players[1] = NetPlayer {
            kind: KIND_BOT,
            alive: true,
            round_wins: 2,
            x: -2.1,
            y: 1.3,
            vx: -6.0,
            vy: 8.75,
            charge: 1.0,
            dash_t: 0.2,
        };
        s.dusts = vec![[0.5, -1.25], [-1.75, 2.0]];
        s
    }

    #[test]
    fn state_round_trip_keeps_precision() {
        let snap = sample_snapshot();
        let text = encode_host(&HostMsg::State(snap.clone()));
        assert!(text.len() < 512, "state packet too large: {}", text.len());
        let parsed = decode_host(&text).expect("state packet should decode");
        match parsed {
            HostMsg::State(got) => {
                assert_eq!(got.tick, snap.tick);
                assert_eq!(got.phase, snap.phase);
                assert_eq!(got.round, snap.round);
                assert!((got.phase_t - snap.phase_t).abs() < 0.002);
                assert!((got.round_time - snap.round_time).abs() < 0.002);
                assert!((got.arena - snap.arena).abs() < 0.002);
                assert_eq!(got.players.len(), 4);
                assert_eq!(got.dusts.len(), 2);
                for (a, b) in got.players.iter().zip(snap.players.iter()) {
                    assert_eq!(a.kind, b.kind);
                    assert_eq!(a.alive, b.alive);
                    assert_eq!(a.round_wins, b.round_wins);
                    assert!((a.x - b.x).abs() < 0.002);
                    assert!((a.vy - b.vy).abs() < 0.002);
                    assert!((a.charge - b.charge).abs() < 0.002);
                }
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }

    #[test]
    fn client_messages_round_trip() {
        let messages = [
            ClientMsg::Discover,
            ClientMsg::Join { token: 0xDEAD_BEEF },
            ClientMsg::Input { token: 7, seq: 12, ax: -0.5, ay: 0.25, dash: true },
        ];
        for msg in messages {
            let encoded = encode_client(&msg);
            assert_eq!(decode_client(&encoded), Some(msg), "encoded as {encoded}");
        }
    }

    #[test]
    fn host_control_messages_round_trip() {
        assert_eq!(
            decode_host(&encode_host(&HostMsg::Info {
                name: "LumenBrawl".into(),
                players: 2,
                max: 4,
                phase: Phase::Lobby,
            })),
            Some(HostMsg::Info {
                name: "LumenBrawl".into(),
                players: 2,
                max: 4,
                phase: Phase::Lobby,
            })
        );
        assert_eq!(
            decode_host(&encode_host(&HostMsg::Welcome { slot: 2, token: 77, target: 3 })),
            Some(HostMsg::Welcome { slot: 2, token: 77, target: 3 })
        );
        assert_eq!(
            decode_host(&encode_host(&HostMsg::Reject(RejectReason::Busy))),
            Some(HostMsg::Reject(RejectReason::Busy))
        );
    }

    #[test]
    fn malformed_and_hostile_packets_are_rejected() {
        assert_eq!(decode_client("hello"), None);
        assert_eq!(decode_client("L1|D|9"), None);
        assert_eq!(decode_client("L1|J|notanumber"), None);
        assert_eq!(decode_client("L1|I|1|2|nan|0|0"), None);
        assert_eq!(decode_client("L1|J|1|extra"), None);
        assert_eq!(decode_host("L1|S|1|2"), None);
        assert_eq!(decode_host("L1|W|9|1|3"), None);
        assert_eq!(decode_host("L1|H|2|name|1|4|0"), None);

        let snap = sample_snapshot();
        let mut parts: Vec<String> = encode_state(&snap).split('|').map(str::to_owned).collect();
        parts[10] = "1,1,0,999999,0,0,0,0,0".into();
        assert!(
            decode_host(&parts.join("|")).is_some(),
            "out-of-range values are clamped"
        );
        parts[3] = "9".into();
        assert_eq!(decode_host(&parts.join("|")), None);
        parts[3] = "2".into();
        parts[14] = "9;1,2".into();
        assert_eq!(decode_host(&parts.join("|")), None);
    }

    #[test]
    fn lerp_only_blends_within_the_same_phase() {
        let a = sample_snapshot();
        let mut b = a.clone();
        b.players[0].x = 3.234;
        b.phase_t = 2.25;
        let mid = Snapshot::lerp(&a, &b, 0.5);
        assert!((mid.players[0].x - 2.234).abs() < 0.001);
        assert!((mid.phase_t - 1.75).abs() < 0.001);

        b.phase = Phase::RoundOver;
        assert_eq!(Snapshot::lerp(&a, &b, 0.5), b);

        let mut lobby_a = a.clone();
        let mut lobby_b = a.clone();
        lobby_a.phase = Phase::Lobby;
        lobby_b.phase = Phase::Lobby;
        lobby_b.players[0].x = 9.0;
        assert_eq!(Snapshot::lerp(&lobby_a, &lobby_b, 0.25), lobby_b);
    }

    #[test]
    fn unicode_or_junk_in_host_name_is_cleaned() {
        let msg = decode_host("L1|H|1|badname<>\u{1F600}|2|4|1").unwrap();
        match msg {
            HostMsg::Info { name, phase, .. } => {
                assert!(name.chars().all(|c| c.is_ascii()));
                assert!(name.len() <= 16);
                assert_eq!(phase, Phase::Countdown);
            }
            _ => panic!("expected info"),
        }
    }
}
