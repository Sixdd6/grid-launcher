//! itch.io in the app: Phase 0's stub (`docs/stores-itch-plan.md`).
//!
//! itch.io has no [`super::StoreBackend`] yet, so [`super::StoresService::backend`]
//! answers `None` for it and every store command refuses an `itch` source or
//! game key with [`ITCH_UNAVAILABLE`] ([`refusal`]). The store is not
//! registered on [`super::StoreShared`], so `stores_status` and
//! `stores-changed` leave it out and no screen shows it; [`status`] is the
//! card it will start from: not connected, butler not installed. Phase 3
//! replaces this file with `ItchStore`.

use grid_core::stores::tools::{self, StoreTool};
use grid_core::stores::StoreKind;

use crate::commands::stores::{OwnedState, StoreConnection, StoreStatus, ToolState, ToolStatus};

/// The store id.
#[allow(dead_code)]
pub const SOURCE: &str = "itch";

/// What every store command answers for itch.io until its backend lands.
pub const ITCH_UNAVAILABLE: &str = "itch.io isn't available yet.";

/// The refusal for a store with no backend: itch.io's own words, else
/// `unsupported`.
pub fn refusal(kind: StoreKind, unsupported: &str) -> String {
    match kind {
        StoreKind::Itch => ITCH_UNAVAILABLE.to_string(),
        _ => unsupported.to_string(),
    }
}

/// itch.io's card: not connected, nothing owned, butler not installed.
/// Unused until Phase 3 registers the store.
#[allow(dead_code)]
pub fn status() -> StoreStatus {
    let pin = tools::pin(StoreTool::Butler);
    StoreStatus {
        source: SOURCE.to_string(),
        connection: StoreConnection::NotConnected,
        username: String::new(),
        tool: ToolStatus {
            name: StoreTool::Butler.name().to_string(),
            version: pin.version.to_string(),
            state: ToolState::NotInstalled,
            size_bytes: tools::host_asset(StoreTool::Butler).map_or(0, |asset| asset.size),
            error: String::new(),
            license: pin.license.to_string(),
            source_url: pin.source_url.to_string(),
            done: 0,
            total: 0,
        },
        owned: OwnedState::Idle,
        owned_error: String::new(),
        owned_count: 0,
        installed_count: 0,
        installed_bytes: 0,
        refreshed_at: 0,
        cloud_saves: false,
        install_dir: String::new(),
        in_rail: false,
        last_error: String::new(),
        steam: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn itch_is_refused_in_its_own_words() {
        assert_eq!(
            refusal(StoreKind::Itch, "unsupported"),
            "itch.io isn't available yet."
        );
        assert_eq!(refusal(StoreKind::Gog, "unsupported"), "unsupported");
    }

    #[test]
    fn the_card_is_not_connected() {
        let card = status();
        assert_eq!(card.source, "itch");
        assert_eq!(card.connection, StoreConnection::NotConnected);
        assert_eq!(card.tool.name, "butler");
        assert_eq!(card.tool.state, ToolState::NotInstalled);
        assert_eq!(card.tool.license, "MIT");
        assert!(!card.in_rail);
        assert!(!card.cloud_saves);
    }
}
