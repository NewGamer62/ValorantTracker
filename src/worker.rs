use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, watch, Mutex, Semaphore};
use tracing::{debug, info, warn};

use crate::assets::cache::{load_or_fetch_catalog, AssetCatalog};
use crate::domain::models::{
    GamePhase, MatchSnapshot, PlayerRow, RankInfo, RecentStats, TeamSide, TrackerState,
};
use crate::domain::stats::{
    assign_premades, compute_current_rank, compute_peak_rank, compute_recent_stats,
    format_player_name, sort_players,
};
use crate::riot::auth::{discover_and_authenticate, fetch_local_party_map};
use crate::riot::client::{RiotApiError, RiotClient};
use crate::riot::types::MatchDetailsResponse;

#[derive(Debug, Clone)]
pub enum WorkerCommand {
    RefreshNow,
    SetHistoryCount(usize),
}

#[derive(Debug, Clone)]
struct CachedPlayerProfile {
    current_rank: RankInfo,
    peak_rank: Option<RankInfo>,
    recent_stats: RecentStats,
    history_count: usize,
}

#[derive(Default)]
struct SessionCache {
    profiles: HashMap<String, CachedPlayerProfile>,
    match_details: HashMap<String, MatchDetailsResponse>,
    names: HashMap<String, (String, String)>,
}

struct RawMatchPlayer {
    puuid: String,
    character_id: String,
    team: TeamSide,
    incognito: bool,
    account_level: u32,
    hide_account_level: bool,
}

/// Runs the adaptive background polling loop until the command channel closes.
pub async fn run_tracker_worker(
    state_tx: watch::Sender<TrackerState>,
    mut cmd_rx: mpsc::Receiver<WorkerCommand>,
    on_state_change: Arc<dyn Fn() + Send + Sync>,
) {
    let catalog = Arc::new(load_or_fetch_catalog().await);
    let cache = Arc::new(Mutex::new(SessionCache::default()));
    let semaphore = Arc::new(Semaphore::new(4));

    let mut client: Option<RiotClient> = None;
    let mut history_count: usize = 5;
    let mut loaded_ingame_match_id: Option<String> = None;
    let mut force_refresh = false;

    loop {
        let mut next_delay = Duration::from_secs(5);

        if client.is_none() {
            match discover_and_authenticate().await {
                Ok(creds) => {
                    info!(
                        "Connecte au Riot Client local (region={}, shard={})",
                        creds.region, creds.shard
                    );
                    match RiotClient::new(creds.clone()) {
                        Ok(c) => {
                            client = Some(c);
                            publish(
                                &state_tx,
                                &on_state_change,
                                TrackerState {
                                    phase: GamePhase::Menu,
                                    status_message: "Connecte au Riot Client (Menu)".to_string(),
                                    last_error: None,
                                    shard: Some(creds.shard),
                                    region: Some(creds.region),
                                    snapshot: None,
                                    cached_players: cache.lock().await.profiles.len(),
                                },
                            );
                        }
                        Err(err) => {
                            publish_offline(&state_tx, &on_state_change, Some(err.to_string()));
                        }
                    }
                }
                Err(err) => {
                    debug!("Riot Client hors-ligne : {err}");
                    loaded_ingame_match_id = None;
                    publish_offline(&state_tx, &on_state_change, None);
                }
            }
        }

        if let Some(ref riot) = client {
            match poll_once(
                riot,
                &catalog,
                &cache,
                &semaphore,
                history_count,
                &mut loaded_ingame_match_id,
                force_refresh,
            )
            .await
            {
                Ok((Some(new_state), delay)) => {
                    next_delay = delay;
                    publish(&state_tx, &on_state_change, new_state);
                }
                Ok((None, delay)) => {
                    next_delay = delay;
                }
                Err(RiotApiError::Auth(err)) => {
                    warn!("Session Riot perdue ({err}), retour Offline");
                    client = None;
                    loaded_ingame_match_id = None;
                    publish_offline(&state_tx, &on_state_change, Some(err.to_string()));
                }
                Err(RiotApiError::RateLimited) => {
                    warn!("Rate limit Riot (429), pause de 15s");
                    next_delay = Duration::from_secs(15);
                    let mut st = state_tx.borrow().clone();
                    st.last_error = Some("Rate limit Riot (429) - nouvelle tentative dans 15s".to_string());
                    publish(&state_tx, &on_state_change, st);
                }
                Err(err) => {
                    warn!("Erreur polling Riot : {err}");
                    let mut st = state_tx.borrow().clone();
                    st.last_error = Some(err.to_string());
                    publish(&state_tx, &on_state_change, st);
                }
            }
        }

        force_refresh = false;

        tokio::select! {
            _ = tokio::time::sleep(next_delay) => {}
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(WorkerCommand::RefreshNow) => {
                        loaded_ingame_match_id = None;
                        force_refresh = true;
                    }
                    Some(WorkerCommand::SetHistoryCount(count)) => {
                        history_count = count.clamp(1, 10);
                        loaded_ingame_match_id = None;
                        force_refresh = true;
                    }
                    None => break,
                }
            }
        }
    }
}

