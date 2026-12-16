use crate::assets::cache::AssetCatalog;
use crate::domain::models::{PlayerRow, RankInfo, RecentStats};
use crate::riot::types::{MatchDetailsResponse, MmrResponse};

/// Extracts the player's current competitive rank & RR from an MMR response.
pub fn compute_current_rank(mmr: &MmrResponse, catalog: &AssetCatalog) -> RankInfo {
    if let Some(latest) = &mmr.latest_competitive_update {
        if latest.tier_after_update > 0 {
            let (name, color_rgb) = catalog.tier_info(latest.tier_after_update);
            return RankInfo {
                tier: latest.tier_after_update,
                name,
                rr: latest.ranked_rating_after_update,
                color_rgb,
            };
        }
    }

    if let Some(seasons) = mmr
        .queue_skills
        .competitive
        .as_ref()
        .and_then(|c| c.seasonal_info_by_season_id.as_ref())
    {
        if let Some(best_current) = seasons
            .values()
            .filter(|s| s.competitive_tier > 0)
            .max_by_key(|s| (s.competitive_tier, s.ranked_rating))
        {
            let (name, color_rgb) = catalog.tier_info(best_current.competitive_tier);
            return RankInfo {
                tier: best_current.competitive_tier,
                name,
                rr: best_current.ranked_rating,
                color_rgb,
            };
        }
    }

    RankInfo::unranked()
}

/// Scans all competitive seasons and `WinsByTier` to determine the player's all-time Peak Rank.
pub fn compute_peak_rank(mmr: &MmrResponse, catalog: &AssetCatalog) -> Option<RankInfo> {
    let mut best_tier: u32 = mmr
        .latest_competitive_update
        .as_ref()
        .map(|u| u.tier_after_update)
        .unwrap_or(0);

    if let Some(seasons) = mmr
        .queue_skills
        .competitive
        .as_ref()
        .and_then(|c| c.seasonal_info_by_season_id.as_ref())
    {
        for season in seasons.values() {
            if season.competitive_tier > best_tier {
                best_tier = season.competitive_tier;
            }
            if let Some(wins_by_tier) = &season.wins_by_tier {
                for (tier_key, wins) in wins_by_tier {
                    if *wins > 0 {
                        if let Ok(tier_val) = tier_key.parse::<u32>() {
                            if tier_val > best_tier {
                                best_tier = tier_val;
                            }
                        }
                    }
                }
            }
        }
    }

    if best_tier == 0 {
        return None;
    }

    let (name, color_rgb) = catalog.tier_info(best_tier);
    Some(RankInfo {
        tier: best_tier,
        name,
        rr: 0,
        color_rgb,
    })
}

/// Computes K/D, HS % and Winrate across recent competitive matches for a given `puuid`.
pub fn compute_recent_stats(puuid: &str, matches: &[MatchDetailsResponse]) -> RecentStats {
    if matches.is_empty() {
        return RecentStats::default();
    }

    let mut total_kills: u32 = 0;
    let mut total_deaths: u32 = 0;
    let mut total_headshots: u32 = 0;
    let mut total_bodyshots: u32 = 0;
    let mut total_legshots: u32 = 0;
    let mut wins: usize = 0;
    let mut analyzed: usize = 0;

    for m in matches {
        let Some(player) = m.players.iter().find(|p| p.subject == puuid) else {
            continue;
        };
        analyzed += 1;

        if let Some(stats) = &player.stats {
            total_kills += stats.kills;
            total_deaths += stats.deaths;
        }

        if m.teams
            .iter()
            .any(|team| team.team_id == player.team_id && team.won)
        {
            wins += 1;
        }

        for round in &m.round_results {
            for ps in &round.player_stats {
                if ps.subject == puuid {
                    for dmg in &ps.damage {
                        total_headshots += dmg.headshots;
                        total_bodyshots += dmg.bodyshots;
                        total_legshots += dmg.legshots;
                    }
                }
            }
        }
    }

    if analyzed == 0 {
        return RecentStats::default();
    }

    let kd = Some(total_kills as f32 / total_deaths.max(1) as f32);
    let total_shots = total_headshots + total_bodyshots + total_legshots;
    let hs_percent = if total_shots > 0 {
        Some((total_headshots as f32 / total_shots as f32) * 100.0)
    } else {
        None
    };
    let winrate = Some((wins as f32 / analyzed as f32) * 100.0);

    RecentStats {
        kd,
        hs_percent,
        winrate,
        matches_analyzed: analyzed,
    }
}

