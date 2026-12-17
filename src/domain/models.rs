#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamePhase {
    Offline,
    Menu,
    Pregame,
    Ingame,
}

impl GamePhase {
    pub fn label(self) -> &'static str {
        match self {
            GamePhase::Offline => "Offline",
            GamePhase::Menu => "Menu",
            GamePhase::Pregame => "Agent Select",
            GamePhase::Ingame => "En partie",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TeamSide {
    Ally,
    Enemy,
}

impl TeamSide {
    pub fn label(self) -> &'static str {
        match self {
            TeamSide::Ally => "Allies",
            TeamSide::Enemy => "Ennemis",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankInfo {
    pub tier: u32,
    pub name: String,
    pub rr: u32,
    pub color_rgb: [u8; 3],
}

impl RankInfo {
    pub fn unranked() -> Self {
        Self {
            tier: 0,
            name: "Unranked".to_string(),
            rr: 0,
            color_rgb: [140, 145, 155],
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecentStats {
    pub kd: Option<f32>,
    pub hs_percent: Option<f32>,
    pub winrate: Option<f32>,
    pub matches_analyzed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PremadeGroup {
    pub group_id: usize,
    pub size: usize,
    pub color_rgb: [u8; 3],
}

impl PremadeGroup {
    pub fn label(&self) -> String {
        match self.size {
            2 => "DUO".to_string(),
            3 => "TRIO".to_string(),
            4 => "4-STACK".to_string(),
            5 => "5-STACK".to_string(),
            n => format!("{n}-STACK"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayerRow {
    pub puuid: String,
    pub display_name: String,
    pub incognito: bool,
    pub agent_name: String,
    pub agent_id: String,
    pub team: TeamSide,
    pub account_level: u32,
    pub hide_account_level: bool,
    pub current_rank: RankInfo,
    pub peak_rank: Option<RankInfo>,
    pub recent_stats: RecentStats,
    pub premade: Option<PremadeGroup>,
    pub is_self: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchSnapshot {
    pub match_id: String,
    pub map_name: String,
    pub phase: GamePhase,
    pub players: Vec<PlayerRow>,
    pub loaded_players: usize,
    pub total_players: usize,
}

#[derive(Debug, Clone)]
pub struct TrackerState {
    pub phase: GamePhase,
    pub status_message: String,
    pub last_error: Option<String>,
    pub shard: Option<String>,
    pub region: Option<String>,
    pub snapshot: Option<MatchSnapshot>,
    pub cached_players: usize,
}

impl Default for TrackerState {
    fn default() -> Self {
        Self {
            phase: GamePhase::Offline,
            status_message: "En attente du Riot Client / Valorant...".to_string(),
            last_error: None,
            shard: None,
            region: None,
            snapshot: None,
            cached_players: 0,
        }
    }
}
