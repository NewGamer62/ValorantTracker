use eframe::egui;
use egui::{Color32, Vec2, ViewportCommand, WindowLevel};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::sync::mpsc as std_mpsc;
use tokio::sync::{mpsc, watch};
use tracing::{info, warn};

use crate::domain::models::{
    GamePhase, MatchSnapshot, PlayerRow, RankInfo, RecentStats, TeamSide, TrackerState,
};
use crate::ui::dashboard::render_dashboard;
use crate::ui::overlay::render_overlay;
use crate::ui::win32::set_click_through_by_title;
use crate::worker::WorkerCommand;

pub const WINDOW_TITLE: &str = "ValoTrack RS";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppMode {
    Dashboard,
    OverlayVisible,
    OverlayHidden,
}

#[derive(Debug, Clone, Copy)]
enum HotkeyAction {
    ToggleOverlay,
    ShowDashboard,
}

pub struct ValoTrackApp {
    state_rx: watch::Receiver<TrackerState>,
    cmd_tx: mpsc::Sender<WorkerCommand>,
    mode: AppMode,
    opacity: f32,
    history_count: usize,
    demo_mode: bool,
    _hotkey_manager: Option<GlobalHotKeyManager>,
    hotkey_rx: std_mpsc::Receiver<HotkeyAction>,
}

impl ValoTrackApp {
    pub fn new(
        ctx: egui::Context,
        state_rx: watch::Receiver<TrackerState>,
        cmd_tx: mpsc::Sender<WorkerCommand>,
    ) -> Self {
        configure_theme(&ctx);

        let (hotkey_tx, hotkey_rx) = std_mpsc::channel();
        let manager = setup_hotkeys(ctx, hotkey_tx);

        Self {
            state_rx,
            cmd_tx,
            mode: AppMode::Dashboard,
            opacity: 0.88,
            history_count: 5,
            demo_mode: false,
            _hotkey_manager: manager,
            hotkey_rx,
        }
    }

    fn apply_mode(&mut self, ctx: &egui::Context, next: AppMode) {
        if self.mode == next {
            return;
        }
        self.mode = next;
        match next {
            AppMode::Dashboard => {
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
                ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(false));
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(920.0, 580.0)));
                set_click_through_by_title(WINDOW_TITLE, false);
            }
            AppMode::OverlayVisible => {
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
                ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(true));
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(660.0, 410.0)));
                set_click_through_by_title(WINDOW_TITLE, true);
            }
            AppMode::OverlayHidden => {
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                set_click_through_by_title(WINDOW_TITLE, false);
            }
        }
    }

    fn handle_hotkeys(&mut self, ctx: &egui::Context) {
        while let Ok(action) = self.hotkey_rx.try_recv() {
            match action {
                HotkeyAction::ToggleOverlay => {
                    let next = match self.mode {
                        AppMode::Dashboard => AppMode::OverlayVisible,
                        AppMode::OverlayVisible => AppMode::OverlayHidden,
                        AppMode::OverlayHidden => AppMode::OverlayVisible,
                    };
                    self.apply_mode(ctx, next);
                }
                HotkeyAction::ShowDashboard => {
                    self.apply_mode(ctx, AppMode::Dashboard);
                }
            }
        }
    }
}

impl eframe::App for ValoTrackApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        match self.mode {
            AppMode::OverlayVisible | AppMode::OverlayHidden => [0.0, 0.0, 0.0, 0.0],
            AppMode::Dashboard => [15.0 / 255.0, 20.0 / 255.0, 26.0 / 255.0, 1.0],
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_hotkeys(ctx);

        let live_state = self.state_rx.borrow().clone();
        let display_state = if self.demo_mode {
            demo_tracker_state()
        } else {
            live_state
        };

        match self.mode {
            AppMode::OverlayHidden => {}
            AppMode::OverlayVisible => {
                let panel_frame = egui::Frame::NONE.fill(Color32::TRANSPARENT);
                egui::CentralPanel::default()
                    .frame(panel_frame)
                    .show(ctx, |ui| {
                        render_overlay(ui, &display_state, self.opacity);
                    });
            }
            AppMode::Dashboard => {
                let panel_frame = egui::Frame::NONE
                    .fill(Color32::from_rgb(15, 20, 26))
                    .inner_margin(egui::Margin::same(14));
                egui::CentralPanel::default()
                    .frame(panel_frame)
                    .show(ctx, |ui| {
                        let actions = render_dashboard(
                            ui,
                            &display_state,
                            &mut self.opacity,
                            &mut self.history_count,
                            self.demo_mode,
                        );

                        if actions.enter_overlay {
                            self.apply_mode(ctx, AppMode::OverlayVisible);
                        }
                        if actions.refresh_now {
                            let _ = self.cmd_tx.try_send(WorkerCommand::RefreshNow);
                        }
                        if let Some(count) = actions.new_history_count {
                            let _ = self.cmd_tx.try_send(WorkerCommand::SetHistoryCount(count));
                        }
                        if actions.toggle_demo {
                            self.demo_mode = !self.demo_mode;
                        }
                    });
            }
        }
    }
}

fn configure_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Color32::from_rgb(15, 20, 26);
    visuals.panel_fill = Color32::from_rgb(15, 20, 26);
    ctx.set_visuals(visuals);
}

