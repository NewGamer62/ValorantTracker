use egui::{Color32, ColorImage, CornerRadius, Frame, Margin, RichText, Stroke, TextureHandle, TextureOptions, Ui, Vec2};
use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::assets::cache::load_rank_icon_rgba;
use crate::domain::models::{PremadeGroup, RankInfo};

/// Caches decoded Valorant rank PNG icons as `egui::TextureHandle`s.
#[derive(Default)]
pub struct RankIconCache {
    textures: HashMap<u32, TextureHandle>,
    last_miss: HashMap<u32, Instant>,
}

impl RankIconCache {
    pub fn get_or_load(&mut self, ctx: &egui::Context, tier: u32) -> Option<&TextureHandle> {
        if self.textures.contains_key(&tier) {
            return self.textures.get(&tier);
        }

        // Avoid hitting disk every frame while icons are still downloading on first launch
        if let Some(prev) = self.last_miss.get(&tier) {
            if prev.elapsed() < Duration::from_secs(2) {
                return None;
            }
        }

        if let Some((size, rgba)) = load_rank_icon_rgba(tier) {
            let color_image = ColorImage::from_rgba_unmultiplied(size, &rgba);
            let handle = ctx.load_texture(
                format!("rank_tier_{tier}"),
                color_image,
                TextureOptions::LINEAR,
            );
            self.last_miss.remove(&tier);
            self.textures.insert(tier, handle);
            return self.textures.get(&tier);
        }

        self.last_miss.insert(tier, Instant::now());
        None
    }
}

/// Renders a rank badge (official PNG icon when cached + colored label / RR).
pub fn render_rank_cell(
    ui: &mut Ui,
    icons: &mut RankIconCache,
    rank: &RankInfo,
    show_rr: bool,
    compact: bool,
) {
    let [r, g, b] = rank.color_rgb;
    let color = Color32::from_rgb(r, g, b);
    let icon_size = if compact { 18.0 } else { 22.0 };
    let font_size = if compact { 11.0 } else { 12.0 };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        if let Some(tex) = icons.get_or_load(ui.ctx(), rank.tier) {
            let img = egui::Image::new((tex.id(), Vec2::splat(icon_size)));
            ui.add(img).on_hover_text(&rank.name);
        }

        let label = if rank.tier == 0 {
            "Unranked".to_string()
        } else if show_rr {
            if compact {
                format!("{} · {}", short_rank_name(&rank.name), rank.rr)
            } else {
                format!("{} ({} RR)", rank.name, rank.rr)
            }
        } else if compact {
            short_rank_name(&rank.name)
        } else {
            rank.name.clone()
        };

        ui.label(RichText::new(label).size(font_size).strong().color(color));
    });
}

/// Renders a peak rank badge (official PNG icon + short text).
pub fn render_peak_cell(
    ui: &mut Ui,
    icons: &mut RankIconCache,
    peak: Option<&RankInfo>,
    compact: bool,
) {
    match peak {
        Some(rank) => render_rank_cell(ui, icons, rank, false, compact),
        None => {
            ui.label(RichText::new("-").size(if compact { 11.0 } else { 12.0 }).color(Color32::GRAY));
        }
    }
}

/// Renders a high-contrast premade stack pill (`DUO`, `TRIO`, `4-STACK`, `5-STACK`).
pub fn render_premade_pill(ui: &mut Ui, premade: Option<&PremadeGroup>, compact: bool) {
    let Some(group) = premade else {
        ui.label(
            RichText::new("Solo")
                .size(if compact { 10.0 } else { 11.0 })
                .color(Color32::from_rgb(95, 108, 122)),
        );
        return;
    };

    let [r, g, b] = group.color_rgb;
    let border = Color32::from_rgb(r, g, b);
    let fill = Color32::from_rgba_unmultiplied(r, g, b, 42);

    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(if compact { 4 } else { 6 }, 1))
        .show(ui, |ui| {
            ui.label(
                RichText::new(group.label())
                    .size(if compact { 9.5 } else { 10.5 })
                    .strong()
                    .color(border),
            );
        });
}

fn short_rank_name(name: &str) -> String {
    let mut parts = name.split_whitespace();
    let Some(tier_word) = parts.next() else {
        return name.to_string();
    };
    let num = parts.next().unwrap_or("");
    let abbr = match tier_word {
        "Iron" => "Fer",
        "Bronze" => "Brz",
        "Silver" => "Sil",
        "Gold" => "Gold",
        "Platinum" => "Plat",
        "Diamond" => "Dia",
        "Ascendant" => "Asc",
        "Immortal" => "Imm",
        "Radiant" => "Rad",
        other => other,
    };
    if num.is_empty() {
        abbr.to_string()
    } else {
        format!("{abbr} {num}")
    }
}
