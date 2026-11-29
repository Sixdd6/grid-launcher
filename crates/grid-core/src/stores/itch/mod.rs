//! itch.io. See `docs/stores-itch-plan.md` ("User decisions", "Contracts"
//! and "Spike results").
//!
//! - The public OAuth client values ([`ITCH_CLIENT_ID`], the redirect
//!   URIs, [`ITCH_SCOPES`]) and the sign-in ([`auth`]).
//! - The butlerd client ([`butlerd`]) and its payloads ([`types`]).
//! - The library ([`list`]).
//! - Installs, updates and uninstalls ([`install`]), the update check
//!   ([`update`]), Windows setup programs ([`installer`]), what GRID
//!   launches ([`launch`]), the row ([`row`]) and its `store_meta`
//!   ([`meta`]).
//! - Re-linking rows to butler's caves after butler lost its database
//!   ([`relink`]).
//!
//! butler is the managed tool ([`super::tools::StoreTool::Butler`]).
//!
//! Secrets: butler keeps the itch credential in its own `butler.db` under
//! `<data_dir>/stores/butler/`; GRID never holds the OAuth token, and
//! nothing here is a secret. The client id is public.

pub mod auth;
pub mod butlerd;
pub mod install;
pub mod installer;
pub mod launch;
pub mod list;
pub mod meta;
pub mod relink;
pub mod row;
pub mod types;
pub mod update;

pub use meta::{ItchLaunchTarget, ItchMeta};

/// GRID's OAuth application on itch.io (public; PKCE, no client secret).
pub const ITCH_CLIENT_ID: &str = "5c627be71bdcab532d6ff92fe96b98b9";

/// The loopback redirect registered for [`ITCH_CLIENT_ID`].
pub const ITCH_REDIRECT_URI: &str = "http://127.0.0.1:41275/itch/callback";

/// The out-of-band redirect: itch shows the code and the user pastes it
/// (when the loopback port is busy or the browser step fails).
pub const ITCH_OOB_REDIRECT_URI: &str = "urn:ietf:wg:oauth:2.0:oob";

/// The OAuth scopes GRID asks for, space-separated.
pub const ITCH_SCOPES: &str = "profile:me profile:owned";

/// The folder under the library that itch.io games go to by default
/// (`<library>/itch.io`), as `GOG`, `Epic Games` and `Amazon Games` are for
/// the other stores.
pub const ITCH_FOLDER: &str = "itch.io";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oauth_values_are_the_registered_ones() {
        assert_eq!(ITCH_CLIENT_ID.len(), 32);
        assert!(ITCH_REDIRECT_URI.starts_with("http://127.0.0.1:41275/"));
        assert_eq!(ITCH_OOB_REDIRECT_URI, "urn:ietf:wg:oauth:2.0:oob");
        assert_eq!(ITCH_SCOPES, "profile:me profile:owned");
    }
}
