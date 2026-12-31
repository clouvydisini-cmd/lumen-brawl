//! Application state machine and the main loop.

use std::net::Ipv4Addr;
use std::time::Instant;

use macroquad::prelude::*;

use lumen_brawl::game::{Game, TICK};
use lumen_brawl::net::{ClientNet, HostNet};
use lumen_brawl::protocol::{Phase, Snapshot};

use crate::art::{Art, Fx, Ui};
use crate::input::{collect_input, Controls, FrameInput};
use crate::screens_join::{draw_join_screen, draw_joining_modal, JoinAction};
use crate::screens_match::{draw_client_lobby, draw_match_ui, draw_solo_lobby};
use crate::screens_menu::{draw_host_lobby, draw_title, draw_toast, TitleAction};

pub struct SoloState {
    pub game: Game,
    pub acc: f32,
    pub fx: Fx,
    pub controls: Controls,
}

pub struct HostState {
    pub game: Game,
    pub net: HostNet,
    pub acc: f32,
    pub state_acc: f32,
    pub fx: Fx,
    pub controls: Controls,
    pub ips: Vec<Ipv4Addr>,
}

pub struct JoinState {
    pub net: ClientNet,
    pub ip_text: String,
    pub notice: Option<String>,
}

pub struct ClientState {
    pub net: ClientNet,
    pub fx: Fx,
    pub prev: Option<Snapshot>,
    pub curr: Option<Snapshot>,
    pub alpha: f32,
    pub controls: Controls,
}

pub enum Mode {
    Title,
    Solo(SoloState),
    Host(HostState),
    Join(JoinState),
    Client(ClientState),
}

pub enum Act {
    None,
    Title(Option<String>),
    Solo,
    Host,
    Join,
    EnterClient,
}

struct App {
    art: Art,
    mode: Mode,
    notice: Option<(String, f64)>,
}

fn fresh_seed() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x1234_5678);
    nanos ^ get_time().to_bits().rotate_left(17) ^ 0x9E37_79B9_7F4A_7C15
}

impl App {
    fn set_notice(&mut self, message: impl Into<String>) {
        self.notice = Some((message.into(), get_time() as f64 + 4.2));
    }

    fn finish(&mut self, act: Act, mode: Mode, now: Instant, ui: &Ui) {
        match act {
            Act::None => {
                self.mode = mode;
            }
            Act::Title(message) => {
                self.mode = Mode::Title;
                self.notice = None;
                if let Some(message) = message {
                    self.set_notice(message);
                }
            }
            Act::Solo => {
                let mut game = Game::new_solo(fresh_seed());
                game.start_match();
                self.mode = Mode::Solo(SoloState {
                    game,
                    acc: 0.0,
                    fx: Fx::new(),
                    controls: Controls::new(ui),
                });
                self.notice = None;
            }
            Act::Host => {
                self.notice = None;
                match HostNet::bind() {
                    Ok(net) => {
                        let ips = net.local_ips();
                        self.mode = Mode::Host(HostState {
                            game: Game::new_host(fresh_seed()),
                            net,
                            acc: 0.0,
                            state_acc: 1.0,
                            fx: Fx::new(),
                            controls: Controls::new(ui),
                            ips,
                        });
                    }
                    Err(_) => {
                        self.mode = Mode::Title;
                        self.set_notice("Gagal membuka host di port 47800. Tutup aplikasi lain lalu coba lagi.");
                    }
                }
            }
            Act::Join => {
                self.notice = None;
                match ClientNet::bind() {
                    Ok(mut net) => {
                        net.begin_scan(now);
                        self.mode = Mode::Join(JoinState {
                            net,
                            ip_text: String::new(),
                            notice: None,
                        });
                    }
                    Err(_) => {
                        self.mode = Mode::Title;
                        self.set_notice("Gagal menyiapkan koneksi jaringan. Coba lagi.");
                    }
                }
            }
            Act::EnterClient => {
                self.notice = None;
                if let Mode::Join(join) = mode {
                    self.mode = Mode::Client(ClientState {
                        net: join.net,
                        fx: Fx::new(),
                        prev: None,
                        curr: None,
                        alpha: 0.0,
                        controls: Controls::new(ui),
                    });
                } else {
                    self.mode = mode;
                }
            }
        }
    }
}

pub async fn run() {
    macroquad::input::simulate_mouse_with_touch(false);
    let mut app = App {
        art: Art::new(),
        mode: Mode::Title,
        notice: None,
    };

    loop {
        let dt = get_frame_time().clamp(0.0, 0.1);
        let time = get_time() as f32;
        let now = Instant::now();
        let ui = Ui::from_screen(screen_width(), screen_height());
        let input = collect_input(&ui);

        app.art.background(&ui, time);
        let mode = std::mem::replace(&mut app.mode, Mode::Title);
        let (act, mode) = step_mode(&app.art, mode, &ui, &input, time, now, dt);
        app.finish(act, mode, now, &ui);

        let expired = app
            .notice
            .as_ref()
            .map(|(_, until)| get_time() as f64 > *until)
            .unwrap_or(false);
        if expired {
            app.notice = None;
        }
        if let Some((message, _)) = &app.notice {
            draw_toast(&app.art, &ui, message);
        }

        next_frame().await;
    }
}