fn setup_hotkeys(
    ctx: egui::Context,
    tx: std_mpsc::Sender<HotkeyAction>,
) -> Option<GlobalHotKeyManager> {
    let manager = match GlobalHotKeyManager::new() {
        Ok(m) => m,
        Err(err) => {
            warn!("Impossible d'initialiser global-hotkey : {err}");
            return None;
        }
    };

    let toggle_hk = HotKey::new(Some(Modifiers::ALT), Code::KeyV);
    let dash_hk = HotKey::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::KeyV);

    if let Err(err) = manager.register(toggle_hk) {
        warn!("Impossible d'enregistrer Alt+V : {err}");
    }
    if let Err(err) = manager.register(dash_hk) {
        warn!("Impossible d'enregistrer Alt+Shift+V : {err}");
    }

    let toggle_id = toggle_hk.id();
    let dash_id = dash_hk.id();

    std::thread::spawn(move || {
        let receiver = GlobalHotKeyEvent::receiver();
        while let Ok(event) = receiver.recv() {
            if event.state == HotKeyState::Pressed {
                if event.id == toggle_id {
                    let _ = tx.send(HotkeyAction::ToggleOverlay);
                    ctx.request_repaint();
                } else if event.id == dash_id {
                    let _ = tx.send(HotkeyAction::ShowDashboard);
                    ctx.request_repaint();
                }
            }
        }
    });

    info!("Raccourcis globaux enregistres : Alt+V (overlay), Alt+Shift+V (dashboard)");
    Some(manager)
}

fn demo_tracker_state() -> TrackerState {
    let players = vec![
        demo_player("Jett", "AlphaOne#EUW", TeamSide::Ally, 20, "Diamond 3", 78, "Ascendant 2", 1.32, 29.0, 60.0, true),
        demo_player("Sova", "ReconBot#FR1", TeamSide::Ally, 18, "Diamond 1", 42, "Diamond 2", 1.08, 22.0, 50.0, false),
        demo_player("Omen", "SmokeMain#EUW", TeamSide::Ally, 17, "Platinum 3", 91, "Diamond 1", 1.15, 24.0, 60.0, false),
        demo_player("Cypher", "Cypher (Incognito)", TeamSide::Ally, 16, "Platinum 2", 18, "Platinum 3", 0.94, 19.0, 40.0, false),
        demo_player("Skye", "FlashOut#001", TeamSide::Ally, 16, "Platinum 2", 55, "Diamond 1", 1.01, 21.0, 50.0, false),
        demo_player("Reyna", "EntryKing#EUW", TeamSide::Enemy, 21, "Ascendant 1", 15, "Immortal 1", 1.41, 31.0, 80.0, false),
        demo_player("Clove", "MidControl#99", TeamSide::Enemy, 19, "Diamond 2", 64, "Ascendant 1", 1.12, 25.0, 60.0, false),
        demo_player("Killjoy", "TurretDiff#EU", TeamSide::Enemy, 18, "Diamond 1", 20, "Diamond 2", 0.96, 18.0, 40.0, false),
        demo_player("Breach", "StunLine#42", TeamSide::Enemy, 17, "Platinum 3", 33, "Diamond 1", 0.82, 16.0, 40.0, false),
        demo_player("Iso", "ShieldUp#77", TeamSide::Enemy, 15, "Platinum 1", 70, "Platinum 3", 1.04, 27.0, 50.0, false),
    ];

    TrackerState {
        phase: GamePhase::Ingame,
        status_message: "Mode apercu demo - Ascent (10/10 joueurs)".to_string(),
        last_error: None,
        shard: Some("eu".to_string()),
        region: Some("eu".to_string()),
        snapshot: Some(MatchSnapshot {
            match_id: "demo-match".to_string(),
            map_name: "Ascent".to_string(),
            phase: GamePhase::Ingame,
            players,
            loaded_players: 10,
            total_players: 10,
        }),
        cached_players: 10,
    }
}

#[allow(clippy::too_many_arguments)]
fn demo_player(
    agent: &str,
    name: &str,
    team: TeamSide,
    tier: u32,
    rank_name: &str,
    rr: u32,
    peak_name: &str,
    kd: f32,
    hs: f32,
    wr: f32,
    is_self: bool,
) -> PlayerRow {
    let color = match tier {
        21..=23 => [62, 204, 132],
        18..=20 => [190, 118, 240],
        15..=17 => [77, 196, 206],
        _ => [235, 198, 74],
    };

    PlayerRow {
        puuid: format!("demo-{name}"),
        display_name: name.to_string(),
        incognito: name.contains("Incognito"),
        agent_name: agent.to_string(),
        agent_id: String::new(),
        team,
        account_level: 120,
        hide_account_level: false,
        current_rank: RankInfo {
            tier,
            name: rank_name.to_string(),
            rr,
            color_rgb: color,
        },
        peak_rank: Some(RankInfo {
            tier: tier + 2,
            name: peak_name.to_string(),
            rr: 0,
            color_rgb: [62, 204, 132],
        }),
        recent_stats: RecentStats {
            kd: Some(kd),
            hs_percent: Some(hs),
            winrate: Some(wr),
            matches_analyzed: 5,
        },
        is_self,
    }
}
