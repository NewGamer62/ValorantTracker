use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::Deserialize;
use std::collections::HashMap;
use std::time::Duration;
use thiserror::Error;

use crate::riot::lockfile::{
    default_lockfile_path, default_shooter_log_path, read_lockfile, read_shooter_log,
    LocalDiscoveryError, LockfileData, LogClientInfo,
};

/// Standard base64-encoded `X-Riot-ClientPlatform` JSON expected by Valorant PC endpoints.
pub const DEFAULT_CLIENT_PLATFORM: &str = "ew0KCSJwbGF0Zm9ybVR5cGUiOiAiUEMiLA0KCSJwbGF0Zm9ybU9TIjogIldpbmRvd3MiLA0KCSJwbGF0Zm9ybU9TVmVyc2lvbiI6ICIxMC4wLjE5MDQyLjEuMjU2LjY0Yml0IiwNCgkicGxhdGZvcm1DaGlwc2V0IjogIlVua25vd24iDQp9";

#[derive(Debug, Clone)]
pub struct RiotCredentials {
    pub puuid: String,
    pub access_token: String,
    pub entitlements_token: String,
    pub client_version: String,
    pub client_platform: String,
    pub shard: String,
    pub region: String,
}

#[derive(Debug, Error)]
pub enum RiotAuthError {
    #[error(transparent)]
    Discovery(#[from] LocalDiscoveryError),

    #[error("Erreur HTTP vers le Riot Client local : {0}")]
    Http(#[from] reqwest::Error),

    #[error("Reponse d'authentification locale invalide (statut {0})")]
    UnexpectedStatus(u16),

    #[error("Token Riot local incomplet (champ manquant)")]
    IncompleteToken,
}

#[derive(Debug, Deserialize)]
struct EntitlementsResponse {
    #[serde(rename = "accessToken")]
    access_token: String,
    #[serde(rename = "token")]
    entitlements_token: String,
    #[serde(rename = "subject")]
    subject: String,
}

/// Discovers the local Riot Client lockfile + ShooterGame.log and fetches fresh credentials.
pub async fn discover_and_authenticate() -> Result<RiotCredentials, RiotAuthError> {
    let lockfile_path = default_lockfile_path()?;
    let log_path = default_shooter_log_path()?;
    let lockfile = read_lockfile(&lockfile_path)?;
    let log_info = read_shooter_log(&log_path)?;
    fetch_local_credentials(&lockfile, &log_info).await
}

/// Calls `GET https://127.0.0.1:<port>/entitlements/v1/token` on the local Riot Client.
///
/// The self-signed certificate acceptance is strictly scoped to this loopback-only client.
pub async fn fetch_local_credentials(
    lockfile: &LockfileData,
    log_info: &LogClientInfo,
) -> Result<RiotCredentials, RiotAuthError> {
    let local_client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_secs(5))
        .build()?;

    let url = format!(
        "{}://127.0.0.1:{}/entitlements/v1/token",
        lockfile.protocol, lockfile.port
    );
    let basic_auth = STANDARD.encode(format!("riot:{}", lockfile.password));

    let response = local_client
        .get(&url)
        .header("Authorization", format!("Basic {basic_auth}"))
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(RiotAuthError::UnexpectedStatus(response.status().as_u16()));
    }

    let payload: EntitlementsResponse = response.json().await?;
    if payload.access_token.is_empty()
        || payload.entitlements_token.is_empty()
        || payload.subject.is_empty()
    {
        return Err(RiotAuthError::IncompleteToken);
    }

    Ok(RiotCredentials {
        puuid: payload.subject,
        access_token: payload.access_token,
        entitlements_token: payload.entitlements_token,
        client_version: log_info.client_version.clone(),
        client_platform: DEFAULT_CLIENT_PLATFORM.to_string(),
        shard: log_info.shard.clone(),
        region: log_info.region.clone(),
    })
}

#[derive(Debug, Deserialize)]
struct PresencesResponse {
    #[serde(default)]
    presences: Vec<PresenceEntry>,
}

#[derive(Debug, Deserialize)]
struct PresenceEntry {
    #[serde(default)]
    puuid: String,
    #[serde(default)]
    product: String,
    #[serde(default)]
    private: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ValorantPrivatePresence {
    #[serde(rename = "partyId", default)]
    party_id: String,
}

/// Best-effort read of local Riot Client presences (`GET /chat/v4/presences`)
/// to map visible `puuid -> partyId` for immediate premade detection.
pub async fn fetch_local_party_map() -> HashMap<String, String> {
    let Ok(lockfile_path) = default_lockfile_path() else {
        return HashMap::new();
    };
    let Ok(lockfile) = read_lockfile(&lockfile_path) else {
        return HashMap::new();
    };
    let Ok(local_client) = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_secs(3))
        .build()
    else {
        return HashMap::new();
    };

    let url = format!(
        "{}://127.0.0.1:{}/chat/v4/presences",
        lockfile.protocol, lockfile.port
    );
    let basic_auth = STANDARD.encode(format!("riot:{}", lockfile.password));

    let Ok(resp) = local_client
        .get(&url)
        .header("Authorization", format!("Basic {basic_auth}"))
        .send()
        .await
    else {
        return HashMap::new();
    };

    if !resp.status().is_success() {
        return HashMap::new();
    }

    let Ok(data) = resp.json::<PresencesResponse>().await else {
        return HashMap::new();
    };

    let mut map = HashMap::new();
    for entry in data.presences {
        if entry.product != "valorant" || entry.puuid.is_empty() {
            continue;
        }
        let Some(encoded) = entry.private else {
            continue;
        };
        if let Ok(decoded_bytes) = STANDARD.decode(encoded.trim()) {
            if let Ok(priv_data) = serde_json::from_slice::<ValorantPrivatePresence>(&decoded_bytes)
            {
                if !priv_data.party_id.is_empty() {
                    map.insert(entry.puuid, priv_data.party_id);
                }
            }
        }
    }
    map
}
