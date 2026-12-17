use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tracing::{debug, info, warn};

const CACHE_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
const CATALOG_FILE: &str = "valorant_catalog.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentAsset {
    pub uuid: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierAsset {
    pub tier: u32,
    pub name: String,
    pub color_rgb: [u8; 3],
    #[serde(default)]
    pub small_icon_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AssetCatalog {
    pub agents: HashMap<String, AgentAsset>,
    pub tiers: HashMap<u32, TierAsset>,
    pub maps: HashMap<String, String>,
}

impl AssetCatalog {
    /// Returns a catalog populated with built-in fallback rank names & colors.
    pub fn with_fallbacks() -> Self {
        let mut tiers = HashMap::new();
        for (tier, name, color_rgb) in DEFAULT_TIERS {
            tiers.insert(
                *tier,
                TierAsset {
                    tier: *tier,
                    name: (*name).to_string(),
                    color_rgb: *color_rgb,
                    small_icon_url: None,
                },
            );
        }
        Self {
            agents: HashMap::new(),
            tiers,
            maps: HashMap::new(),
        }
    }

    pub fn agent_name(&self, character_id: &str) -> String {
        if character_id.is_empty() {
            return "En selection...".to_string();
        }
        let key = character_id.to_ascii_lowercase();
        self.agents
            .get(&key)
            .map(|a| a.display_name.clone())
            .unwrap_or_else(|| "Agent inconnu".to_string())
    }

    pub fn tier_info(&self, tier: u32) -> (String, [u8; 3]) {
        if let Some(asset) = self.tiers.get(&tier) {
            return (asset.name.clone(), asset.color_rgb);
        }
        for (t, name, rgb) in DEFAULT_TIERS {
            if *t == tier {
                return ((*name).to_string(), *rgb);
            }
        }
        ("Unranked".to_string(), [140, 145, 155])
    }

    pub fn map_name(&self, map_url: &str) -> String {
        if map_url.is_empty() {
            return "Map inconnue".to_string();
        }
        let key = map_url.to_ascii_lowercase();
        if let Some(name) = self.maps.get(&key) {
            return name.clone();
        }
        map_url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("Map inconnue")
            .to_string()
    }
}

/// Returns the local disk path for a cached competitive tier PNG badge.
pub fn rank_icon_path(tier: u32) -> Option<PathBuf> {
    ProjectDirs::from("com", "newgamer62", "valotrack-rs")
        .map(|dirs| dirs.cache_dir().join("ranks").join(format!("tier_{tier}.png")))
}

/// Loads a cached rank PNG from disk and decodes it to RGBA8 bytes for `egui::ColorImage`.
pub fn load_rank_icon_rgba(tier: u32) -> Option<([usize; 2], Vec<u8>)> {
    let path = rank_icon_path(tier)?;
    let bytes = fs::read(path).ok()?;
    let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?;
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some((size, rgba.into_raw()))
}

/// Loads the catalog from local disk cache if fresh (< 7 days), otherwise fetches from `valorant-api.com`.
/// Also downloads missing rank badge PNGs to disk once.
pub async fn load_or_fetch_catalog() -> AssetCatalog {
    let cache_path = cache_file_path();

    let mut catalog = None;

    if let Some(ref path) = cache_path {
        if is_fresh(path, CACHE_TTL) {
            if let Ok(raw) = fs::read_to_string(path) {
                if let Ok(parsed) = serde_json::from_str::<AssetCatalog>(&raw) {
                    let has_icon_urls = parsed.tiers.values().any(|t| t.small_icon_url.is_some());
                    if !parsed.agents.is_empty() && !parsed.tiers.is_empty() && has_icon_urls {
                        info!("Catalogue valorant-api charge depuis le cache disque");
                        catalog = Some(parsed);
                    }
                }
            }
        }
    }

    let catalog = match catalog {
        Some(c) => c,
        None => match fetch_remote_catalog().await {
            Ok(fetched) => {
                if let Some(ref path) = cache_path {
                    if let Some(parent) = path.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    if let Ok(serialized) = serde_json::to_string_pretty(&fetched) {
                        let _ = fs::write(path, serialized);
                    }
                }
                info!(
                    "Catalogue valorant-api telecharge ({} agents, {} rangs, {} maps)",
                    fetched.agents.len(),
                    fetched.tiers.len(),
                    fetched.maps.len()
                );
                fetched
            }
            Err(err) => {
                warn!("Impossible de rafraichir valorant-api.com ({err}), utilisation du cache/fallback");
                cache_path
                    .as_ref()
                    .and_then(|p| fs::read_to_string(p).ok())
                    .and_then(|raw| serde_json::from_str::<AssetCatalog>(&raw).ok())
                    .unwrap_or_else(AssetCatalog::with_fallbacks)
            }
        },
    };

    ensure_rank_icons_cached(&catalog).await;
    catalog
}

async fn ensure_rank_icons_cached(catalog: &AssetCatalog) {
    let missing: Vec<(u32, String, PathBuf)> = catalog
        .tiers
        .values()
        .filter_map(|t| {
            let url = t.small_icon_url.as_ref()?;
            let path = rank_icon_path(t.tier)?;
            if path.exists() {
                return None;
            }
            Some((t.tier, url.clone(), path))
        })
        .collect();

    if missing.is_empty() {
        return;
    }

    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    else {
        return;
    };

    if let Some((_, _, first_path)) = missing.first() {
        if let Some(parent) = first_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
    }

    let mut handles = Vec::with_capacity(missing.len());
    for (tier, url, path) in missing {
        let client = client.clone();
        handles.push(tokio::spawn(async move {
            match client.get(&url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(bytes) = resp.bytes().await {
                        if let Err(err) = fs::write(&path, &bytes) {
                            debug!("Echec ecriture badge tier {tier}: {err}");
                        }
                    }
                }
                Ok(resp) => debug!("Badge tier {tier} HTTP {}", resp.status()),
                Err(err) => debug!("Echec telechargement badge tier {tier}: {err}"),
            }
        }));
    }

    for handle in handles {
        let _ = handle.await;
    }
    info!("Badges PNG de rangs synchronises dans le cache disque");
}