fn step_mode(
    art: &Art,
    mode: Mode,
    ui: &Ui,
    input: &FrameInput,
    time: f32,
    now: Instant,
    dt: f32,
) -> (Act, Mode) {
    match mode {
        Mode::Title => {
            let act = match draw_title(art, ui, input, time) {
                TitleAction::None => Act::None,
                TitleAction::Solo => Act::Solo,
                TitleAction::Host => Act::Host,
                TitleAction::Join => Act::Join,
            };
            (act, Mode::Title)
        }
        Mode::Solo(state) => step_solo(art, ui, input, time, dt, state),
        Mode::Host(state) => step_host(art, ui, input, time, now, dt, state),
        Mode::Join(state) => step_join(art, ui, input, time, now, state),
        Mode::Client(state) => step_client(art, ui, input, time, now, dt, state),
    }
}

fn step_solo(
    art: &Art,
    ui: &Ui,
    input: &FrameInput,
    time: f32,
    dt: f32,
    mut state: SoloState,
) -> (Act, Mode) {
    if input.back {
        return (Act::Title(None), Mode::Solo(state));
    }

    // Between matches the solo game returns to the lobby phase; show a simple
    // replay panel instead of the network lobby.
    if state.game.phase() == Phase::Lobby {
        state.controls.cancel();
        let snapshot = state.game.snapshot();
        state.fx.update(&snapshot, time, dt);
        state.fx.draw_world(&snapshot, time, None, ui);
        let (back, start) = draw_solo_lobby(art, ui, &snapshot, &input.pointers, time);
        if back {
            return (Act::Title(None), Mode::Solo(state));
        }
        if start {
            state.game.start_match();
            state.acc = 0.0;
        }
        return (Act::None, Mode::Solo(state));
    }

    let phase = state.game.phase();
    let local_input = state.controls.sample(ui, input, phase);
    state.acc += dt;
    let mut steps = 0;
    let mut applied = false;
    while state.acc >= TICK && steps < 6 {
        if !applied {
            state.game.set_input(0, local_input);
            applied = true;
        }
        state.game.tick(TICK);
        state.acc -= TICK;
        steps += 1;
    }
    if state.acc > 0.1 {
        state.acc = 0.1;
    }

    let snapshot = state.game.snapshot();
    let action = draw_match_ui(
        art,
        ui,
        &snapshot,
        &snapshot,
        &mut state.fx,
        Some(0),
        &state.controls,
        time,
        dt,
        true,
        &input.pointers,
    );
    if action.back {
        return (Act::Title(None), Mode::Solo(state));
    }
    if action.rematch && state.game.phase() == Phase::MatchOver {
        state.game.start_match();
        state.acc = 0.0;
    }
    (Act::None, Mode::Solo(state))
}

fn host_lobby_frame(
    art: &Art,
    ui: &Ui,
    input: &FrameInput,
    time: f32,
    dt: f32,
    now: Instant,
    state: &mut HostState,
) -> (bool, bool) {
    state.controls.cancel();
    let snapshot = state.game.snapshot();
    state.fx.update(&snapshot, time, dt);
    state.fx.draw_world(&snapshot, time, None, ui);
    let (back, start) = draw_host_lobby(art, ui, &snapshot, &state.ips, &input.pointers, time);
    state.state_acc += dt;
    if state.state_acc >= 1.0 / 30.0 {
        state.net.broadcast_state(&mut state.game, now);
        state.state_acc = 0.0;
    }
    (back, start)
}

