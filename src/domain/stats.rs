use std::collections::HashMap;

use crate::assets::cache::AssetCatalog;
use crate::domain::models::{PlayerRow, PremadeGroup, RankInfo, RecentStats};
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

const PREMADE_PALETTE: &[[u8; 3]] = &[
    [56, 189, 248],  // Cyan
    [251, 191, 36],  // Amber
    [192, 132, 252], // Violet
    [244, 114, 182], // Pink
    [74, 222, 128],  // Emerald
];

/// Detects premade stacks (DUO, TRIO, 4-STACK, 5-STACK) among same-team players
/// by cross-referencing local presence `partyId` and recent `MatchDetailsResponse` `partyId`.
pub fn assign_premades(
    players: &mut [PlayerRow],
    presence_parties: &HashMap<String, String>,
    recent_matches: &[MatchDetailsResponse],
) {
    let n = players.len();
    if n < 2 {
        return;
    }

    let index_by_puuid: HashMap<&str, usize> = players
        .iter()
        .enumerate()
        .map(|(i, p)| (p.puuid.as_str(), i))
        .collect();

    let mut parent: Vec<usize> = (0..n).collect();

    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }

    let mut union_same_team = |a: usize, b: usize| {
        if players[a].team != players[b].team {
            return;
        }
        let ra = find(&mut parent, a);
        let rb = find(&mut parent, b);
        if ra != rb {
            parent[rb] = ra;
        }
    };

    // 1. Link players sharing a live local presence partyId
    let mut by_presence_party: HashMap<&str, Vec<usize>> = HashMap::new();
    for (idx, p) in players.iter().enumerate() {
        if let Some(party_id) = presence_parties.get(&p.puuid) {
            if !party_id.is_empty() {
                by_presence_party
                    .entry(party_id.as_str())
                    .or_default()
                    .push(idx);
            }
        }
    }
    for members in by_presence_party.values() {
        for pair in members.windows(2) {
            union_same_team(pair[0], pair[1]);
        }
    }

    // 2. Link players who shared a non-empty partyId in any recent match
    for m in recent_matches {
        let mut by_match_party: HashMap<&str, Vec<usize>> = HashMap::new();
        for mp in &m.players {
            if mp.party_id.is_empty() {
                continue;
            }
            if let Some(&idx) = index_by_puuid.get(mp.subject.as_str()) {
                by_match_party
                    .entry(mp.party_id.as_str())
                    .or_default()
                    .push(idx);
            }
        }
        for members in by_match_party.values() {
            for pair in members.windows(2) {
                union_same_team(pair[0], pair[1]);
            }
        }
    }

    // 3. Collect connected components of size >= 2
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..n {
        let root = find(&mut parent, i);
        groups.entry(root).or_default().push(i);
    }

    let mut multi_groups: Vec<Vec<usize>> = groups
        .into_values()
        .filter(|members| members.len() >= 2)
        .collect();
    multi_groups.sort_by_key(|m| m[0]);

    for (group_idx, members) in multi_groups.into_iter().enumerate() {
        let size = members.len();
        let color_rgb = PREMADE_PALETTE[group_idx % PREMADE_PALETTE.len()];
        let group_id = group_idx + 1;
        for idx in members {
            players[idx].premade = Some(PremadeGroup {
                group_id,
                size,
                color_rgb,
            });
        }
    }
}

