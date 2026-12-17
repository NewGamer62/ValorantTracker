use eframe::egui;
use egui::{Color32, Pos2, Vec2, ViewportCommand, WindowLevel};
use std::sync::mpsc as std_mpsc;
use tokio::sync::{mpsc, watch};

use crate::config::AppConfig;
use crate::domain::models::{
    GamePhase, MatchSnapshot, PlayerRow, PremadeGroup, RankInfo, RecentStats, TeamSide,
    TrackerState,
};
use crate::ui::dashboard::render_dashboard;
use crate::ui::icons::RankIconCache;
use crate::ui::overlay::render_overlay;
use crate::ui::win32::{
    default_overlay_position, set_click_through_by_title, spawn_hotkey_listener, HotkeyAction,
    HotkeyStatus,
};
use crate::worker::WorkerCommand;

pub const WINDOW_TITLE: &str = "ValoTrack RS";
pub const OVERLAY_WIDTH: f32 = 700.0;
pub const OVERLAY_HEIGHT: f32 = 430.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppMode {
    Dashboard,
    OverlayVisible,
    OverlayHidden,
}

pub struct ValoTrackApp {
    state_rx: watch::Receiver<TrackerState>,
    cmd_tx: mpsc::Sender<WorkerCommand>,
    config: AppConfig,
    mode: AppMode,
    overlay_locked: bool,
    demo_mode: bool,
    icons: RankIconCache,
    hotkey_rx: std_mpsc::Receiver<HotkeyAction>,
    hotkey_status: HotkeyStatus,
}

impl ValoTrackApp {
    pub fn new(
        ctx: egui::Context,
        state_rx: watch::Receiver<TrackerState>,
        cmd_tx: mpsc::Sender<WorkerCommand>,
        config: AppConfig,
    ) -> Self {
        configure_theme(&ctx);

        let (hotkey_tx, hotkey_rx) = std_mpsc::channel();
        let repaint_ctx = ctx.clone();
        let hotkey_status = spawn_hotkey_listener(
            hotkey_tx,
            Box::new(move || {
                repaint_ctx.request_repaint();
            }),
        );

        Self {
            state_rx,
            cmd_tx,
            config,
            mode: AppMode::Dashboard,
            overlay_locked: true,
            demo_mode: false,
            icons: RankIconCache::default(),
            hotkey_rx,
            hotkey_status,
        }
    }

    fn overlay_position(&self) -> [f32; 2] {
        self.config
            .overlay_pos
            .unwrap_or_else(|| default_overlay_position(OVERLAY_WIDTH))
    }

