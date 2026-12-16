use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};

use crate::domain::models::{GamePhase, MatchSnapshot, PlayerRow, TeamSide, TrackerState};
use crate::ui::overlay::{hs_text, kd_text, wr_text};

pub struct DashboardActions {
    pub enter_overlay: bool,
    pub refresh_now: bool,
    pub new_history_count: Option<usize>,
    pub toggle_demo: bool,
}

pub fn render_dashboard(
    ui: &mut Ui,
    state: &TrackerState,
    opacity: &mut f32,
    history_count: &mut usize,
    demo_mode: bool,
) -> DashboardActions {
    let mut actions = DashboardActions {
        enter_overlay: false,
        refresh_now: false,
        new_history_count: None,
        toggle_demo: false,
    };

    // Header
    Frame::new()
        .fill(Color32::from_rgb(20, 27, 35))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(38, 49, 62)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("ValoTrack RS")
                        .strong()
                        .size(18.0)
                        .color(Color32::from_rgb(255, 70, 85)),
                );
                ui.add_space(8.0);
                phase_badge(ui, state.phase);

                if let (Some(region), Some(shard)) = (&state.region, &state.shard) {
                    ui.label(
                        RichText::new(format!("Region: {region} / Shard: {shard}"))
                            .size(12.0)
                            .color(Color32::from_rgb(148, 163, 184)),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Activer Overlay (Alt+V)").clicked() {
                        actions.enter_overlay = true;
                    }
                    if ui.button("Rafraichir").clicked() {
                        actions.refresh_now = true;
                    }
                    let demo_label = if demo_mode {
                        "Quitter apercu demo"
                    } else {
                        "Apercu demo"
                    };
                    if ui.button(demo_label).clicked() {
                        actions.toggle_demo = true;
                    }
                });
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&state.status_message)
                        .size(12.5)
                        .color(Color32::from_rgb(203, 213, 225)),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("Cache PUUID: {}", state.cached_players))
                            .size(11.5)
                            .color(Color32::from_rgb(130, 145, 160)),
                    );
                });
            });

            if let Some(ref err) = state.last_error {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("Erreur : {err}"))
                        .size(12.0)
                        .color(Color32::from_rgb(248, 113, 113)),
                );
            }
        });

    ui.add_space(8.0);

    // Quick settings strip
    ui.horizontal(|ui| {
        ui.label(RichText::new("Opacite overlay :").size(12.0));
        ui.add(egui::Slider::new(opacity, 0.45..=0.98).show_value(true));

        ui.separator();
        ui.label(RichText::new("Matchs analyses :").size(12.0));
        for count in [5usize, 10usize] {
            if ui
                .selectable_label(*history_count == count, format!("{count}"))
                .clicked()
            {
                *history_count = count;
                actions.new_history_count = Some(count);
            }
        }

        ui.separator();
        ui.label(
            RichText::new("Raccourcis : Alt+V (Overlay on/off) | Alt+Shift+V (Dashboard)")
                .size(11.5)
                .color(Color32::from_rgb(148, 163, 184)),
        );
    });

    ui.add_space(8.0);

    // Match table
    ScrollArea::vertical().show(ui, |ui| match &state.snapshot {
        Some(snap) => render_full_match(ui, snap),
        None => {
            Frame::new()
                .fill(Color32::from_rgb(18, 24, 31))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(24))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Aucune partie en cours")
                                .size(15.0)
                                .strong()
                                .color(Color32::from_rgb(203, 213, 225)),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Lance Valorant (mode Plein ecran fenetre pour l'overlay) : les joueurs apparaitront automatiquement en Agent Select puis en partie.",
                            )
                            .size(12.0)
                            .color(Color32::from_rgb(148, 163, 184)),
                        );
                    });
                });
        }
    });

    actions
}

