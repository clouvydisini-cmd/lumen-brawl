//! In-match HUD, round/match overlays, waiting panels and touch controls.

use macroquad::prelude::*;

use lumen_brawl::game::COUNTDOWN_LEN;
use lumen_brawl::protocol::{Phase, Snapshot, KIND_BOT, MAX_PLAYERS};

use crate::art::{
    alpha, mix, player_color, storm_status, Align, Art, Face, Fx, Pointer, Ui, AMBER, BG, BTN_LIME, BTN_NEUTRAL,
    BTN_PRIMARY, CYAN, DIM, HOT, ICE, LIME,
};
use crate::input::Controls;

pub struct MatchAction {
    pub back: bool,
    pub rematch: bool,
}

fn draw_score_cards(art: &Art, ui: &Ui, snap: &Snapshot, local_slot: Option<usize>) {
    let active: Vec<usize> = (0..MAX_PLAYERS).filter(|&s| snap.players[s].active()).collect();
    if active.is_empty() {
        return;
    }
    let count = active.len() as f32;
    let total_w = (ui.w - 340.0).clamp(320.0, 660.0);
    let gap = 8.0;
    let card_w = (total_w - gap * (count - 1.0)) / count;
    let x0 = (ui.w - total_w) * 0.5;
    let y = 14.0;
    let h = 44.0;
    let in_round = matches!(snap.phase, Phase::Playing | Phase::RoundOver);
    for (order, &slot) in active.iter().enumerate() {
        let p = snap.players[slot];
        let color = player_color(slot);
        let x = x0 + order as f32 * (card_w + gap);
        let dead = in_round && !p.alive;
        let dim = if dead { 0.40 } else { 1.0 };
        art.bar(ui, x, y, card_w, h, alpha(Color::new(0.04, 0.06, 0.15, 1.0), 0.84));
        art.bar_lines(ui, x, y, card_w, h, 1.3, alpha(color, 0.62 * dim + 0.08));
        art.bar(ui, x, y, 4.0, h, alpha(color, 0.92 * dim));

        let name_col = if local_slot == Some(slot) {
            alpha(ICE, 0.55 + 0.45 * dim)
        } else {
            alpha(color, 0.55 + 0.45 * dim)
        };
        art.text(ui, &format!("P{}", slot + 1), x + 14.0, y + 4.0, 22.0, name_col, Face::Bold, Align::Left);
        let tag = if dead {
            "GUGUR"
        } else if local_slot == Some(slot) {
            "KAMU"
        } else if p.kind == KIND_BOT {
            "BOT"
        } else {
            "PEMAIN"
        };
        let tag_col = if dead {
            HOT
        } else if local_slot == Some(slot) {
            ICE
        } else {
            DIM
        };
        art.tracked(
            ui,
            tag,
            x + card_w - 10.0,
            y + 9.0,
            12.5,
            alpha(tag_col, 0.80),
            Face::Semi,
            1.0,
            Align::Right,
        );

        let target = snap.target.clamp(1, 9) as usize;
        for k in 0..target {
            let px = x + 19.0 + k as f32 * 15.5;
            let py = y + 32.5;
            let won = k < p.round_wins as usize;
            if won {
                art.ui_circle(ui, px, py, 6.2, alpha(color, 0.22 * dim));
                art.ui_circle(ui, px, py, 4.6, alpha(color, dim));
            } else {
                art.ui_circle(ui, px, py, 3.6, alpha(DIM, 0.24));
            }
        }
    }
}

fn draw_countdown(art: &Art, ui: &Ui, target: &Snapshot) {
    art.bar(ui, 0.0, 0.0, ui.w, ui.h, alpha(BG, 0.26));
    let cx = ui.w * 0.5;
    let cy = ui.h * 0.5 - 2.0;
    let number = target.phase_t.ceil().clamp(1.0, 3.0) as i32;
    let frac = (target.phase_t / COUNTDOWN_LEN).clamp(0.0, 1.0);
    art.ui_circle(ui, cx, cy, 84.0, alpha(BG, 0.66));
    art.ui_ring(ui, cx, cy, 84.0, 2.0, alpha(CYAN, 0.28));
    art.ui_arc(ui, cx, cy, 76.0, 7.0, -90.0, 360.0 * frac, CYAN);
    art.ui_circle(ui, cx, cy, 92.0, alpha(CYAN, 0.035));
    art.text(ui, &number.to_string(), cx, cy - 42.0, 112.0, ICE, Face::Bold, Align::Center);
    art.tracked(ui, "BERSIAP", cx, cy - 124.0, 24.0, CYAN, Face::Bold, 4.5, Align::Center);
    art.text(
        ui,
        "Serap cahaya. Dash. Jatuhkan lawan.",
        cx,
        cy + 104.0,
        23.0,
        alpha(ICE, 0.88),
        Face::Semi,
        Align::Center,
    );
}

