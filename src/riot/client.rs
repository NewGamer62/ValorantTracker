use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::sync::RwLock;
use tracing::{debug, warn};

use crate::riot::auth::{discover_and_authenticate, RiotAuthError, RiotCredentials};
use crate::riot::types::{
    CoregameMatchResponse, CoregamePlayerResponse, MatchDetailsResponse, MatchHistoryResponse,
    MmrResponse, NameServiceEntry, PregameMatchResponse, PregamePlayerResponse,
};

#[derive(Debug, Error)]
pub enum RiotApiError {
    #[error(transparent)]
    Auth(#[from] RiotAuthError),

    #[error("Erreur reseau Riot API : {0}")]
    Http(#[from] reqwest::Error),

    #[error("Erreur API Riot (HTTP {status}) sur {endpoint}")]
    Status { status: u16, endpoint: String },

    #[error("Rate limit Riot atteint (HTTP 429)")]
    RateLimited,
}

/// Strictly read-only Riot client (GET endpoints + PUT name-service resolution).
/// Automatically refreshes local credentials once on `401 Unauthorized`.
#[derive(Clone)]
pub struct RiotClient {
    http: reqwest::Client,
    creds: Arc<RwLock<RiotCredentials>>,
}

impl RiotClient {
    pub fn new(credentials: RiotCredentials) -> Result<Self, RiotApiError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .build()?;

        Ok(Self {
            http,
            creds: Arc::new(RwLock::new(credentials)),
        })
    }

    pub async fn credentials(&self) -> RiotCredentials {
        self.creds.read().await.clone()
    }

    pub async fn refresh_credentials(&self) -> Result<RiotCredentials, RiotApiError> {
        let fresh = discover_and_authenticate().await?;
        let mut guard = self.creds.write().await;
        *guard = fresh.clone();
        Ok(fresh)
    }

    fn glz_base(creds: &RiotCredentials) -> String {
        format!("https://glz-{}-1.{}.a.pvp.net", creds.region, creds.shard)
    }

    fn pd_base(creds: &RiotCredentials) -> String {
        format!("https://pd.{}.a.pvp.net", creds.shard)
    }

    async fn request_json<T: DeserializeOwned>(
        &self,
        method: Method,
        url: String,
        body: Option<serde_json::Value>,
    ) -> Result<Option<T>, RiotApiError> {
        for attempt in 0..2 {
            let creds = self.credentials().await;
            let mut req = self
                .http
                .request(method.clone(), &url)
                .header("Authorization", format!("Bearer {}", creds.access_token))
                .header("X-Riot-Entitlements-JWT", &creds.entitlements_token)
                .header("X-Riot-ClientPlatform", &creds.client_platform)
                .header("X-Riot-ClientVersion", &creds.client_version);

            if let Some(ref json_body) = body {
                req = req.json(json_body);
            }

            let resp = req.send().await?;
            match resp.status() {
                StatusCode::OK => {
                    let parsed = resp.json::<T>().await?;
                    return Ok(Some(parsed));
                }
                StatusCode::NOT_FOUND => return Ok(None),
                StatusCode::UNAUTHORIZED if attempt == 0 => {
                    warn!("Riot token expire (401), renouvellement via lockfile...");
                    self.refresh_credentials().await?;
                }
                StatusCode::TOO_MANY_REQUESTS => return Err(RiotApiError::RateLimited),
                status => {
                    return Err(RiotApiError::Status {
                        status: status.as_u16(),
                        endpoint: url,
                    });
                }
            }
        }

        Err(RiotApiError::Status {
            status: StatusCode::UNAUTHORIZED.as_u16(),
            endpoint: url,
        })
    }

    pub async fn get_pregame_match_id(&self) -> Result<Option<String>, RiotApiError> {
        let creds = self.credentials().await;
        let url = format!("{}/pregame/v1/players/{}", Self::glz_base(&creds), creds.puuid);
        let res: Option<PregamePlayerResponse> = self.request_json(Method::GET, url, None).await?;
        Ok(res.map(|r| r.match_id))
    }

    pub async fn get_pregame_match(
        &self,
        match_id: &str,
    ) -> Result<Option<PregameMatchResponse>, RiotApiError> {
        let creds = self.credentials().await;
        let url = format!("{}/pregame/v1/matches/{match_id}", Self::glz_base(&creds));
        self.request_json(Method::GET, url, None).await
    }

    pub async fn get_coregame_match_id(&self) -> Result<Option<String>, RiotApiError> {
        let creds = self.credentials().await;
        let url = format!("{}/core-game/v1/players/{}", Self::glz_base(&creds), creds.puuid);
        let res: Option<CoregamePlayerResponse> = self.request_json(Method::GET, url, None).await?;
        Ok(res.map(|r| r.match_id))
    }

    pub async fn get_coregame_match(
        &self,
        match_id: &str,
    ) -> Result<Option<CoregameMatchResponse>, RiotApiError> {
        let creds = self.credentials().await;
        let url = format!("{}/core-game/v1/matches/{match_id}", Self::glz_base(&creds));
        self.request_json(Method::GET, url, None).await
    }

    pub async fn resolve_names(
        &self,
        puuids: &[String],
    ) -> Result<HashMap<String, (String, String)>, RiotApiError> {
        if puuids.is_empty() {
            return Ok(HashMap::new());
        }
        let creds = self.credentials().await;
        let url = format!("{}/name-service/v2/players", Self::pd_base(&creds));
        let body = serde_json::json!(puuids);
        let entries: Vec<NameServiceEntry> = self
            .request_json(Method::PUT, url, Some(body))
            .await?
            .unwrap_or_default();

        debug!("Resolved {} Riot IDs", entries.len());
        Ok(entries
            .into_iter()
            .map(|e| (e.subject, (e.game_name, e.tag_line)))
            .collect())
    }

    pub async fn get_mmr(&self, puuid: &str) -> Result<Option<MmrResponse>, RiotApiError> {
        let creds = self.credentials().await;
        let url = format!("{}/mmr/v1/players/{puuid}", Self::pd_base(&creds));
        self.request_json(Method::GET, url, None).await
    }

    pub async fn get_recent_match_history(
        &self,
        puuid: &str,
        count: usize,
    ) -> Result<Option<MatchHistoryResponse>, RiotApiError> {
        let creds = self.credentials().await;
        let url = format!(
            "{}/match-history/v1/history/{puuid}?queue=competitive&startIndex=0&endIndex={count}",
            Self::pd_base(&creds)
        );
        self.request_json(Method::GET, url, None).await
    }

    pub async fn get_match_details(
        &self,
        match_id: &str,
    ) -> Result<Option<MatchDetailsResponse>, RiotApiError> {
        let creds = self.credentials().await;
        let url = format!(
            "{}/match-details/v1/matches/{match_id}",
            Self::pd_base(&creds)
        );
        self.request_json(Method::GET, url, None).await
    }
}
