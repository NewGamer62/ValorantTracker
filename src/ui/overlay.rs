use egui::{Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, Ui, ViewportCommand};

use crate::domain::models::{MatchSnapshot, PlayerRow, TeamSide, TrackerState};
use crate::ui::icons::{render_peak_cell, render_premade_pill, render_rank_cell, RankIconCache};

pub struct OverlayActions {
    pub lock_overlay: bool,
    pub back_to_dashboard: bool,
}

pub fn render_overlay(
    ui: &mut Ui,
    state: &TrackerState,
    icons: &mut RankIconCache,
    opacity: f32,
    locked: bool,
) -> OverlayActions {
    let mut actions = OverlayActions {
        lock_overlay: false,
        back_to_dashboard: false,
    };

    let alpha = (opacity.clamp(0.35, 0.98) * 255.0) as u8;
    let bg = Color32::from_rgba_unmultiplied(13, 18, 24, alpha);
    let border_color = if locked {
        Color32::from_rgba_unmultiplied(255, 70, 85, 160)
    } else {
        Color32::from_rgb(56, 189, 248)
    };

    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(if locked { 1.0_f32 } else { 2.0_f32 }, border_color))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            // Draggable header bar when unlocked
            let header_resp = ui.horizontal(|ui| {
                ui.label(
                    RichText::new("VALOTRACK")
                        .strong()
                        .size(12.5)
                        .color(Color32::from_rgb(255, 70, 85)),
                );
                ui.separator();
                ui.label(
                    RichText::new(state.phase.label())
                        .strong()
                        .size(11.5)
                        .color(Color32::from_rgb(225, 232, 240)),
                );
                if let Some(ref snap) = state.snapshot {
                    ui.label(
                        RichText::new(format!("| {}", snap.map_name))
                            .size(11.5)
                            .color(Color32::from_rgb(160, 174, 192)),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !locked {
                        if ui.small_button("Dashboard").clicked() {
                            actions.back_to_dashboard = true;
                        }
                        if ui.small_button("Verrouiller (Alt+L)").clicked() {
                            actions.lock_overlay = true;
                        }
                        ui.label(
                            RichText::new("Glisser ici")
                                .strong()
                                .size(11.0)
                                .color(Color32::from_rgb(56, 189, 248)),
                        );
                    } else {
                        ui.label(
                            RichText::new("Alt+V: Masquer | Alt+L: Deplacer | Alt+Shift+V: Dash")
                                .size(10.0)
                                .color(Color32::from_rgb(130, 145, 160)),
                        );
                    }
                });
            });

            if !locked {
                let drag_rect = header_resp.response.rect;
                let drag = ui.interact(drag_rect, ui.id().with("overlay_drag"), Sense::drag());
                if drag.drag_started() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                }
            }

            ui.add_space(6.0);

            match &state.snapshot {
                Some(snap) => render_compact_match(ui, snap, icons),
                None => {
                    ui.label(
                        RichText::new(&state.status_message)
                            .size(12.0)
                            .color(Color32::from_rgb(180, 190, 200)),
                    );
                }
            }
        });

    actions
}

fn render_compact_match(ui: &mut Ui, snapshot: &MatchSnapshot, icons: &mut RankIconCache) {
    let allies: Vec<&PlayerRow> = snapshot
        .players
        .iter()
        .filter(|p| p.team == TeamSide::Ally)
        .collect();
    let enemies: Vec<&PlayerRow> = snapshot
        .players
        .iter()
        .filter(|p| p.team == TeamSide::Enemy)
        .collect();

    render_team_block(ui, "ALLIES", Color32::from_rgb(64, 196, 170), &allies, icons);
    if !enemies.is_empty() {
        ui.add_space(8.0);
        render_team_block(
            ui,
            "ENNEMIS",
            Color32::from_rgb(255, 92, 108),
            &enemies,
            icons,
        );
    }
}

fn render_team_block(
    ui: &mut Ui,
    title: &str,
    accent: Color32,
    players: &[&PlayerRow],
    icons: &mut RankIconCache,
) {
    ui.label(RichText::new(title).strong().size(11.0).color(accent));
    ui.add_space(2.0);

    egui::Grid::new(format!("overlay_grid_{title}"))
        .num_columns(8)
        .spacing([8.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            for col in ["Stack", "Agent", "Joueur", "Rang", "Peak", "K/D", "HS%", "WR"] {
                ui.label(
                    RichText::new(col)
                        .size(10.0)
                        .strong()
                        .color(Color32::from_rgb(140, 154, 170)),
                );
            }
            ui.end_row();

            for p in players {
                render_premade_pill(ui, p.premade.as_ref(), true);

                ui.label(
                    RichText::new(&p.agent_name)
                        .size(11.0)
                        .color(Color32::from_rgb(220, 228, 236)),
                );

                let name_color = if p.is_self {
                    Color32::from_rgb(255, 215, 102)
                } else {
                    Color32::WHITE
                };
                ui.label(RichText::new(&p.display_name).size(11.0).color(name_color));

                render_rank_cell(ui, icons, &p.current_rank, true, true);
                render_peak_cell(ui, icons, p.peak_rank.as_ref(), true);

                ui.label(kd_text(p.recent_stats.kd));
                ui.label(hs_text(p.recent_stats.hs_percent));
                ui.label(wr_text(p.recent_stats.winrate));
                ui.end_row();
            }
        });
}

pub fn kd_text(kd: Option<f32>) -> RichText {
    match kd {
        Some(v) => {
            let color = if v >= 1.25 {
                Color32::from_rgb(82, 224, 148)
            } else if v < 0.85 {
                Color32::from_rgb(240, 108, 118)
            } else {
                Color32::from_rgb(215, 222, 230)
            };
            RichText::new(format!("{v:.2}")).size(11.5).color(color)
        }
        None => RichText::new("-").size(11.5).color(Color32::GRAY),
    }
}

pub fn hs_text(hs: Option<f32>) -> RichText {
    match hs {
        Some(v) => {
            let color = if v >= 26.0 {
                Color32::from_rgb(82, 224, 148)
            } else {
                Color32::from_rgb(215, 222, 230)
            };
            RichText::new(format!("{v:.0}%")).size(11.5).color(color)
        }
        None => RichText::new("-").size(11.5).color(Color32::GRAY),
    }
}

pub fn wr_text(wr: Option<f32>) -> RichText {
    match wr {
        Some(v) => {
            let color = if v >= 55.0 {
                Color32::from_rgb(82, 224, 148)
            } else if v < 45.0 {
                Color32::from_rgb(240, 108, 118)
            } else {
                Color32::from_rgb(215, 222, 230)
            };
            RichText::new(format!("{v:.0}%")).size(11.5).color(color)
        }
        None => RichText::new("-").size(11.5).color(Color32::GRAY),
    }
}