fn publish(
    tx: &watch::Sender<TrackerState>,
    on_state_change: &Arc<dyn Fn() + Send + Sync>,
    state: TrackerState,
) {
    let _ = tx.send(state);
    on_state_change();
}

fn publish_offline(
    tx: &watch::Sender<TrackerState>,
    on_state_change: &Arc<dyn Fn() + Send + Sync>,
    error: Option<String>,
) {
    publish(
        tx,
        on_state_change,
        TrackerState {
            phase: GamePhase::Offline,
            status_message: "Valorant / Riot Client non detecte".to_string(),
            last_error: error,
            shard: None,
            region: None,
            snapshot: None,
            cached_players: 0,
        },
    );
}

async fn poll_once(
    riot: &RiotClient,
    catalog: &Arc<AssetCatalog>,
    cache: &Arc<Mutex<SessionCache>>,
    semaphore: &Arc<Semaphore>,
    history_count: usize,
    loaded_ingame_match_id: &mut Option<String>,
    force_refresh: bool,
) -> Result<(Option<TrackerState>, Duration), RiotApiError> {
    let creds = riot.credentials().await;

    // 1. Check Ingame (Coregame) first
    if let Some(match_id) = riot.get_coregame_match_id().await? {
        if !force_refresh && loaded_ingame_match_id.as_deref() == Some(match_id.as_str()) {
            // Already fully loaded for this match: keep current snapshot & avoid UI repaint
            return Ok((None, Duration::from_secs(10)));
        }

        if let Some(core_match) = riot.get_coregame_match(&match_id).await? {
            let self_team_id = core_match
                .players
                .iter()
                .find(|p| p.subject == creds.puuid)
                .map(|p| p.team_id.as_str())
                .unwrap_or("Blue");

            let raw_players: Vec<RawMatchPlayer> = core_match
                .players
                .iter()
                .map(|p| RawMatchPlayer {
                    puuid: p.subject.clone(),
                    character_id: p.character_id.clone(),
                    team: if p.team_id == self_team_id {
                        TeamSide::Ally
                    } else {
                        TeamSide::Enemy
                    },
                    incognito: p.player_identity.incognito,
                    account_level: p.player_identity.account_level,
                    hide_account_level: p.player_identity.hide_account_level,
                })
                .collect();

            let snapshot = build_match_snapshot(
                riot,
                catalog,
                cache,
                semaphore,
                &creds.puuid,
                core_match.match_id,
                core_match.map_id,
                GamePhase::Ingame,
                raw_players,
                history_count,
                force_refresh,
            )
            .await?;

            *loaded_ingame_match_id = Some(snapshot.match_id.clone());
            let cached_players = cache.lock().await.profiles.len();

            return Ok((
                Some(TrackerState {
                    phase: GamePhase::Ingame,
                    status_message: format!(
                        "En partie - {} ({}/{} joueurs)",
                        snapshot.map_name, snapshot.loaded_players, snapshot.total_players
                    ),
                    last_error: None,
                    shard: Some(creds.shard),
                    region: Some(creds.region),
                    snapshot: Some(snapshot),
                    cached_players,
                }),
                Duration::from_secs(10),
            ));
        }
    }

    *loaded_ingame_match_id = None;

    // 2. Check Pregame (Agent Select)
    if let Some(match_id) = riot.get_pregame_match_id().await? {
        if let Some(pregame) = riot.get_pregame_match(&match_id).await? {
            let raw_players: Vec<RawMatchPlayer> = pregame
                .ally_team
                .map(|t| t.players)
                .unwrap_or_default()
                .into_iter()
                .map(|p| RawMatchPlayer {
                    puuid: p.subject,
                    character_id: p.character_id,
                    team: TeamSide::Ally,
                    incognito: p.player_identity.incognito,
                    account_level: p.player_identity.account_level,
                    hide_account_level: p.player_identity.hide_account_level,
                })
                .collect();

            let snapshot = build_match_snapshot(
                riot,
                catalog,
                cache,
                semaphore,
                &creds.puuid,
                pregame.id,
                pregame.map_id,
                GamePhase::Pregame,
                raw_players,
                history_count,
                force_refresh,
            )
            .await?;

            let cached_players = cache.lock().await.profiles.len();
            return Ok((
                Some(TrackerState {
                    phase: GamePhase::Pregame,
                    status_message: format!("Agent Select - {}", snapshot.map_name),
                    last_error: None,
                    shard: Some(creds.shard),
                    region: Some(creds.region),
                    snapshot: Some(snapshot),
                    cached_players,
                }),
                Duration::from_secs(2),
            ));
        }
    }

    // 3. Otherwise Menu
    let cached_players = cache.lock().await.profiles.len();
    Ok((
        Some(TrackerState {
            phase: GamePhase::Menu,
            status_message: "Dans le menu Valorant (en attente de match)".to_string(),
            last_error: None,
            shard: Some(creds.shard),
            region: Some(creds.region),
            snapshot: None,
            cached_players,
        }),
        Duration::from_secs(5),
    ))
}

