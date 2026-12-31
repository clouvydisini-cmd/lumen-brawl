//! Join screen: automatic host list on the left, numeric keypad and manual IP
//! entry on the right, plus the connecting modal.

use std::net::{Ipv4Addr, SocketAddr};

use macroquad::prelude::*;

use lumen_brawl::net::{ClientNet, DiscoveredHost};
use lumen_brawl::protocol::{Phase, DISCOVERY_PORT};

use crate::art::{
    alpha, inside, Align, Art, ButtonStyle, Face, Pointer, Ui, AMBER, BG, BTN_CYAN, BTN_DANGER, BTN_NEUTRAL, CYAN,
    DIM, HOT, ICE, LIME, MAGENTA,
};
use crate::input::FrameInput;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinAction {
    None,
    Back,
    Rescan,
    Connect(SocketAddr),
}

fn host_status(host: &DiscoveredHost) -> (Color, bool) {
    if host.phase == Phase::Lobby && host.players < host.max {
        (LIME, true)
    } else if host.players >= host.max {
        (HOT, false)
    } else {
        (AMBER, false)
    }
}

fn draw_host_row(art: &Art, ui: &Ui, host: &DiscoveredHost, x: f32, y: f32, w: f32, h: f32, pointers: &[Pointer]) -> bool {
    let (col, joinable) = host_status(host);
    let rect = ui.rect(x, y, w, h);
    let hovered = joinable && pointers.iter().any(|p| p.is_down() && inside(rect, p.pos));
    let clicked = joinable && pointers.iter().any(|p| p.started() && inside(rect, p.pos));

    art.bar(ui, x, y, w, h, alpha(col, if hovered { 0.16 } else { 0.075 }));
    art.bar_lines(ui, x, y, w, h, 1.4, alpha(col, if hovered { 0.85 } else { 0.42 }));
    art.bar(ui, x, y, 4.0, h, alpha(col, if joinable { 0.95 } else { 0.5 }));
    art.ui_circle(ui, x + 28.0, y + h * 0.5, 12.0, alpha(col, 0.18));
    art.ui_circle(ui, x + 28.0, y + h * 0.5, 6.0, alpha(col, if joinable { 0.95 } else { 0.62 }));

    art.text(ui, &host.addr.ip().to_string(), x + 52.0, y + 7.0, 25.0, if joinable { ICE } else { alpha(ICE, 0.68) }, Face::Bold, Align::Left);
    let line = if host.players >= host.max {
        format!("PENUH / {}/{} PEMAIN", host.players, host.max)
    } else if host.phase == Phase::Lobby {
        format!("LOBI SIAP / {}/{} PEMAIN", host.players, host.max)
    } else {
        format!("SEDANG BERTANDING / {}/{}", host.players, host.max)
    };
    art.tracked(ui, &line, x + 52.0, y + 37.0, 14.5, alpha(col, 0.92), Face::Bold, 1.2, Align::Left);
    if joinable {
        art.tracked(
            ui,
            if hovered { "MASUK >" } else { "PILIH >" },
            x + w - 14.0,
            y + h * 0.5 - 10.0,
            15.0,
            alpha(CYAN, if hovered { 1.0 } else { 0.72 }),
            Face::Bold,
            1.5,
            Align::Right,
        );
    }
    clicked
}

fn draw_radar(art: &Art, ui: &Ui, cx: f32, cy: f32, time: f32) {
    for (r, a) in [(70.0, 0.10), (48.0, 0.13), (26.0, 0.18)] {
        art.ui_ring(ui, cx, cy, r, 1.5, alpha(CYAN, a));
    }
    art.bar(ui, cx - 78.0, cy - 1.0, 156.0, 1.4, alpha(CYAN, 0.10));
    art.bar(ui, cx - 1.0, cy - 78.0, 1.4, 156.0, alpha(CYAN, 0.10));
    let sweep = (time * 140.0).rem_euclid(360.0);
    art.ui_arc(ui, cx, cy, 20.0, 50.0, sweep, 58.0, alpha(CYAN, 0.055));
    let angle = sweep.to_radians();
    let dot = vec2(cx + angle.cos() * 59.0, cy + angle.sin() * 59.0);
    art.ui_circle(ui, dot.x, dot.y, 8.0, alpha(CYAN, 0.20));
    art.ui_circle(ui, dot.x, dot.y, 3.6, alpha(ICE, 0.92));
    art.ui_circle(ui, cx, cy, 4.0, CYAN);
}

