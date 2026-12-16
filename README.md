# ValorantTracker (`valotrack-rs`)

![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)
![Platform](https://img.shields.io/badge/Platform-Windows-0078D6?logo=windows)
![UI](https://img.shields.io/badge/UI-egui%20%2F%20eframe-blue)
![License](https://img.shields.io/badge/License-MIT-green)

Tracker Valorant live **100 % Rust natif**, ultra-léger (**20 à 50 Mo de RAM**, **< 1 % CPU**), conçu pour remplacer le couple Overwolf + Valorant Tracker (~1,4 Go de RAM, processus Chromium multiples et hook GPU).

## Fonctionnalités (V1)

- **Détection automatique d'état** : `Offline` -> `Menu` -> `Pregame (Agent Select)` -> `Ingame`.
- **Stats live des 10 joueurs** : Agent, Riot ID (respect du mode Incognito), Rang actuel + RR, Peak Rank historique, K/D, HS % et Winrate récents.
- **Mode hybride** :
  - **Overlay compact** : fenêtre transparente sans bordure, toujours au premier plan et click-through (`WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT`), affichée/masquée via `Alt+V` (nécessite le mode *Plein écran fenêtré* dans Valorant).
  - **Dashboard** : fenêtre classique détaillée (statut Riot Client, tableau complet alliés/ennemis, rafraîchissement manuel, réglages d'opacité et nombre de matchs analysés).
- **Cache local** : mise en cache disque des assets `valorant-api.com` (agents, rangs, maps) et cache mémoire par `PUUID` pour limiter les appels réseau.

## Architecture

```mermaid
flowchart LR
    LF["Riot lockfile + ShooterGame.log"] --> AUTH["riot::auth (Local HTTPS 127.0.0.1)"]
    AUTH -->|"AccessToken + Entitlement"| API["riot::client (GLZ + PD endpoints)"]
    VAPI["valorant-api.com (Cache disque)"] --> CACHE["assets::cache"]
    API --> STATS["domain::stats (K/D, HS%, WR, Peak)"]
    CACHE --> STATS
    STATS -->|"tokio::sync::watch"| UI["ui::app (eframe / egui)"]
    HK["global-hotkey (Alt+V)"] --> UI
    UI --> OV["Mode Overlay (Win32 Topmost + Click-Through)"]
    UI --> DB["Mode Dashboard"]
```

## Stack technique

- **Langage** : Rust (édition 2021)
- **Interface native** : `eframe` + `egui` + `egui_extras` (zéro WebView, zéro Chromium)
- **Réseau & Async** : `tokio`, `reqwest` (`rustls-tls`)
- **Intégration Windows** : `windows` (`WS_EX_TRANSPARENT` click-through), `global-hotkey`
- **Observabilité** : `tracing`, `tracing-subscriber`

## Démarrage rapide

### Prérequis

- Windows 10 / 11
- Toolchain Rust (`rustup`, `cargo`)
- Valorant configuré en **Plein écran fenêtré** pour le mode Overlay

### Compilation & lancement

```powershell
git clone https://github.com/NewGamer62/ValorantTracker.git
cd ValorantTracker
cargo run --release
```

### Tests & qualité

```powershell
cargo test
cargo clippy -- -D warnings
```

## Sécurité & Conformité Riot / Vanguard

- **Zéro injection** : aucune DLL injectée, aucune lecture de la mémoire de `VALORANT-Win64-Shipping.exe`, aucun hook DirectX.
- **Lecture seule stricte** : utilisation exclusive du `lockfile` local du Riot Client et des endpoints de lecture (`GET` + `PUT` uniquement pour la résolution de noms `name-service`). Aucune automatisation (pas d'instalock, pas d'auto-dodge).
- *ValorantTracker n'est pas affilié à ni approuvé par Riot Games. Riot Games et VALORANT sont des marques déposées de Riot Games, Inc.*

## Licence

Distribué sous licence [MIT](LICENSE).