/// Sorts players: Allies first, Enemies second; groups premade stacks together,
/// then descending by rank tier and RR.
pub fn sort_players(players: &mut [PlayerRow]) {
    let mut group_max_tier: HashMap<usize, u32> = HashMap::new();
    for p in players.iter() {
        if let Some(ref g) = p.premade {
            let entry = group_max_tier.entry(g.group_id).or_insert(0);
            if p.current_rank.tier > *entry {
                *entry = p.current_rank.tier;
            }
        }
    }

    players.sort_by(|a, b| {
        let a_group_rank = a
            .premade
            .as_ref()
            .and_then(|g| group_max_tier.get(&g.group_id).copied())
            .unwrap_or(a.current_rank.tier);
        let b_group_rank = b
            .premade
            .as_ref()
            .and_then(|g| group_max_tier.get(&g.group_id).copied())
            .unwrap_or(b.current_rank.tier);

        let a_gid = a.premade.as_ref().map(|g| g.group_id).unwrap_or(usize::MAX);
        let b_gid = b.premade.as_ref().map(|g| g.group_id).unwrap_or(usize::MAX);

        a.team
            .cmp(&b.team)
            .then_with(|| b_group_rank.cmp(&a_group_rank))
            .then_with(|| a_gid.cmp(&b_gid))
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
                party_id: String::new(),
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
                party_id: String::new(),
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
                party_id: String::new(),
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
                premade: None,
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
                premade: None,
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
                premade: None,
                is_self: false,
            },
        ];

        sort_players(&mut rows);
        assert_eq!(rows[0].display_name, "AllyHigh");
        assert_eq!(rows[1].display_name, "AllyLow");
        assert_eq!(rows[2].display_name, "EnemyHigh");
    }

    #[test]
    fn detects_premade_duo_and_trio_from_match_party_ids_and_presence() {
        let make_row = |puuid: &str, team: TeamSide, tier: u32| PlayerRow {
            puuid: puuid.into(),
            display_name: puuid.into(),
            incognito: false,
            agent_name: "Jett".into(),
            agent_id: "".into(),
            team,
            account_level: 50,
            hide_account_level: false,
            current_rank: RankInfo {
                tier,
                name: "Diamond 1".into(),
                rr: 0,
                color_rgb: [0, 0, 0],
            },
            peak_rank: None,
            recent_stats: RecentStats::default(),
            premade: None,
            is_self: false,
        };

        let mut rows = vec![
            make_row("a1", TeamSide::Ally, 18),
            make_row("a2", TeamSide::Ally, 14),
            make_row("a3", TeamSide::Ally, 17),
            make_row("e1", TeamSide::Enemy, 19),
            make_row("e2", TeamSide::Enemy, 18),
            make_row("e3", TeamSide::Enemy, 16),
        ];

        let mut presence = HashMap::new();
        presence.insert("a1".to_string(), "party-ally-duo".to_string());
        presence.insert("a2".to_string(), "party-ally-duo".to_string());

        let recent_match = MatchDetailsResponse {
            match_info: MatchInfo::default(),
            players: vec![
                MatchPlayer {
                    subject: "e1".into(),
                    team_id: "Red".into(),
                    party_id: "party-enemy-trio".into(),
                    stats: None,
                },
                MatchPlayer {
                    subject: "e2".into(),
                    team_id: "Red".into(),
                    party_id: "party-enemy-trio".into(),
                    stats: None,
                },
                MatchPlayer {
                    subject: "e3".into(),
                    team_id: "Red".into(),
                    party_id: "party-enemy-trio".into(),
                    stats: None,
                },
            ],
            teams: vec![],
            round_results: vec![],
        };

        assign_premades(&mut rows, &presence, &[recent_match]);
        sort_players(&mut rows);

        // Allies: a1+a2 (DUO, max tier 18) grouped together before solo a3 (tier 17)
        assert_eq!(rows[0].puuid, "a1");
        assert_eq!(rows[1].puuid, "a2");
        assert_eq!(rows[0].premade.as_ref().unwrap().size, 2);
        assert_eq!(
            rows[0].premade.as_ref().unwrap().group_id,
            rows[1].premade.as_ref().unwrap().group_id
        );
        assert!(rows[2].premade.is_none());

        // Enemies: e1+e2+e3 all in TRIO
        assert_eq!(rows[3].premade.as_ref().unwrap().size, 3);
        assert_eq!(rows[4].premade.as_ref().unwrap().size, 3);
        assert_eq!(rows[5].premade.as_ref().unwrap().size, 3);
    }
}