fn step_host(
    art: &Art,
    ui: &Ui,
    input: &FrameInput,
    time: f32,
    now: Instant,
    dt: f32,
    mut state: HostState,
) -> (Act, Mode) {
    if input.back {
        return (Act::Title(None), Mode::Host(state));
    }
    state.net.poll(&mut state.game, now);

    if state.game.phase() == Phase::Lobby {
        let (back, start) = host_lobby_frame(art, ui, input, time, dt, now, &mut state);
        if back {
            return (Act::Title(None), Mode::Host(state));
        }
        if start && state.game.start_match() {
            state.acc = 0.0;
            state.state_acc = 1.0;
        }
        return (Act::None, Mode::Host(state));
    }

    let phase = state.game.phase();
    let local_input = state.controls.sample(ui, input, phase);
    state.acc += dt;
    let mut steps = 0;
    let mut applied = false;
    while state.acc >= TICK && steps < 6 {
        if !applied {
            state.game.set_input(0, local_input);
            applied = true;
        }
        state.game.tick(TICK);
        state.acc -= TICK;
        steps += 1;
    }
    if state.acc > 0.1 {
        state.acc = 0.1;
    }

    state.state_acc += dt;
    if state.state_acc >= 1.0 / 30.0 {
        state.net.broadcast_state(&mut state.game, now);
        state.state_acc = 0.0;
    }

    let snapshot = state.game.snapshot();
    if snapshot.phase == Phase::Lobby {
        // Evicting the last silent client can return the host to the lobby.
        let (back, start) = host_lobby_frame(art, ui, input, time, dt, now, &mut state);
        if back {
            return (Act::Title(None), Mode::Host(state));
        }
        if start && state.game.start_match() {
            state.acc = 0.0;
            state.state_acc = 1.0;
        }
        return (Act::None, Mode::Host(state));
    }

    let action = draw_match_ui(
        art,
        ui,
        &snapshot,
        &snapshot,
        &mut state.fx,
        Some(0),
        &state.controls,
        time,
        dt,
        true,
        &input.pointers,
    );
    if action.back {
        return (Act::Title(None), Mode::Host(state));
    }
    if action.rematch && state.game.phase() == Phase::MatchOver {
        if state.game.start_match() {
            state.acc = 0.0;
            state.state_acc = 1.0;
        }
    }
    (Act::None, Mode::Host(state))
}

fn step_join(
    art: &Art,
    ui: &Ui,
    input: &FrameInput,
    time: f32,
    now: Instant,
    mut state: JoinState,
) -> (Act, Mode) {
    state.net.update(now);
    state.net.poll(now);
    if let Some(message) = state.net.take_notice() {
        state.notice = Some(message);
    }
    if state.net.is_joined() {
        return (Act::EnterClient, Mode::Join(state));
    }

    if let Some(target) = state.net.joining_host() {
        let cancel = draw_joining_modal(art, ui, &input.pointers, target, time);
        if cancel || input.back {
            state.net.cancel_join(now);
            state.notice = None;
        }
        return (Act::None, Mode::Join(state));
    }

    let action = draw_join_screen(art, ui, input, time, &state.net, &mut state.ip_text, state.notice.as_deref());
    match action {
        JoinAction::None => {}
        JoinAction::Back => return (Act::Title(None), Mode::Join(state)),
        JoinAction::Rescan => {
            state.net.rescan();
            state.notice = None;
        }
        JoinAction::Connect(addr) => {
            state.notice = None;
            state.net.join(addr, now);
        }
    }
    if input.back {
        return (Act::Title(None), Mode::Join(state));
    }
    (Act::None, Mode::Join(state))
}

fn step_client(
    art: &Art,
    ui: &Ui,
    input: &FrameInput,
    time: f32,
    now: Instant,
    dt: f32,
    mut state: ClientState,
) -> (Act, Mode) {
    if input.back {
        return (Act::Title(None), Mode::Client(state));
    }
    state.net.update(now);
    state.net.poll(now);
    if !state.net.is_joined() {
        let message = state
            .net
            .take_notice()
            .unwrap_or_else(|| "Koneksi ke host terputus.".to_owned());
        return (Act::Title(Some(message)), Mode::Client(state));
    }

    let phase = state.net.state().map(|s| s.phase).unwrap_or(Phase::Lobby);
    let local_input = state.controls.sample(ui, input, phase);
    state.net.set_input(local_input.axis, local_input.dash);

    if let Some(incoming) = state.net.state().cloned() {
        if state.curr.as_ref().map(|s| s.tick) != Some(incoming.tick) {
            state.prev = state.curr.take();
            state.curr = Some(incoming);
            state.alpha = 0.0;
        }
    }
    let Some(target) = state.curr.clone() else {
        return (Act::None, Mode::Client(state));
    };
    state.alpha = (state.alpha + dt * 20.0).min(1.0);
    let rendered = Snapshot::lerp(state.prev.as_ref().unwrap_or(&target), &target, state.alpha);
    let slot = state.net.slot();

    if target.phase == Phase::Lobby {
        state.controls.cancel();
        state.fx.update(&target, time, dt);
        state.fx.draw_world(&rendered, time, slot, ui);
        let back = draw_client_lobby(art, ui, &target, slot, &input.pointers, time);
        if back {
            return (Act::Title(None), Mode::Client(state));
        }
        return (Act::None, Mode::Client(state));
    }

    let action = draw_match_ui(
        art,
        ui,
        &target,
        &rendered,
        &mut state.fx,
        slot,
        &state.controls,
        time,
        dt,
        false,
        &input.pointers,
    );
    if action.back {
        return (Act::Title(None), Mode::Client(state));
    }
    (Act::None, Mode::Client(state))
}
