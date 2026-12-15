#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

fn window() -> macroquad::window::Conf {
    lantern_below::client_window()
}

#[macroquad::main(window)]
async fn main() {
    lantern_below::run_client().await;
}