fn phase_badge(ui: &mut Ui, phase: GamePhase) {
    let (bg, fg) = match phase {
        GamePhase::Offline => (Color32::from_rgb(55, 65, 81), Color32::from_rgb(209, 213, 219)),
        GamePhase::Menu => (Color32::from_rgb(30, 58, 138), Color32::from_rgb(191, 219, 254)),
        GamePhase::Pregame => (Color32::from_rgb(120, 53, 15), Color32::from_rgb(253, 230, 138)),
        GamePhase::Ingame => (Color32::from_rgb(20, 83, 45), Color32::from_rgb(187, 247, 208)),
    };

    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(phase.label()).size(11.5).strong().color(fg));
        });
}

fn render_full_match(ui: &mut Ui, snapshot: &MatchSnapshot) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("Map : {}", snapshot.map_name))
                .strong()
                .size(14.0)
                .color(Color32::WHITE),
        );
        ui.label(
            RichText::new(format!(
                "({}/{} joueurs charges)",
                snapshot.loaded_players, snapshot.total_players
            ))
            .size(12.0)
            .color(Color32::from_rgb(148, 163, 184)),
        );
    });

    ui.add_space(8.0);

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

    render_dashboard_team(ui, "ALLIES", Color32::from_rgb(64, 196, 170), &allies);
    if !enemies.is_empty() {
        ui.add_space(12.0);
        render_dashboard_team(ui, "ENNEMIS", Color32::from_rgb(255, 92, 108), &enemies);
    }
}

fn render_dashboard_team(ui: &mut Ui, title: &str, accent: Color32, players: &[&PlayerRow]) {
    Frame::new()
        .fill(Color32::from_rgb(18, 24, 31))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(35, 45, 58)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.label(RichText::new(title).strong().size(13.0).color(accent));
            ui.add_space(6.0);

            egui::Grid::new(format!("dash_grid_{title}"))
                .num_columns(8)
                .spacing([14.0, 6.0])
                .striped(true)
                .min_col_width(60.0)
                .show(ui, |ui| {
                    for col in ["Agent", "Joueur", "Niv.", "Rang", "Peak", "K/D", "HS%", "WR"] {
                        ui.label(
                            RichText::new(col)
                                .strong()
                                .size(12.0)
                                .color(Color32::from_rgb(148, 163, 184)),
                        );
                    }
                    ui.end_row();

                    for p in players {
                        ui.label(
                            RichText::new(&p.agent_name)
                                .size(12.5)
                                .color(Color32::from_rgb(226, 232, 240)),
                        );

                        let name_color = if p.is_self {
                            Color32::from_rgb(255, 215, 102)
                        } else {
                            Color32::WHITE
                        };
                        ui.label(
                            RichText::new(&p.display_name)
                                .size(12.5)
                                .strong()
                                .color(name_color),
                        );

                        let lvl = if p.hide_account_level {
                            "-".to_string()
                        } else {
                            p.account_level.to_string()
                        };
                        ui.label(
                            RichText::new(lvl)
                                .size(12.0)
                                .color(Color32::from_rgb(148, 163, 184)),
                        );

                        let [r, g, b] = p.current_rank.color_rgb;
                        let rank_str = if p.current_rank.tier > 0 {
                            format!("{} ({} RR)", p.current_rank.name, p.current_rank.rr)
                        } else {
                            "Unranked".to_string()
                        };
                        ui.label(
                            RichText::new(rank_str)
                                .size(12.5)
                                .strong()
                                .color(Color32::from_rgb(r, g, b)),
                        );

                        if let Some(ref peak) = p.peak_rank {
                            let [pr, pg, pb] = peak.color_rgb;
                            ui.label(
                                RichText::new(&peak.name)
                                    .size(12.0)
                                    .color(Color32::from_rgb(pr, pg, pb)),
                            );
                        } else {
                            ui.label(RichText::new("-").size(12.0).color(Color32::GRAY));
                        }

                        ui.label(kd_text(p.recent_stats.kd));
                        ui.label(hs_text(p.recent_stats.hs_percent));
                        ui.label(wr_text(p.recent_stats.winrate));
                        ui.end_row();
                    }
                });
        });
}