/// Main join screen. Returns an action for the app layer to execute.
#[allow(clippy::too_many_arguments)]
pub fn draw_join_screen(
    art: &Art,
    ui: &Ui,
    input: &FrameInput,
    time: f32,
    net: &ClientNet,
    ip_text: &mut String,
    notice: Option<&str>,
) -> JoinAction {
    let pointers = &input.pointers;
    let mut result = JoinAction::None;

    // Desktop keyboard editing for the manual IP field.
    for &ch in &input.chars {
        if (ch.is_ascii_digit() || ch == '.') && ip_text.len() < 15 {
            ip_text.push(ch);
        }
    }
    if input.backspace {
        ip_text.pop();
    }

    // Start to the right of the back button so the header never overlaps it.
    let left = 184.0;
    art.bar(ui, left, 36.0, 3.0, 20.0, MAGENTA);
    art.tracked(ui, "MULTIPLAYER OFFLINE / HOTSPOT", left + 14.0, 35.0, 15.5, MAGENTA, Face::Bold, 2.4, Align::Left);
    art.text(ui, "JOIN HOTSPOT", left - 2.0, 52.0, 48.0, ICE, Face::Bold, Align::Left);
    art.text(
        ui,
        "Satu hotspot. Satu host. Sampai 4 pemain.",
        left,
        108.0,
        20.0,
        alpha(DIM, 0.92),
        Face::Semi,
        Align::Left,
    );

    if art.button(ui, pointers, 20.0, 18.0, 126.0, 42.0, "< KELUAR", BTN_NEUTRAL, true, time, 17.0) {
        result = JoinAction::Back;
    }

    let top = 148.0;
    let ph = 492.0;
    let gap = if ui.w < 1100.0 { 22.0 } else { 28.0 };
    let avail = ui.w - 2.0 * 48.0 - gap;
    let lw = avail * 0.545;
    let rw = avail - lw;
    let lx = 48.0;
    let rx = lx + lw + gap;

    // ----- Left: discovered hosts -----
    art.panel(ui, lx, top, lw, ph, CYAN, 0.94);
    art.tracked(ui, "HOST TERDEKAT", lx + 24.0, top + 20.0, 18.0, CYAN, Face::Bold, 2.2, Align::Left);
    let host_count = net.hosts().len();
    let scan_label = if host_count > 0 {
        format!("{} DITEMUKAN", host_count)
    } else {
        "MENCARI...".to_owned()
    };
    art.tracked(
        ui,
        &scan_label,
        lx + lw - 24.0,
        top + 23.0,
        14.0,
        alpha(if host_count > 0 { LIME } else { DIM }, 0.88),
        Face::Bold,
        1.4,
        Align::Right,
    );

    if host_count == 0 {
        draw_radar(art, ui, lx + lw * 0.5, top + 170.0, time);
        art.text(ui, "Belum ada host ditemukan.", lx + lw * 0.5, top + 266.0, 23.0, alpha(ICE, 0.85), Face::Semi, Align::Center);
        art.text(
            ui,
            "Pastikan hotspot aktif dan host sudah",
            lx + lw * 0.5,
            top + 302.0,
            17.0,
            alpha(DIM, 0.90),
            Face::Semi,
            Align::Center,
        );
        art.text(
            ui,
            "menekan HOST HOTSPOT di HP-nya.",
            lx + lw * 0.5,
            top + 326.0,
            17.0,
            alpha(DIM, 0.90),
            Face::Semi,
            Align::Center,
        );
    } else {
        let row_h = 66.0;
        let row_gap = 8.0;
        let row_w = lw - 40.0;
        for (i, host) in net.hosts().iter().take(4).enumerate() {
            let ry = top + 58.0 + i as f32 * (row_h + row_gap);
            if draw_host_row(art, ui, host, lx + 20.0, ry, row_w, row_h, pointers) {
                if result == JoinAction::None {
                    result = JoinAction::Connect(host.addr);
                }
            }
        }
    }
    if art.button(ui, pointers, lx + 24.0, top + ph - 58.0, 190.0, 42.0, "CARI LAGI", BTN_CYAN, true, time, 17.5) {
        result = JoinAction::Rescan;
    }
    art.text(
        ui,
        "Host yang sedang bertanding akan tampil, tapi belum bisa dimasuki.",
        lx + 228.0,
        top + ph - 46.0,
        14.5,
        alpha(DIM, 0.78),
        Face::Semi,
        Align::Left,
    );

    // ----- Right: manual IP + keypad -----
    art.panel(ui, rx, top, rw, ph, AMBER, 0.94);
    art.tracked(ui, "MASUK MANUAL", rx + 24.0, top + 20.0, 18.0, AMBER, Face::Bold, 2.2, Align::Left);
    match notice {
        Some(text) => {
            art.text(ui, text, rx + 24.0, top + 46.0, 15.5, alpha(HOT, 0.96), Face::Semi, Align::Left);
        }
        None => {
            art.text(
                ui,
                "Ketik IP host kalau host tidak muncul.",
                rx + 24.0,
                top + 46.0,
                15.5,
                alpha(DIM, 0.88),
                Face::Semi,
                Align::Left,
            );
        }
    }

    let box_w = rw - 40.0;
    let box_y = top + 74.0;
    art.bar(ui, rx + 20.0, box_y, box_w, 52.0, alpha(Color::new(0.02, 0.03, 0.08, 1.0), 0.92));
    art.bar_lines(ui, rx + 20.0, box_y, box_w, 52.0, 1.5, alpha(AMBER, 0.46));
    art.bar(ui, rx + 20.0, box_y, 3.0, 52.0, AMBER);
    if ip_text.is_empty() {
        art.text(ui, "192.168.43.1", rx + 36.0, box_y + 10.0, 25.0, alpha(DIM, 0.36), Face::Semi, Align::Left);
    } else {
        let tw = art.text(ui, ip_text, rx + 36.0, box_y + 10.0, 26.0, ICE, Face::Bold, Align::Left);
        if (time * 2.0) as i32 % 2 == 0 && ip_text.len() < 15 {
            art.bar(ui, rx + 40.0 + tw, box_y + 12.0, 2.0, 28.0, alpha(AMBER, 0.9));
        }
    }

    let key_gap = 8.0;
    let key_h = 50.0;
    let key_w = (box_w - key_gap * 2.0) / 3.0;
    let keys = ["1", "2", "3", "4", "5", "6", "7", "8", "9", ".", "0", "DEL"];
    let key_top = top + 142.0;
    for (i, key) in keys.iter().enumerate() {
        let row = i / 3;
        let col = i % 3;
        let kx = rx + 20.0 + col as f32 * (key_w + key_gap);
        let ky = key_top + row as f32 * (key_h + key_gap);
        let style = if *key == "DEL" { BTN_DANGER } else { BTN_NEUTRAL };
        if art.button(ui, pointers, kx, ky, key_w, key_h, key, style, true, time, 23.0) {
            if *key == "DEL" {
                ip_text.pop();
            } else if ip_text.len() < 15 {
                ip_text.push_str(key);
            }
        }
    }

    let parsed: Option<Ipv4Addr> = ip_text.trim().parse().ok();
    let connect_y = key_top + 4.0 * key_h + 3.0 * key_gap + 16.0;
    let connect_style = ButtonStyle { accent: AMBER, filled: true };
    let clicked_connect = art.button(
        ui,
        pointers,
        rx + 20.0,
        connect_y,
        box_w,
        50.0,
        "HUBUNGKAN",
        connect_style,
        parsed.is_some(),
        time,
        21.0,
    );
    if (clicked_connect || input.enter) && parsed.is_some() && result == JoinAction::None {
        result = JoinAction::Connect(SocketAddr::from((parsed.unwrap(), DISCOVERY_PORT)));
    }

    art.text(
        ui,
        "Kedua HP harus terhubung ke hotspot yang sama.",
        ui.w * 0.5,
        664.0,
        15.5,
        alpha(DIM, 0.80),
        Face::Semi,
        Align::Center,
    );

    result
}

