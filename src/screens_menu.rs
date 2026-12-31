//! Title screen, hotspot host lobby and the small notification toast.

use std::net::Ipv4Addr;

use macroquad::prelude::*;

use lumen_brawl::protocol::{Snapshot, KIND_HUMAN, MAX_PLAYERS};

use crate::art::{
    alpha, player_color, Align, Art, Face, Pointer, Ui, AMBER, BG, BTN_AMBER, BTN_MAGENTA, BTN_NEUTRAL,
    BTN_PRIMARY, CYAN, DEEP_DIM, DIM, ICE, LIME, MAGENTA, PANEL,
};
use crate::input::FrameInput;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TitleAction {
    None,
    Solo,
    Host,
    Join,
}

pub fn draw_title(art: &Art, ui: &Ui, input: &FrameInput, time: f32) -> TitleAction {
    let left = if ui.w < 1100.0 { 52.0 } else { 64.0 };
    let btn_w = if ui.w < 1100.0 { 340.0 } else { 370.0 };

    // Small brand line at the very top.
    art.ui_circle(ui, left + 6.0, 42.0, 5.0, CYAN);
    art.ui_circle(ui, left + 6.0, 42.0, 11.0, alpha(CYAN, 0.12));
    art.tracked(
        ui,
        "LUMEN BRAWL  /  ANDROID  /  OFFLINE",
        left + 24.0,
        33.0,
        14.0,
        alpha(DIM, 0.72),
        Face::Semi,
        1.8,
        Align::Left,
    );

    // Kicker.
    art.bar(ui, left, 107.0, 3.0, 22.0, CYAN);
    art.tracked(
        ui,
        "NEON ARENA BRAWL  /  2-4 PEMAIN",
        left + 14.0,
        106.0,
        18.0,
        CYAN,
        Face::Bold,
        2.4,
        Align::Left,
    );

    // Logo, two stacked words with a magenta echo behind BRAWL.
    art.tracked(ui, "LUMEN", left - 3.0, 126.0, 104.0, ICE, Face::Bold, 3.6, Align::Left);
    art.tracked(
        ui,
        "BRAWL",
        left + 1.0,
        222.0,
        104.0,
        alpha(MAGENTA, 0.34),
        Face::Bold,
        3.8,
        Align::Left,
    );
    art.tracked(ui, "BRAWL", left - 3.0, 218.0, 104.0, CYAN, Face::Bold, 3.8, Align::Left);

    // Accent bar and pitch.
    art.bar(ui, left, 338.0, 150.0, 4.0, CYAN);
    art.bar(ui, left + 158.0, 338.0, 72.0, 4.0, alpha(MAGENTA, 0.85));
    art.bar(ui, left + 238.0, 338.0, 28.0, 4.0, alpha(AMBER, 0.65));
    art.text(
        ui,
        "Serap cahaya. Dash. Jatuhkan lawan",
        left,
        354.0,
        25.0,
        alpha(ICE, 0.90),
        Face::Semi,
        Align::Left,
    );
    art.text(
        ui,
        "dari ring yang terus menyusut.",
        left,
        386.0,
        25.0,
        alpha(ICE, 0.90),
        Face::Semi,
        Align::Left,
    );

    // Menu buttons.
    let mut action = TitleAction::None;
    if art.button(ui, &input.pointers, left, 428.0, btn_w, 54.0, "MAIN SOLO (3 BOT)", BTN_PRIMARY, true, time, 22.0) {
        action = TitleAction::Solo;
    }
    if art.button(ui, &input.pointers, left, 494.0, btn_w, 54.0, "HOST HOTSPOT", BTN_MAGENTA, true, time, 22.0) {
        action = TitleAction::Host;
    }
    if art.button(ui, &input.pointers, left, 560.0, btn_w, 54.0, "JOIN HOTSPOT", BTN_AMBER, true, time, 22.0) {
        action = TitleAction::Join;
    }
    art.text(
        ui,
        "Sendirian lawan bot, atau 2-4 pemain lewat satu hotspot.",
        left,
        632.0,
        18.0,
        alpha(DIM, 0.86),
        Face::Semi,
        Align::Left,
    );
    art.tracked(
        ui,
        "OFFLINE / TANPA INTERNET / TANPA AKUN",
        left,
        680.0,
        13.5,
        alpha(DEEP_DIM, 0.92),
        Face::Semi,
        1.8,
        Align::Left,
    );

    // Hologram illustration on the right half.
    let cx = ui.w * 0.75;
    let cy = 348.0 + 6.0 * (time * 0.7).sin();
    let radius = (ui.w * 0.185).clamp(165.0, 255.0);
    art.title_arena(ui, cx, cy, radius, time);
    art.tracked(
        ui,
        "TANGKAP CAHAYA  /  DASH  /  BERTAHAN",
        cx,
        cy + radius + 26.0,
        14.5,
        alpha(CYAN, 0.72),
        Face::Bold,
        1.8,
        Align::Center,
    );

    action
}