fn cache_file_path() -> Option<PathBuf> {
    ProjectDirs::from("com", "newgamer62", "valotrack-rs")
        .map(|dirs| dirs.cache_dir().join(CATALOG_FILE))
}

fn is_fresh(path: &Path, ttl: Duration) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age < ttl)
        .unwrap_or(false)
}

#[derive(Deserialize)]
struct ApiResponse<T> {
    data: T,
}

#[derive(Deserialize)]
struct ApiAgent {
    uuid: String,
    #[serde(rename = "displayName")]
    display_name: String,
}

#[derive(Deserialize)]
struct ApiTierEpisode {
    tiers: Vec<ApiTier>,
}

#[derive(Deserialize)]
struct ApiTier {
    tier: u32,
    #[serde(rename = "tierName")]
    tier_name: String,
    color: Option<String>,
    #[serde(rename = "smallIcon")]
    small_icon: Option<String>,
}

#[derive(Deserialize)]
struct ApiMap {
    #[serde(rename = "displayName")]
    display_name: String,
    #[serde(rename = "mapUrl")]
    map_url: Option<String>,
}

async fn fetch_remote_catalog() -> Result<AssetCatalog, reqwest::Error> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;

    let mut catalog = AssetCatalog::with_fallbacks();

    let agents_resp: ApiResponse<Vec<ApiAgent>> = client
        .get("https://valorant-api.com/v1/agents?isPlayableCharacter=true")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    for agent in agents_resp.data {
        let key = agent.uuid.to_ascii_lowercase();
        catalog.agents.insert(
            key.clone(),
            AgentAsset {
                uuid: key,
                display_name: agent.display_name,
            },
        );
    }

    let tiers_resp: ApiResponse<Vec<ApiTierEpisode>> = client
        .get("https://valorant-api.com/v1/competitivetiers")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    if let Some(latest) = tiers_resp.data.last() {
        for tier in &latest.tiers {
            let color_rgb = tier
                .color
                .as_deref()
                .and_then(parse_hex_rgb)
                .unwrap_or_else(|| catalog.tier_info(tier.tier).1);
            catalog.tiers.insert(
                tier.tier,
                TierAsset {
                    tier: tier.tier,
                    name: format_tier_name(&tier.tier_name),
                    color_rgb,
                    small_icon_url: tier.small_icon.clone(),
                },
            );
        }
    }

    let maps_resp: ApiResponse<Vec<ApiMap>> = client
        .get("https://valorant-api.com/v1/maps")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    for map in maps_resp.data {
        if let Some(url) = map.map_url {
            catalog
                .maps
                .insert(url.to_ascii_lowercase(), map.display_name);
        }
    }

    Ok(catalog)
}

fn parse_hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() < 6 {
        return None;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
    Some([r, g, b])
}

fn format_tier_name(raw: &str) -> String {
    raw.split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => {
                    first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

const DEFAULT_TIERS: &[(u32, &str, [u8; 3])] = &[
    (0, "Unranked", [140, 145, 155]),
    (3, "Iron 1", [130, 130, 130]),
    (4, "Iron 2", [130, 130, 130]),
    (5, "Iron 3", [130, 130, 130]),
    (6, "Bronze 1", [164, 118, 72]),
    (7, "Bronze 2", [164, 118, 72]),
    (8, "Bronze 3", [164, 118, 72]),
    (9, "Silver 1", [192, 198, 204]),
    (10, "Silver 2", [192, 198, 204]),
    (11, "Silver 3", [192, 198, 204]),
    (12, "Gold 1", [235, 198, 74]),
    (13, "Gold 2", [235, 198, 74]),
    (14, "Gold 3", [235, 198, 74]),
    (15, "Platinum 1", [77, 196, 206]),
    (16, "Platinum 2", [77, 196, 206]),
    (17, "Platinum 3", [77, 196, 206]),
    (18, "Diamond 1", [190, 118, 240]),
    (19, "Diamond 2", [190, 118, 240]),
    (20, "Diamond 3", [190, 118, 240]),
    (21, "Ascendant 1", [62, 204, 132]),
    (22, "Ascendant 2", [62, 204, 132]),
    (23, "Ascendant 3", [62, 204, 132]),
    (24, "Immortal 1", [224, 72, 102]),
    (25, "Immortal 2", [224, 72, 102]),
    (26, "Immortal 3", [224, 72, 102]),
    (27, "Radiant", [255, 243, 176]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_rgb_and_fallbacks() {
        assert_eq!(parse_hex_rgb("ff8800ff"), Some([255, 136, 0]));
        assert_eq!(parse_hex_rgb("#112233"), Some([17, 34, 51]));
        assert_eq!(parse_hex_rgb("invalid"), None);

        let catalog = AssetCatalog::with_fallbacks();
        assert_eq!(catalog.tier_info(18).0, "Diamond 1");
        assert_eq!(catalog.map_name("/Game/Maps/Ascent/Ascent"), "Ascent");
    }
}
