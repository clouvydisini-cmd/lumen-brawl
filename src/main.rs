mod app;
mod art;
mod input;
mod screens_join;
mod screens_match;
mod screens_menu;

use macroquad::prelude::*;

fn window_conf() -> Conf {
    Conf {
        window_title: "Lumen Brawl".to_owned(),
        window_width: 1280,
        window_height: 720,
        high_dpi: true,
        window_resizable: true,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    app::run().await;
}