fn draw_round_over(art: &Art, ui: &Ui, target: &Snapshot) {
    art.bar(ui, 0.0, 0.0, ui.w, ui.h, alpha(BG, 0.44));
    let win_col = if target.winner >= 0 {
        player_color(target.winner as usize)
    } else {
        ICE
    };
    let pw = 560.0;
    let ph = 190.0;
    let x = ui.w * 0.5 - pw * 0.5;
    let y = ui.h * 0.5 - ph * 0.5 - 8.0;
    let cx = ui.w * 0.5;
    art.panel(ui, x, y, pw, ph, win_col, 1.0);
    art.tracked(
        ui,
        &format!("RONDE {} SELESAI", target.round.max(1)),
        cx,
        y + 25.0,
        18.0,
        DIM,
        Face::Bold,
        2.6,
        Align::Center,
    );
    let title = if target.winner >= 0 {
        format!("P{} MENANG", target.winner + 1)
    } else {
        "SERI".to_owned()
    };
    art.tracked(ui, &title, cx, y + 62.0, 60.0, win_col, Face::Bold, 2.2, Align::Center);
    let sub = if target.winner >= 0 {
        format!("{} / {} POIN", target.players[target.winner as usize].round_wins, target.target)
    } else {
        "Tidak ada pemenang ronde ini".to_owned()
    };
    art.tracked(ui, &sub, cx, y + 138.0, 19.0, alpha(ICE, 0.85), Face::Semi, 1.7, Align::Center);
}

fn draw_match_over(art: &Art, ui: &Ui, target: &Snapshot, pointers: &[Pointer], time: f32, allow_rematch: bool) -> bool {
    art.bar(ui, 0.0, 0.0, ui.w, ui.h, alpha(BG, 0.56));
    let win_col = if target.winner >= 0 {
        player_color(target.winner as usize)
    } else {
        ICE
    };
    let pw = 620.0;
    let ph = 362.0;
    let x = ui.w * 0.5 - pw * 0.5;
    let y = ui.h * 0.5 - ph * 0.5 - 4.0;
    let cx = ui.w * 0.5;
    let beat = 0.5 + 0.5 * (time * 4.0).sin();
    art.panel(ui, x, y, pw, ph, win_col, 1.0);
    art.tracked(ui, "PERTANDINGAN SELESAI", cx, y + 24.0, 18.0, DIM, Face::Bold, 2.8, Align::Center);
    art.tracked(ui, "JUARA", cx, y + 54.0, 23.0, AMBER, Face::Bold, 6.0, Align::Center);

    let mut rematch = false;
    if target.winner >= 0 {
        let winner = target.winner as usize;
        art.ui_circle(ui, cx, y + 142.0, 96.0, alpha(win_col, 0.045 + 0.02 * beat));
        art.ui_circle(ui, cx, y + 142.0, 78.0, alpha(win_col, 0.07 + 0.03 * beat));
        art.tracked(
            ui,
            &format!("P{}", winner + 1),
            cx,
            y + 86.0,
            100.0,
            win_col,
            Face::Bold,
            4.0,
            Align::Center,
        );
        art.tracked(
            ui,
            &format!("{} POIN", target.players[winner].round_wins),
            cx,
            y + 190.0,
            19.0,
            alpha(ICE, 0.85),
            Face::Semi,
            2.0,
            Align::Center,
        );
    } else {
        art.tracked(ui, "TIDAK ADA JUARA", cx, y + 112.0, 46.0, ICE, Face::Bold, 2.0, Align::Center);
    }

    if allow_rematch {
        rematch = art.button(
            ui,
            pointers,
            cx - 170.0,
            y + 246.0,
            340.0,
            54.0,
            "MAIN LAGI",
            BTN_PRIMARY,
            true,
            time,
            23.0,
        );
    } else {
        art.tracked(
            ui,
            "MENUNGGU HOST MEMULAI ULANG...",
            cx,
            y + 262.0,
            18.0,
            AMBER,
            Face::Bold,
            1.7,
            Align::Center,
        );
    }
    let back_in = target.phase_t.max(0.0).ceil() as i32;
    art.tracked(
        ui,
        &format!("Kembali ke lobi dalam {} dtk", back_in),
        cx,
        y + 322.0,
        15.0,
        alpha(DIM, 0.80),
        Face::Semi,
        1.1,
        Align::Center,
    );
    rematch
}

