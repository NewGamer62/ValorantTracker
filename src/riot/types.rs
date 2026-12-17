use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct PregamePlayerResponse {
    #[serde(rename = "MatchID")]
    pub match_id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PregameMatchResponse {
    #[serde(rename = "ID")]
    pub id: String,
    #[serde(rename = "MapID", default)]
    pub map_id: String,
    #[serde(rename = "AllyTeam")]
    pub ally_team: Option<PregameTeam>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PregameTeam {
    #[serde(rename = "TeamID", default)]
    pub team_id: String,
    #[serde(rename = "Players", default)]
    pub players: Vec<PregamePlayer>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PregamePlayer {
    #[serde(rename = "Subject")]
    pub subject: String,
    #[serde(rename = "CharacterID", default)]
    pub character_id: String,
    #[serde(rename = "CharacterSelectionState", default)]
    pub selection_state: String,
    #[serde(rename = "PlayerIdentity", default)]
    pub player_identity: PlayerIdentity,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CoregamePlayerResponse {
    #[serde(rename = "MatchID")]
    pub match_id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CoregameMatchResponse {
    #[serde(rename = "MatchID")]
    pub match_id: String,
    #[serde(rename = "MapID", default)]
    pub map_id: String,
    #[serde(rename = "Players", default)]
    pub players: Vec<CoregamePlayer>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CoregamePlayer {
    #[serde(rename = "Subject")]
    pub subject: String,
    #[serde(rename = "TeamID", default)]
    pub team_id: String,
    #[serde(rename = "CharacterID", default)]
    pub character_id: String,
    #[serde(rename = "PlayerIdentity", default)]
    pub player_identity: PlayerIdentity,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PlayerIdentity {
    #[serde(rename = "AccountLevel", default)]
    pub account_level: u32,
    #[serde(rename = "Incognito", default)]
    pub incognito: bool,
    #[serde(rename = "HideAccountLevel", default)]
    pub hide_account_level: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NameServiceEntry {
    #[serde(rename = "Subject")]
    pub subject: String,
    #[serde(rename = "GameName", default)]
    pub game_name: String,
    #[serde(rename = "TagLine", default)]
    pub tag_line: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MmrResponse {
    #[serde(rename = "Subject", default)]
    pub subject: String,
    #[serde(rename = "LatestCompetitiveUpdate")]
    pub latest_competitive_update: Option<CompetitiveUpdate>,
    #[serde(rename = "QueueSkills", default)]
    pub queue_skills: QueueSkills,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CompetitiveUpdate {
    #[serde(rename = "TierAfterUpdate", default)]
    pub tier_after_update: u32,
    #[serde(rename = "RankedRatingAfterUpdate", default)]
    pub ranked_rating_after_update: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct QueueSkills {
    #[serde(default)]
    pub competitive: Option<CompetitiveQueueSkill>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CompetitiveQueueSkill {
    #[serde(rename = "SeasonalInfoBySeasonID", default)]
    pub seasonal_info_by_season_id: Option<HashMap<String, SeasonalInfo>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SeasonalInfo {
    #[serde(rename = "SeasonID", default)]
    pub season_id: String,
    #[serde(rename = "CompetitiveTier", default)]
    pub competitive_tier: u32,
    #[serde(rename = "RankedRating", default)]
    pub ranked_rating: u32,
    #[serde(rename = "NumberOfWinsWithPlacements", default)]
    pub number_of_wins_with_placements: u32,
    #[serde(rename = "NumberOfGames", default)]
    pub number_of_games: u32,
    #[serde(rename = "WinsByTier", default)]
    pub wins_by_tier: Option<HashMap<String, u32>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MatchHistoryResponse {
    #[serde(rename = "History", default)]
    pub history: Vec<MatchHistoryEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MatchHistoryEntry {
    #[serde(rename = "MatchID")]
    pub match_id: String,
    #[serde(rename = "QueueID", default)]
    pub queue_id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MatchDetailsResponse {
    #[serde(rename = "matchInfo", default)]
    pub match_info: MatchInfo,
    #[serde(default)]
    pub players: Vec<MatchPlayer>,
    #[serde(default)]
    pub teams: Vec<MatchTeam>,
    #[serde(rename = "roundResults", default)]
    pub round_results: Vec<RoundResult>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MatchInfo {
    #[serde(rename = "matchId", default)]
    pub match_id: String,
    #[serde(rename = "queueID", default)]
    pub queue_id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MatchPlayer {
    #[serde(default)]
    pub subject: String,
    #[serde(rename = "teamId", default)]
    pub team_id: String,
    #[serde(rename = "partyId", default)]
    pub party_id: String,
    #[serde(default)]
    pub stats: Option<MatchPlayerStats>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MatchPlayerStats {
    #[serde(default)]
    pub kills: u32,
    #[serde(default)]
    pub deaths: u32,
    #[serde(default)]
    pub assists: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MatchTeam {
    #[serde(rename = "teamId", default)]
    pub team_id: String,
    #[serde(default)]
    pub won: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RoundResult {
    #[serde(rename = "playerStats", default)]
    pub player_stats: Vec<PlayerRoundStats>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PlayerRoundStats {
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub damage: Vec<DamageEntry>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct DamageEntry {
    #[serde(default)]
    pub headshots: u32,
    #[serde(default)]
    pub bodyshots: u32,
    #[serde(default)]
    pub legshots: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_pregame_match_fixture() {
        let json = r#"{
            "ID": "match-pregame-001",
            "MapID": "/Game/Maps/Ascent/Ascent",
            "AllyTeam": {
                "TeamID": "Blue",
                "Players": [
                    {
                        "Subject": "puuid-player-1",
                        "CharacterID": "add6443a-41bd-e414-f6ad-e58d267f4e95",
                        "CharacterSelectionState": "locked",
                        "PlayerIdentity": {
                            "AccountLevel": 142,
                            "Incognito": false,
                            "HideAccountLevel": false
                        }
                    }
                ]
            }
        }"#;

        let parsed: PregameMatchResponse = serde_json::from_str(json).expect("valid pregame json");
        assert_eq!(parsed.id, "match-pregame-001");
        let team = parsed.ally_team.expect("ally team present");
        assert_eq!(team.players.len(), 1);
        assert_eq!(team.players[0].player_identity.account_level, 142);
    }

    #[test]
    fn deserializes_coregame_match_fixture() {
        let json = r#"{
            "MatchID": "match-core-001",
            "MapID": "/Game/Maps/Haven/Haven",
            "Players": [
                {
                    "Subject": "puuid-player-1",
                    "TeamID": "Blue",
                    "CharacterID": "add6443a-41bd-e414-f6ad-e58d267f4e95",
                    "PlayerIdentity": { "AccountLevel": 80, "Incognito": true }
                }
            ]
        }"#;

        let parsed: CoregameMatchResponse =
            serde_json::from_str(json).expect("valid coregame json");
        assert_eq!(parsed.match_id, "match-core-001");
        assert!(parsed.players[0].player_identity.incognito);
    }

    #[test]
    fn deserializes_mmr_and_match_details_fixtures() {
        let mmr_json = r#"{
            "Subject": "puuid-player-1",
            "LatestCompetitiveUpdate": {
                "TierAfterUpdate": 18,
                "RankedRatingAfterUpdate": 64
            },
            "QueueSkills": {
                "competitive": {
                    "SeasonalInfoBySeasonID": {
                        "season-1": {
                            "SeasonID": "season-1",
                            "CompetitiveTier": 15,
                            "RankedRating": 20,
                            "WinsByTier": { "15": 4, "21": 2 }
                        }
                    }
                }
            }
        }"#;

        let mmr: MmrResponse = serde_json::from_str(mmr_json).expect("valid mmr json");
        let update = mmr.latest_competitive_update.expect("latest update");
        assert_eq!(update.tier_after_update, 18);
        assert_eq!(update.ranked_rating_after_update, 64);

        let details_json = r#"{
            "matchInfo": { "matchId": "m-1", "queueID": "competitive" },
            "players": [
                {
                    "subject": "puuid-player-1",
                    "teamId": "Blue",
                    "stats": { "kills": 20, "deaths": 10, "assists": 5 }
                }
            ],
            "teams": [
                { "teamId": "Blue", "won": true },
                { "teamId": "Red", "won": false }
            ],
            "roundResults": [
                {
                    "playerStats": [
                        {
                            "subject": "puuid-player-1",
                            "damage": [
                                { "headshots": 3, "bodyshots": 6, "legshots": 1 }
                            ]
                        }
                    ]
                }
            ]
        }"#;

        let details: MatchDetailsResponse =
            serde_json::from_str(details_json).expect("valid match details json");
        assert_eq!(details.players[0].stats.as_ref().unwrap().kills, 20);
        assert_eq!(details.round_results[0].player_stats[0].damage[0].headshots, 3);
    }
}
