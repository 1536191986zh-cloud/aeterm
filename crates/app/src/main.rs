#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bg_tasks;
mod i18n;
mod icons;
mod ime;
mod ui;
mod win11;

use app::{AetermApp, AppEvent, LaunchOptions};
use std::path::PathBuf;
use winit::event_loop::EventLoop;

fn parse_args() -> LaunchOptions {
    let mut opts = LaunchOptions::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--smoke-test" => opts.smoke_test = true,
            "--demo-sample" => opts.demo_sample = true,
            "--dump-frame" => {
                if let Some(p) = args.next() {
                    opts.dump_frame = Some(PathBuf::from(p));
                }
            }
            "--demo-overlay" => {
                opts.demo_overlay = args.next();
            }
            "--demo-theme" => {
                opts.demo_theme = args.next();
            }
            "--demo-lang" => {
                opts.demo_lang = args.next();
            }
            _ => {}
        }
    }
    opts
}

fn main() -> anyhow::Result<()> {
    let cli_args: Vec<String> = std::env::args().skip(1).collect();
    if cli_args.iter().any(|a| a == "--agy-hook") {
        aeterm_core::handle_cli_agy_hook();
        return Ok(());
    }
    if cli_args.iter().any(|a| a == "--codex-hook") {
        let ev = cli_args
            .windows(2)
            .find(|w| w[0] == "--event")
            .map(|w| w[1].clone());
        aeterm_core::handle_cli_codex_hook(ev);
        return Ok(());
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let opts = parse_args();
    let event_loop = EventLoop::<AppEvent>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let mut app = AetermApp::new(proxy, opts);
    event_loop.run_app(&mut app)?;
    Ok(())
}