/// Formats the player's display name while strictly respecting Riot's Incognito mode.
pub fn format_player_name(
    incognito: bool,
    agent_name: &str,
    resolved_riot_id: Option<&(String, String)>,
) -> String {
    if incognito {
        return format!("{agent_name} (Incognito)");
    }
    match resolved_riot_id {
        Some((game_name, tag_line)) if !game_name.is_empty() => {
            if tag_line.is_empty() {
                game_name.clone()
            } else {
                format!("{game_name}#{tag_line}")
            }
        }
        _ => "Joueur".to_string(),
    }
}

/// Sorts players: Allies first, Enemies second, then descending by rank tier and RR.
pub fn sort_players(players: &mut [PlayerRow]) {
    players.sort_by(|a, b| {
        a.team
            .cmp(&b.team)
            .then_with(|| b.current_rank.tier.cmp(&a.current_rank.tier))
            .then_with(|| b.current_rank.rr.cmp(&a.current_rank.rr))
            .then_with(|| a.display_name.cmp(&b.display_name))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::models::TeamSide;
    use crate::riot::types::{
        CompetitiveQueueSkill, CompetitiveUpdate, DamageEntry, MatchInfo, MatchPlayer,
        MatchPlayerStats, MatchTeam, PlayerRoundStats, QueueSkills, RoundResult, SeasonalInfo,
    };
    use std::collections::HashMap;

    #[test]
    fn computes_peak_rank_across_seasons_and_wins_by_tier() {
        let catalog = AssetCatalog::with_fallbacks();
        let mut wins_by_tier = HashMap::new();
        wins_by_tier.insert("22".to_string(), 3);
        wins_by_tier.insert("24".to_string(), 0); // 0 wins should be ignored

        let mut seasons = HashMap::new();
        seasons.insert(
            "s1".to_string(),
            SeasonalInfo {
                season_id: "s1".to_string(),
                competitive_tier: 18,
                ranked_rating: 50,
                number_of_wins_with_placements: 10,
                number_of_games: 20,
                wins_by_tier: Some(wins_by_tier),
            },
        );

        let mmr = MmrResponse {
            subject: "p1".to_string(),
            latest_competitive_update: Some(CompetitiveUpdate {
                tier_after_update: 19,
                ranked_rating_after_update: 45,
            }),
            queue_skills: QueueSkills {
                competitive: Some(CompetitiveQueueSkill {
                    seasonal_info_by_season_id: Some(seasons),
                }),
            },
        };

        let current = compute_current_rank(&mmr, &catalog);
        assert_eq!(current.tier, 19);
        assert_eq!(current.name, "Diamond 2");
        assert_eq!(current.rr, 45);

        let peak = compute_peak_rank(&mmr, &catalog).expect("peak rank should exist");
        assert_eq!(peak.tier, 22);
        assert_eq!(peak.name, "Ascendant 2");
    }

    #[test]
    fn handles_unranked_and_empty_mmr() {
        let catalog = AssetCatalog::with_fallbacks();
        let mmr = MmrResponse::default();
        assert_eq!(compute_current_rank(&mmr, &catalog).tier, 0);
        assert!(compute_peak_rank(&mmr, &catalog).is_none());
    }

    #[test]
    fn computes_recent_stats_with_zero_deaths_and_zero_shots() {
        let m1 = MatchDetailsResponse {
            match_info: MatchInfo {
                match_id: "m1".to_string(),
                queue_id: "competitive".to_string(),
            },
            players: vec![MatchPlayer {
                subject: "p1".to_string(),
                team_id: "Blue".to_string(),
                stats: Some(MatchPlayerStats {
                    kills: 15,
                    deaths: 0,
                    assists: 4,
                }),
            }],
            teams: vec![MatchTeam {
                team_id: "Blue".to_string(),
                won: true,
            }],
            round_results: vec![],
        };

        let stats = compute_recent_stats("p1", &[m1]);
        assert_eq!(stats.matches_analyzed, 1);
        assert_eq!(stats.kd, Some(15.0));
        assert_eq!(stats.hs_percent, None);
        assert_eq!(stats.winrate, Some(100.0));
    }

    #[test]
    fn computes_kd_hs_and_winrate_across_multiple_matches() {
        let m1 = MatchDetailsResponse {
            match_info: MatchInfo::default(),
            players: vec![MatchPlayer {
                subject: "p1".to_string(),
                team_id: "Blue".to_string(),
                stats: Some(MatchPlayerStats {
                    kills: 20,
                    deaths: 10,
                    assists: 2,
                }),
            }],
            teams: vec![MatchTeam {
                team_id: "Blue".to_string(),
                won: true,
            }],
            round_results: vec![RoundResult {
                player_stats: vec![PlayerRoundStats {
                    subject: "p1".to_string(),
                    damage: vec![DamageEntry {
                        headshots: 4,
                        bodyshots: 6,
                        legshots: 0,
                    }],
                }],
            }],
        };

        let m2 = MatchDetailsResponse {
            match_info: MatchInfo::default(),
            players: vec![MatchPlayer {
                subject: "p1".to_string(),
                team_id: "Red".to_string(),
                stats: Some(MatchPlayerStats {
                    kills: 10,
                    deaths: 10,
                    assists: 3,
                }),
            }],
            teams: vec![MatchTeam {
                team_id: "Red".to_string(),
                won: false,
            }],
            round_results: vec![RoundResult {
                player_stats: vec![PlayerRoundStats {
                    subject: "p1".to_string(),
                    damage: vec![DamageEntry {
                        headshots: 1,
                        bodyshots: 7,
                        legshots: 2,
                    }],
                }],
            }],
        };

        let stats = compute_recent_stats("p1", &[m1, m2]);
        assert_eq!(stats.matches_analyzed, 2);
        assert!((stats.kd.unwrap() - 1.5).abs() < 0.001);
        assert!((stats.hs_percent.unwrap() - 25.0).abs() < 0.001);
        assert!((stats.winrate.unwrap() - 50.0).abs() < 0.001);
    }

    #[test]
    fn respects_incognito_and_sorts_allies_then_enemies_by_rank() {
        let name = format_player_name(true, "Jett", Some(&("SecretName".into(), "EUW".into())));
        assert_eq!(name, "Jett (Incognito)");

        let mut rows = vec![
            PlayerRow {
                puuid: "e1".into(),
                display_name: "EnemyHigh".into(),
                incognito: false,
                agent_name: "Reyna".into(),
                agent_id: "".into(),
                team: TeamSide::Enemy,
                account_level: 50,
                hide_account_level: false,
                current_rank: RankInfo {
                    tier: 21,
                    name: "Ascendant 1".into(),
                    rr: 10,
                    color_rgb: [0, 0, 0],
                },
                peak_rank: None,
                recent_stats: RecentStats::default(),
                is_self: false,
            },
            PlayerRow {
                puuid: "a1".into(),
                display_name: "AllyLow".into(),
                incognito: false,
                agent_name: "Sova".into(),
                agent_id: "".into(),
                team: TeamSide::Ally,
                account_level: 50,
                hide_account_level: false,
                current_rank: RankInfo {
                    tier: 15,
                    name: "Platinum 1".into(),
                    rr: 20,
                    color_rgb: [0, 0, 0],
                },
                peak_rank: None,
                recent_stats: RecentStats::default(),
                is_self: false,
            },
            PlayerRow {
                puuid: "a2".into(),
                display_name: "AllyHigh".into(),
                incognito: false,
                agent_name: "Jett".into(),
                agent_id: "".into(),
                team: TeamSide::Ally,
                account_level: 50,
                hide_account_level: false,
                current_rank: RankInfo {
                    tier: 18,
                    name: "Diamond 1".into(),
                    rr: 80,
                    color_rgb: [0, 0, 0],
                },
                peak_rank: None,
                recent_stats: RecentStats::default(),
                is_self: false,
            },
        ];

        sort_players(&mut rows);
        assert_eq!(rows[0].display_name, "AllyHigh");
        assert_eq!(rows[1].display_name, "AllyLow");
        assert_eq!(rows[2].display_name, "EnemyHigh");
    }
}