/// Host lobby: shows the hotspot address, connected players and the start button.
/// Returns `(back, start)`.
pub fn draw_host_lobby(
    art: &Art,
    ui: &Ui,
    snap: &Snapshot,
    ips: &[Ipv4Addr],
    pointers: &[Pointer],
    time: f32,
) -> (bool, bool) {
    art.bar(ui, 0.0, 0.0, ui.w, ui.h, alpha(BG, 0.58));
    let pw = (ui.w - 120.0).clamp(620.0, 790.0);
    let ph = 580.0;
    let x = ui.w * 0.5 - pw * 0.5;
    let y = 70.0;
    let cx = ui.w * 0.5;
    let humans = snap
        .players
        .iter()
        .filter(|p| p.active() && p.kind == KIND_HUMAN)
        .count();
    let ready = humans >= 2;

    art.panel(ui, x, y, pw, ph, MAGENTA, 1.0);
    art.tracked(ui, "MULTIPLAYER OFFLINE / HOTSPOT", x + 38.0, y + 24.0, 16.0, MAGENTA, Face::Bold, 2.6, Align::Left);
    art.text(ui, "HOST HOTSPOT", x + 36.0, y + 44.0, 46.0, ICE, Face::Bold, Align::Left);
    art.tracked(
        ui,
        &format!("{} / 4 PEMAIN", humans),
        x + pw - 38.0,
        y + 58.0,
        18.0,
        if ready { LIME } else { AMBER },
        Face::Bold,
        1.8,
        Align::Right,
    );

    art.text(
        ui,
        "Aktifkan hotspot di HP ini, lalu minta teman membuka JOIN HOTSPOT.",
        x + 38.0,
        y + 104.0,
        19.5,
        alpha(ICE, 0.82),
        Face::Semi,
        Align::Left,
    );
    art.text(
        ui,
        "Mereka akan melihat nama host ini di daftar HOST TERDEKAT.",
        x + 38.0,
        y + 130.0,
        19.5,
        alpha(DIM, 0.90),
        Face::Semi,
        Align::Left,
    );

    // Hotspot IP chip.
    let chip_x = x + 36.0;
    let chip_w = pw - 72.0;
    let chip_y = y + 166.0;
    art.bar(ui, chip_x, chip_y, chip_w, 46.0, alpha(CYAN, 0.075));
    art.bar_lines(ui, chip_x, chip_y, chip_w, 46.0, 1.3, alpha(CYAN, 0.34));
    art.bar(ui, chip_x, chip_y, 3.0, 46.0, CYAN);
    art.tracked(ui, "IP HOTSPOT", chip_x + 18.0, chip_y + 15.0, 14.0, alpha(CYAN, 0.85), Face::Bold, 1.9, Align::Left);
    match ips.first() {
        Some(ip) => {
            art.text(ui, &ip.to_string(), chip_x + 152.0, chip_y + 7.0, 26.0, ICE, Face::Bold, Align::Left);
        }
        None => {
            art.text(
                ui,
                "Tidak terbaca - JOIN otomatis tetap bisa dipakai",
                chip_x + 152.0,
                chip_y + 12.0,
                17.5,
                alpha(AMBER, 0.92),
                Face::Semi,
                Align::Left,
            );
        }
    }

    // Four player slots.
    for slot in 0..MAX_PLAYERS {
        let rx = x + 36.0;
        let ry = y + 226.0 + slot as f32 * 60.0;
        let rw = pw - 72.0;
        let rh = 50.0;
        let p = snap.players[slot];
        if p.active() && p.kind == KIND_HUMAN {
            let col = player_color(slot);
            art.bar(ui, rx, ry, rw, rh, alpha(col, if slot == 0 { 0.115 } else { 0.085 }));
            art.bar_lines(ui, rx, ry, rw, rh, 1.4, alpha(col, 0.52));
            art.bar(ui, rx, ry, 4.0, rh, col);
            art.ui_circle(ui, rx + 34.0, ry + 25.0, 12.0, alpha(col, 0.22));
            art.ui_circle(ui, rx + 34.0, ry + 25.0, 6.5, col);
            art.text(ui, &format!("P{}", slot + 1), rx + 58.0, ry + 6.0, 27.0, col, Face::Bold, Align::Left);
            let tag = if slot == 0 { "HOST / KAMU" } else { "PEMAIN TERHUBUNG" };
            art.tracked(ui, tag, rx + 100.0, ry + 16.0, 15.0, alpha(ICE, 0.64), Face::Semi, 1.2, Align::Left);
            art.tracked(ui, "SIAP", rx + rw - 18.0, ry + 15.0, 16.0, alpha(LIME, 0.95), Face::Bold, 1.8, Align::Right);
            let beat = 0.5 + 0.5 * (time * 4.0 + slot as f32).sin();
            art.ui_circle(ui, rx + rw - 78.0, ry + 25.0, 4.0, alpha(LIME, 0.55 + 0.4 * beat));
        } else {
            art.bar(ui, rx, ry, rw, rh, alpha(PANEL, 0.28));
            art.bar_lines(ui, rx, ry, rw, rh, 1.2, alpha(DIM, 0.22));
            art.ui_ring(ui, rx + 34.0, ry + 25.0, 11.0, 1.6, alpha(DIM, 0.32));
            art.text(ui, &format!("P{}", slot + 1), rx + 58.0, ry + 8.0, 25.0, alpha(DIM, 0.36), Face::Bold, Align::Left);
            art.tracked(
                ui,
                "MENUNGGU PEMAIN...",
                rx + 100.0,
                ry + 17.0,
                14.5,
                alpha(DIM, 0.48),
                Face::Semi,
                1.2,
                Align::Left,
            );
        }
    }

    let info = if ready {
        "Semua siap. Tekan MULAI saat pemain sudah lengkap.".to_owned()
    } else {
        "Butuh minimal 2 pemain. Minta teman bergabung dulu.".to_owned()
    };
    art.text(
        ui,
        &info,
        cx,
        y + 476.0,
        18.0,
        if ready { alpha(LIME, 0.92) } else { alpha(AMBER, 0.92) },
        Face::Semi,
        Align::Center,
    );

    let label = if ready {
        "MULAI PERTANDINGAN".to_owned()
    } else {
        format!("TUNGGU PEMAIN LAIN ({}/2)", humans)
    };
    let start = art.button(ui, pointers, x + 36.0, y + 502.0, pw - 72.0, 56.0, &label, BTN_PRIMARY, ready, time, 22.0);
    let back = art.button(ui, pointers, 20.0, 18.0, 126.0, 42.0, "< KELUAR", BTN_NEUTRAL, true, time, 17.0);
    (back, start)
}

/// Short pill at the top of the screen, used for connection errors.
pub fn draw_toast(art: &Art, ui: &Ui, message: &str) {
    let text_w = art.text_w(ui, message, 20.0, Face::Semi);
    let w = (text_w + 76.0).min(ui.w - 40.0);
    let x = (ui.w - w) * 0.5;
    let y = 16.0;
    art.bar(ui, x, y, w, 46.0, alpha(BG, 0.94));
    art.bar_lines(ui, x, y, w, 46.0, 1.4, alpha(AMBER, 0.70));
    art.bar(ui, x, y, 4.0, 46.0, AMBER);
    art.ui_circle(ui, x + 24.0, y + 23.0, 4.0, AMBER);
    art.text(ui, message, ui.w * 0.5 + 4.0, y + 10.0, 20.0, ICE, Face::Semi, Align::Center);
}