/// Draws the world, HUD, overlays, exit button and controls for a match that is
/// past the lobby (countdown, playing, round over, match over). `target` is the
/// newest authoritative snapshot; `rendered` may be an interpolated copy.
#[allow(clippy::too_many_arguments)]
pub fn draw_match_ui(
    art: &Art,
    ui: &Ui,
    target: &Snapshot,
    rendered: &Snapshot,
    fx: &mut Fx,
    local_slot: Option<usize>,
    controls: &Controls,
    time: f32,
    dt: f32,
    allow_rematch: bool,
    pointers: &[Pointer],
) -> MatchAction {
    fx.update(target, time, dt);
    fx.draw_world(rendered, time, local_slot, ui);

    // HUD backing so the score cards stay readable over the neon halo.
    art.bar(ui, 0.0, 0.0, ui.w, 92.0, alpha(BG, 0.44));
    draw_score_cards(art, ui, target, local_slot);

    if target.phase == Phase::Playing {
        let storming = target.round_time >= lumen_brawl::game::STORM_HOLD;
        let beat = 0.5 + 0.5 * (time * 5.5).sin();
        let col = if storming {
            mix(HOT, AMBER, 0.35 + 0.30 * beat)
        } else {
            alpha(CYAN, 0.92)
        };
        art.tracked(
            ui,
            &format!("RONDE {}   /   {}", target.round.max(1), storm_status(target)),
            ui.w * 0.5,
            64.0,
            15.5,
            col,
            Face::Bold,
            1.3,
            Align::Center,
        );
    }

    let mut rematch = false;
    match target.phase {
        Phase::Countdown => draw_countdown(art, ui, target),
        Phase::RoundOver => draw_round_over(art, ui, target),
        Phase::MatchOver => {
            rematch = draw_match_over(art, ui, target, pointers, time, allow_rematch);
        }
        _ => {}
    }

    let back = art.button(
        ui,
        pointers,
        20.0,
        18.0,
        126.0,
        42.0,
        "< KELUAR",
        BTN_NEUTRAL,
        true,
        time,
        17.0,
    );

    if target.phase == Phase::Playing {
        let local = local_slot.and_then(|slot| target.players.get(slot)).copied();
        controls.draw(art, ui, local_slot, local, time);
    }

    MatchAction { back, rematch }
}

/// Panel shown in solo mode between matches (after MatchOver returns to lobby).
pub fn draw_solo_lobby(art: &Art, ui: &Ui, snap: &Snapshot, pointers: &[Pointer], time: f32) -> (bool, bool) {
    art.bar(ui, 0.0, 0.0, ui.w, ui.h, alpha(BG, 0.56));
    let pw = 620.0;
    let ph = 334.0;
    let x = ui.w * 0.5 - pw * 0.5;
    let y = ui.h * 0.5 - ph * 0.5 - 8.0;
    let cx = ui.w * 0.5;
    art.panel(ui, x, y, pw, ph, CYAN, 1.0);
    art.tracked(ui, "MODE SOLO", cx, y + 26.0, 18.0, CYAN, Face::Bold, 3.2, Align::Center);
    art.tracked(ui, "SIAP MAIN LAGI?", cx, y + 58.0, 54.0, ICE, Face::Bold, 2.2, Align::Center);
    art.text(
        ui,
        &format!("Kamu melawan 3 bot. Pertama ke {} poin menang.", snap.target),
        cx,
        y + 128.0,
        22.0,
        alpha(ICE, 0.84),
        Face::Semi,
        Align::Center,
    );

    let labels = [("P1", "KAMU", CYAN), ("P2", "BOT", MAGENTA), ("P3", "BOT", AMBER), ("P4", "BOT", LIME)];
    let chip_w = 128.0;
    let gap = 10.0;
    let total = chip_w * 4.0 + gap * 3.0;
    let sx = cx - total * 0.5;
    for (i, (name, tag, col)) in labels.iter().enumerate() {
        let rx = sx + i as f32 * (chip_w + gap);
        let ry = y + 168.0;
        art.bar(ui, rx, ry, chip_w, 42.0, alpha(*col, 0.085));
        art.bar_lines(ui, rx, ry, chip_w, 42.0, 1.2, alpha(*col, 0.42));
        art.bar(ui, rx, ry, 3.0, 42.0, *col);
        art.text(ui, name, rx + 14.0, ry + 6.0, 22.0, *col, Face::Bold, Align::Left);
        art.tracked(ui, tag, rx + chip_w - 10.0, ry + 14.0, 12.5, alpha(ICE, 0.65), Face::Semi, 1.0, Align::Right);
    }

    let start = art.button(
        ui,
        pointers,
        cx - 170.0,
        y + 228.0,
        340.0,
        54.0,
        "MAIN LAGI",
        BTN_LIME,
        true,
        time,
        23.0,
    );
    art.tracked(
        ui,
        "Tekan MAIN LAGI untuk memulai pertandingan baru.",
        cx,
        y + 294.0,
        15.0,
        alpha(DIM, 0.80),
        Face::Semi,
        1.0,
        Align::Center,
    );

    let back = art.button(ui, pointers, 20.0, 18.0, 126.0, 42.0, "< KELUAR", BTN_NEUTRAL, true, time, 17.0);
    (back, start)
}

