#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod ime;
mod ui;
mod win11;

use app::{AetermApp, AppEvent};
use winit::event_loop::EventLoop;

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let smoke_test = std::env::args().any(|a| a == "--smoke-test");

    let event_loop = EventLoop::<AppEvent>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let mut app = AetermApp::new(proxy, smoke_test);
    event_loop.run_app(&mut app)?;
    Ok(())
}