#[allow(clippy::too_many_arguments)]
async fn build_match_snapshot(
    riot: &RiotClient,
    catalog: &Arc<AssetCatalog>,
    cache: &Arc<Mutex<SessionCache>>,
    semaphore: &Arc<Semaphore>,
    self_puuid: &str,
    match_id: String,
    map_id: String,
    phase: GamePhase,
    raw_players: Vec<RawMatchPlayer>,
    history_count: usize,
    force_refresh: bool,
) -> Result<MatchSnapshot, RiotApiError> {
    let total_players = raw_players.len();

    // Resolve missing Riot IDs in one batch PUT
    let missing_names: Vec<String> = {
        let guard = cache.lock().await;
        raw_players
            .iter()
            .filter(|p| !p.incognito && !guard.names.contains_key(&p.puuid))
            .map(|p| p.puuid.clone())
            .collect()
    };

    if !missing_names.is_empty() {
        match riot.resolve_names(&missing_names).await {
            Ok(resolved) => {
                let mut guard = cache.lock().await;
                guard.names.extend(resolved);
            }
            Err(err) => warn!("Impossible de resoudre certains Riot IDs : {err}"),
        }
    }

    // Fetch player profiles concurrently with bounded semaphore
    let mut handles = Vec::with_capacity(total_players);
    for raw in raw_players {
        let riot = riot.clone();
        let catalog = Arc::clone(catalog);
        let cache = Arc::clone(cache);
        let semaphore = Arc::clone(semaphore);
        let is_self = raw.puuid == self_puuid;

        handles.push(tokio::spawn(async move {
            let cached_profile = if !force_refresh {
                let guard = cache.lock().await;
                guard
                    .profiles
                    .get(&raw.puuid)
                    .filter(|p| p.history_count == history_count)
                    .cloned()
            } else {
                None
            };

            let profile = match cached_profile {
                Some(p) => p,
                None => {
                    let _permit = semaphore.acquire().await.ok();
                    let fetched =
                        fetch_player_profile(&riot, &catalog, &cache, &raw.puuid, history_count)
                            .await;
                    let mut guard = cache.lock().await;
                    guard.profiles.insert(raw.puuid.clone(), fetched.clone());
                    fetched
                }
            };

            let agent_name = catalog.agent_name(&raw.character_id);
            let resolved_name = {
                let guard = cache.lock().await;
                guard.names.get(&raw.puuid).cloned()
            };
            let display_name =
                format_player_name(raw.incognito, &agent_name, resolved_name.as_ref());

            PlayerRow {
                puuid: raw.puuid,
                display_name,
                incognito: raw.incognito,
                agent_name,
                agent_id: raw.character_id,
                team: raw.team,
                account_level: raw.account_level,
                hide_account_level: raw.hide_account_level,
                current_rank: profile.current_rank,
                peak_rank: profile.peak_rank,
                recent_stats: profile.recent_stats,
                premade: None,
                is_self,
            }
        }));
    }

    let mut players = Vec::with_capacity(total_players);
    for handle in handles {
        if let Ok(row) = handle.await {
            players.push(row);
        }
    }

    let presence_parties = fetch_local_party_map().await;
    let cached_matches: Vec<MatchDetailsResponse> = {
        let guard = cache.lock().await;
        guard.match_details.values().cloned().collect()
    };
    assign_premades(&mut players, &presence_parties, &cached_matches);
    sort_players(&mut players);
    let loaded_players = players.len();

    Ok(MatchSnapshot {
        match_id,
        map_name: catalog.map_name(&map_id),
        phase,
        players,
        loaded_players,
        total_players,
    })
}

async fn fetch_player_profile(
    riot: &RiotClient,
    catalog: &AssetCatalog,
    cache: &Arc<Mutex<SessionCache>>,
    puuid: &str,
    history_count: usize,
) -> CachedPlayerProfile {
    let (current_rank, peak_rank) = match riot.get_mmr(puuid).await {
        Ok(Some(mmr)) => (
            compute_current_rank(&mmr, catalog),
            compute_peak_rank(&mmr, catalog),
        ),
        Ok(None) => (RankInfo::unranked(), None),
        Err(err) => {
            debug!("Erreur MMR pour {puuid}: {err}");
            (RankInfo::unranked(), None)
        }
    };

    let mut details_list = Vec::new();
    if let Ok(Some(history)) = riot.get_recent_match_history(puuid, history_count).await {
        for entry in history.history.into_iter().take(history_count) {
            let cached_detail = {
                let guard = cache.lock().await;
                guard.match_details.get(&entry.match_id).cloned()
            };

            if let Some(detail) = cached_detail {
                details_list.push(detail);
                continue;
            }

            if let Ok(Some(detail)) = riot.get_match_details(&entry.match_id).await {
                let mut guard = cache.lock().await;
                guard
                    .match_details
                    .insert(entry.match_id.clone(), detail.clone());
                details_list.push(detail);
            }
        }
    }

    let recent_stats = compute_recent_stats(puuid, &details_list);

    CachedPlayerProfile {
        current_rank,
        peak_rank,
        recent_stats,
        history_count,
    }
}