/// Modal shown while a JOIN is waiting for WELCOME. Returns true on cancel.
pub fn draw_joining_modal(art: &Art, ui: &Ui, pointers: &[Pointer], target: SocketAddr, time: f32) -> bool {
    art.bar(ui, 0.0, 0.0, ui.w, ui.h, alpha(BG, 0.68));
    let pw = 520.0;
    let ph = 266.0;
    let x = ui.w * 0.5 - pw * 0.5;
    let y = ui.h * 0.5 - ph * 0.5 - 8.0;
    let cx = ui.w * 0.5;
    art.panel(ui, x, y, pw, ph, CYAN, 1.0);

    art.ui_ring(ui, cx, y + 50.0, 24.0, 3.0, alpha(CYAN, 0.18));
    art.ui_arc(ui, cx, y + 50.0, 21.0, 5.0, time * 290.0, 100.0, CYAN);
    art.ui_circle(ui, cx, y + 50.0, 5.0, alpha(ICE, 0.92));
    art.tracked(ui, "MENGHUBUNGKAN", cx, y + 88.0, 21.0, CYAN, Face::Bold, 3.2, Align::Center);
    art.text(ui, &target.ip().to_string(), cx, y + 120.0, 34.0, ICE, Face::Bold, Align::Center);
    art.text(ui, "Pastikan hotspot tetap aktif.", cx, y + 164.0, 17.0, alpha(DIM, 0.90), Face::Semi, Align::Center);
    art.button(ui, pointers, cx - 95.0, y + 198.0, 190.0, 46.0, "BATAL", BTN_DANGER, true, time, 19.0)
}