/// Panel for a client that has joined a host still sitting in the lobby.
pub fn draw_client_lobby(
    art: &Art,
    ui: &Ui,
    snap: &Snapshot,
    local_slot: Option<usize>,
    pointers: &[Pointer],
    time: f32,
) -> bool {
    art.bar(ui, 0.0, 0.0, ui.w, ui.h, alpha(BG, 0.56));
    let pw = 620.0;
    let ph = 344.0;
    let x = ui.w * 0.5 - pw * 0.5;
    let y = ui.h * 0.5 - ph * 0.5 - 8.0;
    let cx = ui.w * 0.5;
    art.panel(ui, x, y, pw, ph, CYAN, 1.0);
    art.tracked(ui, "TERHUBUNG KE HOST", cx, y + 26.0, 18.0, CYAN, Face::Bold, 3.2, Align::Center);
    art.tracked(ui, "MENUNGGU HOST", cx, y + 58.0, 54.0, ICE, Face::Bold, 2.2, Align::Center);
    let me = local_slot.unwrap_or(0);
    art.text(
        ui,
        &format!("Kamu masuk sebagai P{}. Host akan segera memulai.", me + 1),
        cx,
        y + 128.0,
        21.0,
        alpha(ICE, 0.84),
        Face::Semi,
        Align::Center,
    );

    let active: Vec<usize> = (0..MAX_PLAYERS).filter(|&s| snap.players[s].active()).collect();
    let count = active.len().max(1) as f32;
    let chip_w = 112.0;
    let gap = 10.0;
    let total = chip_w * count + gap * (count - 1.0);
    let sx = cx - total * 0.5;
    for (i, &slot) in active.iter().enumerate() {
        let col = player_color(slot);
        let rx = sx + i as f32 * (chip_w + gap);
        let ry = y + 164.0;
        let is_me = local_slot == Some(slot);
        art.bar(ui, rx, ry, chip_w, 62.0, alpha(col, if is_me { 0.13 } else { 0.07 }));
        art.bar_lines(ui, rx, ry, chip_w, 62.0, 1.3, alpha(col, if is_me { 0.75 } else { 0.40 }));
        art.ui_circle(ui, rx + chip_w * 0.5, ry + 24.0, 11.0, alpha(col, 0.22));
        art.ui_circle(ui, rx + chip_w * 0.5, ry + 24.0, 6.0, col);
        art.tracked(
            ui,
            &format!("P{}", slot + 1),
            rx + chip_w * 0.5,
            ry + 38.0,
            16.0,
            alpha(ICE, 0.86),
            Face::Bold,
            1.4,
            Align::Center,
        );
    }

    art.text(
        ui,
        "Host bisa memulai setelah semua pemain masuk.",
        cx,
        y + 246.0,
        17.5,
        alpha(DIM, 0.90),
        Face::Semi,
        Align::Center,
    );
    let dots = (time * 2.2) as i32 % 4;
    let mut wait = "MENUNGGU".to_owned();
    for _ in 0..dots {
        wait.push('.');
    }
    art.tracked(ui, &wait, cx, y + 286.0, 18.0, alpha(CYAN, 0.85), Face::Bold, 2.4, Align::Center);

    art.button(ui, pointers, 20.0, 18.0, 126.0, 42.0, "< KELUAR", BTN_NEUTRAL, true, time, 17.0)
}
