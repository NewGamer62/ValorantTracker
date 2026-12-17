#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;
use tokio::sync::{mpsc, watch};
use tracing_subscriber::EnvFilter;

use valotrack_rs::config::AppConfig;
use valotrack_rs::domain::models::TrackerState;
use valotrack_rs::ui::app::{ValoTrackApp, WINDOW_TITLE};
use valotrack_rs::ui::win32::primary_monitor_size;
use valotrack_rs::worker::{run_tracker_worker, WorkerCommand};

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("valotrack_rs=info")),
        )
        .init();

    let config = AppConfig::load();
    let (state_tx, state_rx) = watch::channel(TrackerState::default());
    let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCommand>(16);

    let dash_w = 980.0;
    let dash_h = 600.0;
    let (screen_w, _) = primary_monitor_size();
    let start_x = (screen_w - dash_w - 24.0).max(24.0);

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(WINDOW_TITLE)
            .with_inner_size([dash_w, dash_h])
            .with_position([start_x, 24.0])
            .with_transparent(true),
        ..Default::default()
    };

    eframe::run_native(
        WINDOW_TITLE,
        native_options,
        Box::new(move |cc| {
            let repaint_ctx = cc.egui_ctx.clone();
            let on_state_change: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                repaint_ctx.request_repaint();
            });

            std::thread::spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .expect("failed to build tokio runtime");
                rt.block_on(run_tracker_worker(state_tx, cmd_rx, on_state_change));
            });

            Ok(Box::new(ValoTrackApp::new(
                cc.egui_ctx.clone(),
                state_rx,
                cmd_tx,
                config,
            )))
        }),
    )
}
