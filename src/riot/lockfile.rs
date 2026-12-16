use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Parsed contents of Riot Client's local `lockfile`.
/// Format: `name:pid:port:password:protocol`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockfileData {
    pub name: String,
    pub pid: u32,
    pub port: u16,
    pub password: String,
    pub protocol: String,
}

/// Metadata extracted from Valorant's `ShooterGame.log`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogClientInfo {
    pub region: String,
    pub shard: String,
    pub client_version: String,
}

#[derive(Debug, Error)]
pub enum LocalDiscoveryError {
    #[error("Riot Client lockfile introuvable ({0})")]
    LockfileNotFound(PathBuf),

    #[error("Impossible de lire le fichier local {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Format de lockfile invalide : {0}")]
    InvalidLockfile(String),

    #[error("Journal Valorant introuvable ({0})")]
    ShooterLogNotFound(PathBuf),

    #[error("Impossible d'extraire {0} depuis ShooterGame.log")]
    MissingLogField(&'static str),

    #[error("Variable d'environnement LOCALAPPDATA indisponible")]
    MissingLocalAppData,
}

/// Returns the default Windows path to the Riot Client lockfile.
pub fn default_lockfile_path() -> Result<PathBuf, LocalDiscoveryError> {
    let local_app_data =
        std::env::var_os("LOCALAPPDATA").ok_or(LocalDiscoveryError::MissingLocalAppData)?;
    Ok(PathBuf::from(local_app_data)
        .join("Riot Games")
        .join("Riot Client")
        .join("Config")
        .join("lockfile"))
}

/// Returns the default Windows path to Valorant's `ShooterGame.log`.
pub fn default_shooter_log_path() -> Result<PathBuf, LocalDiscoveryError> {
    let local_app_data =
        std::env::var_os("LOCALAPPDATA").ok_or(LocalDiscoveryError::MissingLocalAppData)?;
    Ok(PathBuf::from(local_app_data)
        .join("VALORANT")
        .join("Saved")
        .join("Logs")
        .join("ShooterGame.log"))
}

/// Reads and parses the Riot Client `lockfile` from disk.
pub fn read_lockfile(path: &Path) -> Result<LockfileData, LocalDiscoveryError> {
    if !path.exists() {
        return Err(LocalDiscoveryError::LockfileNotFound(path.to_path_buf()));
    }
    let content = fs::read_to_string(path).map_err(|source| LocalDiscoveryError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    parse_lockfile(&content)
}

/// Parses raw `lockfile` text (`name:pid:port:password:protocol`).
pub fn parse_lockfile(content: &str) -> Result<LockfileData, LocalDiscoveryError> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(LocalDiscoveryError::InvalidLockfile(
            "fichier vide".to_string(),
        ));
    }

    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() != 5 {
        return Err(LocalDiscoveryError::InvalidLockfile(format!(
            "5 champs attendus, {} recus",
            parts.len()
        )));
    }

    let name = parts[0].trim();
    let pid_str = parts[1].trim();
    let port_str = parts[2].trim();
    let password = parts[3].trim();
    let protocol = parts[4].trim();

    if name.is_empty() || password.is_empty() || protocol.is_empty() {
        return Err(LocalDiscoveryError::InvalidLockfile(
            "champ obligatoire vide".to_string(),
        ));
    }

    let pid = pid_str
        .parse::<u32>()
        .map_err(|_| LocalDiscoveryError::InvalidLockfile(format!("PID invalide: {pid_str}")))?;
    let port = port_str.parse::<u16>().map_err(|_| {
        LocalDiscoveryError::InvalidLockfile(format!("port invalide: {port_str}"))
    })?;

    if port == 0 {
        return Err(LocalDiscoveryError::InvalidLockfile(
            "port nul interdit".to_string(),
        ));
    }

    Ok(LockfileData {
        name: name.to_string(),
        pid,
        port,
        password: password.to_string(),
        protocol: protocol.to_string(),
    })
}

