use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};

use crate::domain::models::{MatchSnapshot, PlayerRow, TeamSide, TrackerState};

pub fn render_overlay(ui: &mut Ui, state: &TrackerState, opacity: f32) {
    let alpha = (opacity.clamp(0.35, 0.98) * 255.0) as u8;
    let bg = Color32::from_rgba_unmultiplied(13, 18, 24, alpha);

    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 70, 85, 160)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("VALOTRACK")
                        .strong()
                        .size(13.0)
                        .color(Color32::from_rgb(255, 70, 85)),
                );
                ui.separator();
                ui.label(
                    RichText::new(state.phase.label())
                        .strong()
                        .size(12.0)
                        .color(Color32::from_rgb(225, 232, 240)),
                );
                if let Some(ref snap) = state.snapshot {
                    ui.label(
                        RichText::new(format!("| {}", snap.map_name))
                            .size(12.0)
                            .color(Color32::from_rgb(160, 174, 192)),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("Alt+V: Masquer | Alt+Shift+V: Dashboard")
                            .size(10.5)
                            .color(Color32::from_rgb(130, 145, 160)),
                    );
                });
            });

            ui.add_space(6.0);

            match &state.snapshot {
                Some(snap) => render_compact_match(ui, snap),
                None => {
                    ui.label(
                        RichText::new(&state.status_message)
                            .size(12.0)
                            .color(Color32::from_rgb(180, 190, 200)),
                    );
                }
            }
        });
}

fn render_compact_match(ui: &mut Ui, snapshot: &MatchSnapshot) {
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

    render_team_block(ui, "ALLIES", Color32::from_rgb(64, 196, 170), &allies);
    if !enemies.is_empty() {
        ui.add_space(8.0);
        render_team_block(ui, "ENNEMIS", Color32::from_rgb(255, 92, 108), &enemies);
    }
}

fn render_team_block(ui: &mut Ui, title: &str, accent: Color32, players: &[&PlayerRow]) {
    ui.label(RichText::new(title).strong().size(11.0).color(accent));
    ui.add_space(2.0);

    egui::Grid::new(format!("overlay_grid_{title}"))
        .num_columns(7)
        .spacing([10.0, 3.0])
        .striped(true)
        .show(ui, |ui| {
            for col in ["Agent", "Joueur", "Rang", "Peak", "K/D", "HS%", "WR"] {
                ui.label(
                    RichText::new(col)
                        .size(10.5)
                        .strong()
                        .color(Color32::from_rgb(140, 154, 170)),
                );
            }
            ui.end_row();

            for p in players {
                ui.label(
                    RichText::new(&p.agent_name)
                        .size(11.5)
                        .color(Color32::from_rgb(220, 228, 236)),
                );

                let name_color = if p.is_self {
                    Color32::from_rgb(255, 215, 102)
                } else {
                    Color32::WHITE
                };
                ui.label(RichText::new(&p.display_name).size(11.5).color(name_color));

                let [r, g, b] = p.current_rank.color_rgb;
                let rank_text = if p.current_rank.tier > 0 {
                    format!("{} ({} RR)", p.current_rank.name, p.current_rank.rr)
                } else {
                    "Unranked".to_string()
                };
                ui.label(
                    RichText::new(rank_text)
                        .size(11.5)
                        .strong()
                        .color(Color32::from_rgb(r, g, b)),
                );

                if let Some(ref peak) = p.peak_rank {
                    let [pr, pg, pb] = peak.color_rgb;
                    ui.label(
                        RichText::new(&peak.name)
                            .size(11.0)
                            .color(Color32::from_rgb(pr, pg, pb)),
                    );
                } else {
                    ui.label(RichText::new("-").size(11.0).color(Color32::GRAY));
                }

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