    fn save_current_overlay_pos(&mut self, ctx: &egui::Context) {
        if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
            self.config.overlay_pos = Some([outer.min.x, outer.min.y]);
            self.config.save();
        }
    }

    fn apply_mode(&mut self, ctx: &egui::Context, next: AppMode, locked: bool) {
        if self.mode == AppMode::OverlayVisible && !self.overlay_locked {
            self.save_current_overlay_pos(ctx);
        }

        self.mode = next;
        self.overlay_locked = locked;

        match next {
            AppMode::Dashboard => {
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
                ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(false));
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(980.0, 600.0)));
                set_click_through_by_title(WINDOW_TITLE, false);
            }
            AppMode::OverlayVisible => {
                let [x, y] = self.overlay_position();
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
                    OVERLAY_WIDTH,
                    OVERLAY_HEIGHT,
                )));
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(x, y)));
                ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(locked));
                set_click_through_by_title(WINDOW_TITLE, locked);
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
                HotkeyAction::ToggleOverlay => match self.mode {
                    AppMode::Dashboard => self.apply_mode(ctx, AppMode::OverlayVisible, true),
                    AppMode::OverlayVisible => self.apply_mode(ctx, AppMode::OverlayHidden, true),
                    AppMode::OverlayHidden => self.apply_mode(ctx, AppMode::OverlayVisible, true),
                },
                HotkeyAction::ShowDashboard => {
                    self.apply_mode(ctx, AppMode::Dashboard, true);
                }
                HotkeyAction::ToggleLock => match self.mode {
                    AppMode::OverlayVisible => {
                        let next_locked = !self.overlay_locked;
                        self.apply_mode(ctx, AppMode::OverlayVisible, next_locked);
                    }
                    AppMode::Dashboard | AppMode::OverlayHidden => {
                        self.apply_mode(ctx, AppMode::OverlayVisible, false);
                    }
                },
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
                        let ov_actions = render_overlay(
                            ui,
                            &display_state,
                            &mut self.icons,
                            self.config.opacity,
                            self.overlay_locked,
                        );
                        if ov_actions.lock_overlay {
                            self.apply_mode(ctx, AppMode::OverlayVisible, true);
                        }
                        if ov_actions.back_to_dashboard {
                            self.apply_mode(ctx, AppMode::Dashboard, true);
                        }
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
                            &mut self.icons,
                            &self.hotkey_status,
                            &mut self.config.opacity,
                            &mut self.config.history_count,
                            self.demo_mode,
                        );

                        if actions.enter_overlay_locked {
                            self.apply_mode(ctx, AppMode::OverlayVisible, true);
                        }
                        if actions.enter_overlay_unlocked {
                            self.apply_mode(ctx, AppMode::OverlayVisible, false);
                        }
                        if actions.reset_overlay_pos {
                            self.config.overlay_pos = Some(default_overlay_position(OVERLAY_WIDTH));
                            self.config.save();
                        }
                        if actions.opacity_changed {
                            self.config.save();
                        }
                        if actions.refresh_now {
                            let _ = self.cmd_tx.try_send(WorkerCommand::RefreshNow);
                        }
                        if let Some(count) = actions.new_history_count {
                            self.config.save();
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

fn demo_tracker_state() -> TrackerState {
    let ally_duo = Some(PremadeGroup {
        group_id: 1,
        size: 2,
        color_rgb: [56, 189, 248],
    });
    let enemy_trio = Some(PremadeGroup {
        group_id: 2,
        size: 3,
        color_rgb: [251, 191, 36],
    });

    let players = vec![
        demo_player("Jett", "AlphaOne#EUW", TeamSide::Ally, 20, "Diamond 3", 78, 22, "Ascendant 2", 1.32, 29.0, 60.0, ally_duo.clone(), true),
        demo_player("Sova", "ReconBot#FR1", TeamSide::Ally, 18, "Diamond 1", 42, 19, "Diamond 2", 1.08, 22.0, 50.0, ally_duo, false),
        demo_player("Omen", "SmokeMain#EUW", TeamSide::Ally, 17, "Platinum 3", 91, 18, "Diamond 1", 1.15, 24.0, 60.0, None, false),
        demo_player("Cypher", "Cypher (Incognito)", TeamSide::Ally, 16, "Platinum 2", 18, 17, "Platinum 3", 0.94, 19.0, 40.0, None, false),
        demo_player("Skye", "FlashOut#001", TeamSide::Ally, 16, "Platinum 2", 55, 18, "Diamond 1", 1.01, 21.0, 50.0, None, false),
        demo_player("Reyna", "EntryKing#EUW", TeamSide::Enemy, 21, "Ascendant 1", 15, 24, "Immortal 1", 1.41, 31.0, 80.0, enemy_trio.clone(), false),
        demo_player("Clove", "MidControl#99", TeamSide::Enemy, 19, "Diamond 2", 64, 21, "Ascendant 1", 1.12, 25.0, 60.0, enemy_trio.clone(), false),
        demo_player("Killjoy", "TurretDiff#EU", TeamSide::Enemy, 18, "Diamond 1", 20, 19, "Diamond 2", 0.96, 18.0, 40.0, enemy_trio, false),
        demo_player("Breach", "StunLine#42", TeamSide::Enemy, 17, "Platinum 3", 33, 18, "Diamond 1", 0.82, 16.0, 40.0, None, false),
        demo_player("Iso", "ShieldUp#77", TeamSide::Enemy, 15, "Platinum 1", 70, 17, "Platinum 3", 1.04, 27.0, 50.0, None, false),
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
    peak_tier: u32,
    peak_name: &str,
    kd: f32,
    hs: f32,
    wr: f32,
    premade: Option<PremadeGroup>,
    is_self: bool,
) -> PlayerRow {
    let color = match tier {
        24..=26 => [224, 72, 102],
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
            tier: peak_tier,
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
        premade,
        is_self,
    }
}