/// Reads and parses `ShooterGame.log` to extract shard, region, and `CI server version`.
pub fn read_shooter_log(path: &Path) -> Result<LogClientInfo, LocalDiscoveryError> {
    if !path.exists() {
        return Err(LocalDiscoveryError::ShooterLogNotFound(path.to_path_buf()));
    }
    let content = fs::read_to_string(path).map_err(|source| LocalDiscoveryError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    parse_shooter_log(&content)
}

/// Parses `ShooterGame.log` content without regex overhead.
///
/// Looks for:
/// - `https://glz-{region}-1.{shard}.a.pvp.net`
/// - `CI server version: release-...`
pub fn parse_shooter_log(content: &str) -> Result<LogClientInfo, LocalDiscoveryError> {
    let mut region_shard: Option<(String, String)> = None;
    let mut client_version: Option<String> = None;

    for line in content.lines() {
        if let Some((region, shard)) = extract_glz_region_shard(line) {
            region_shard = Some((region, shard));
        }
        if let Some(version) = extract_client_version(line) {
            client_version = Some(version);
        }
    }

    let (region, shard) =
        region_shard.ok_or(LocalDiscoveryError::MissingLogField("region/shard GLZ"))?;
    let client_version =
        client_version.ok_or(LocalDiscoveryError::MissingLogField("CI server version"))?;

    Ok(LogClientInfo {
        region,
        shard,
        client_version,
    })
}

fn extract_glz_region_shard(line: &str) -> Option<(String, String)> {
    const PREFIX: &str = "https://glz-";
    const SUFFIX: &str = ".a.pvp.net";

    let start = line.find(PREFIX)? + PREFIX.len();
    let rest = &line[start..];
    let end = rest.find(SUFFIX)?;
    let host_segment = &rest[..end];

    // Expected segment format: "{region}-1.{shard}" (e.g., "eu-1.eu", "latam-1.na")
    let (region_with_idx, shard) = host_segment.split_once('.')?;
    let region = region_with_idx
        .strip_suffix("-1")
        .unwrap_or(region_with_idx)
        .trim();
    let shard = shard.trim();

    if region.is_empty()
        || shard.is_empty()
        || !region.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        || !shard.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return None;
    }

    Some((region.to_ascii_lowercase(), shard.to_ascii_lowercase()))
}

fn extract_client_version(line: &str) -> Option<String> {
    const MARKER: &str = "CI server version:";
    let start = line.find(MARKER)? + MARKER.len();
    let raw = line[start..].trim();
    let token = raw.split_whitespace().next()?;
    let cleaned = token.trim_matches(|c: char| c == ',' || c == ';' || c == '"' || c == '\'');

    if cleaned.is_empty() {
        return None;
    }

    // Riot expects `release-XX.XX-shipping-YY-ZZZZZZZ`.
    // Some log lines omit `-shipping-` (e.g., `release-09.10-12-2984567`), so normalize if needed.
    Some(normalize_client_version(cleaned))
}

fn normalize_client_version(version: &str) -> String {
    if version.contains("-shipping-") {
        return version.to_string();
    }
    let parts: Vec<&str> = version.split('-').collect();
    if parts.len() == 4 && parts[0] == "release" {
        return format!("{}-{}-shipping-{}-{}", parts[0], parts[1], parts[2], parts[3]);
    }
    version.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_lockfile() {
        let raw = "Riot Client:12345:54321:sample_password_token:https\r\n";
        let parsed = parse_lockfile(raw).expect("lockfile should parse");
        assert_eq!(
            parsed,
            LockfileData {
                name: "Riot Client".to_string(),
                pid: 12345,
                port: 54321,
                password: "sample_password_token".to_string(),
                protocol: "https".to_string(),
            }
        );
    }

    #[test]
    fn rejects_empty_and_corrupted_lockfiles() {
        assert!(parse_lockfile("").is_err());
        assert!(parse_lockfile("only:three:fields").is_err());
        assert!(parse_lockfile("Riot Client:not_a_pid:54321:pass:https").is_err());
        assert!(parse_lockfile("Riot Client:1234:0:pass:https").is_err());
        assert!(parse_lockfile("Riot Client:1234:54321::https").is_err());
    }

    #[test]
    fn extracts_eu_region_shard_and_normalized_version() {
        let log = r#"
[2026.12.16-18.00.01:100][  0]LogShooter: Display: CI server version: release-09.10-12-2984567
[2026.12.16-18.00.02:250][  1]LogPlatformCommon: Requesting https://glz-eu-1.eu.a.pvp.net/session/v1/sessions/00000000-0000-0000-0000-000000000000
"#;
        let info = parse_shooter_log(log).expect("log should parse");
        assert_eq!(info.region, "eu");
        assert_eq!(info.shard, "eu");
        assert_eq!(info.client_version, "release-09.10-shipping-12-2984567");
    }

    #[test]
    fn extracts_latam_region_with_na_shard_and_preserves_shipping_version() {
        let log = r#"
[2026.12.16-18.00.01:100][  0]LogShooter: Display: CI server version: release-10.02-shipping-08-3100123
[2026.12.16-18.00.02:250][  1]LogPlatformCommon: Requesting https://glz-latam-1.na.a.pvp.net/pregame/v1/players/11111111-1111-1111-1111-111111111111
"#;
        let info = parse_shooter_log(log).expect("log should parse");
        assert_eq!(info.region, "latam");
        assert_eq!(info.shard, "na");
        assert_eq!(info.client_version, "release-10.02-shipping-08-3100123");
    }

    #[test]
    fn errors_when_log_missing_required_fields() {
        assert!(matches!(
            parse_shooter_log("CI server version: release-10.02-shipping-08-3100123"),
            Err(LocalDiscoveryError::MissingLogField("region/shard GLZ"))
        ));
        assert!(matches!(
            parse_shooter_log("https://glz-eu-1.eu.a.pvp.net/core-game/v1/players/test"),
            Err(LocalDiscoveryError::MissingLogField("CI server version"))
        ));
    }
}
