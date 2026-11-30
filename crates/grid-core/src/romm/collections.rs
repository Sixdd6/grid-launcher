//! RomM collections for the Library's RomM group: the signed-in user's
//! handmade (`GET /api/collections`) and smart (`GET /api/collections/smart`)
//! collections, plus other users' public ones. Virtual collections
//! (`/api/collections/virtual`, RomM's auto-built genre/franchise/… groups)
//! are never requested or shown.
//!
//! RomM's two list endpoints already answer "the caller's collections and
//! other users' public collections" (openapi.json). GRID still keeps a
//! collection only when it is the caller's own (`user_id` equals
//! `/api/users/me`'s `id`) or `is_public`, and never one marked
//! `is_virtual`, so a server that sends more never leaks it into the rail.
//!
//! A collection's games come from `/api/roms` with `collection_id` or
//! `smart_collection_id`, paged and mapped exactly like a platform's games
//! (`RommClient::collection_games`), so the UI merges installed state the
//! same way it does for a platform view.

use super::{RommClient, RommError, UserInfo};
use serde::{Deserialize, Serialize};

/// At most this many covers per collection: a 2×2 mosaic.
pub const MAX_COVERS: usize = 4;

/// Which list a collection came from. Ids are unique per kind only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CollectionKind {
    Handmade,
    Smart,
}

/// One collection as the UI shows it (`romm_collections`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RommCollection {
    pub id: i64,
    pub kind: CollectionKind,
    pub name: String,
    /// `""` when the server has none.
    pub description: String,
    pub rom_count: i64,
    /// The owner's username (`owner_username`).
    pub owner: String,
    pub is_public: bool,
    /// RomM's Favourites collection (handmade only).
    pub is_favorite: bool,
    /// A smart collection's rule summary (`filter_summary`); `""` otherwise.
    pub filter_summary: String,
    /// Up to [`MAX_COVERS`] absolute cover URLs on the server's own host,
    /// resolved and host-filtered like a game's screenshots. The UI loads
    /// each through `ensure_image`, which fetches with the session's
    /// Authorization header and caches; no URL ever carries a credential.
    pub covers: Vec<String>,
}

/// `romm_collections`'s answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RommCollections {
    /// `"ok"` or `"not_connected"` (no live client; both lists empty).
    pub state: &'static str,
    /// The signed-in user's collections: Favourites first, then by name.
    pub own: Vec<RommCollection>,
    /// Other users' public collections, by name.
    pub public: Vec<RommCollection>,
}

impl RommCollections {
    pub fn not_connected() -> Self {
        Self {
            state: "not_connected",
            own: Vec::new(),
            public: Vec::new(),
        }
    }
}

/// Wire shape shared by `CollectionSchema` and `SmartCollectionSchema`.
/// Lenient: every field but `id` may be absent or null.
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct RawCollection {
    pub id: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub description: String,
    #[serde(default, deserialize_with = "null_default")]
    pub rom_count: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub user_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub owner_username: String,
    #[serde(default, deserialize_with = "null_default")]
    pub is_public: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub is_favorite: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub is_virtual: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub filter_summary: String,
    /// A custom cover the owner set; wins over the games' covers.
    #[serde(default)]
    pub path_cover_small: Option<String>,
    #[serde(default)]
    pub path_cover_large: Option<String>,
    /// The first games' covers, RomM's own mosaic source.
    #[serde(default, deserialize_with = "null_default")]
    pub path_covers_small: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub path_covers_large: Vec<String>,
}

fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// A collection's covers: the custom cover alone when it has one, else up to
/// [`MAX_COVERS`] of its games' covers (small, the large one where a small
/// is missing). Each is resolved and host-filtered by `resolver`; an empty
/// result (off-host) is dropped.
pub(crate) fn covers_of(raw: &RawCollection, resolver: &dyn Fn(&str) -> String) -> Vec<String> {
    let custom = raw
        .path_cover_small
        .as_deref()
        .filter(|p| !p.trim().is_empty())
        .or(raw
            .path_cover_large
            .as_deref()
            .filter(|p| !p.trim().is_empty()))
        .map(resolver)
        .filter(|u| !u.is_empty());
    if let Some(url) = custom {
        return vec![url];
    }
    let n = raw.path_covers_small.len().max(raw.path_covers_large.len());
    let mut out = Vec::new();
    for i in 0..n {
        let small = raw
            .path_covers_small
            .get(i)
            .filter(|p| !p.trim().is_empty());
        let large = raw
            .path_covers_large
            .get(i)
            .filter(|p| !p.trim().is_empty());
        let Some(path) = small.or(large) else {
            continue;
        };
        let url = resolver(path);
        if !url.is_empty() && !out.contains(&url) {
            out.push(url);
        }
        if out.len() == MAX_COVERS {
            break;
        }
    }
    out
}

fn to_collection(
    raw: &RawCollection,
    kind: CollectionKind,
    resolver: &dyn Fn(&str) -> String,
) -> RommCollection {
    RommCollection {
        id: raw.id,
        kind,
        name: raw.name.clone(),
        description: raw.description.clone(),
        rom_count: raw.rom_count.max(0),
        owner: raw.owner_username.clone(),
        is_public: raw.is_public,
        // Only a handmade collection can be Favourites.
        is_favorite: kind == CollectionKind::Handmade && raw.is_favorite,
        filter_summary: if kind == CollectionKind::Smart {
            raw.filter_summary.clone()
        } else {
            String::new()
        },
        covers: covers_of(raw, resolver),
    }
}

fn by_name(a: &RommCollection, b: &RommCollection) -> std::cmp::Ordering {
    a.name
        .to_lowercase()
        .cmp(&b.name.to_lowercase())
        .then_with(|| a.name.cmp(&b.name))
        .then_with(|| (a.kind == CollectionKind::Smart).cmp(&(b.kind == CollectionKind::Smart)))
        .then_with(|| a.id.cmp(&b.id))
}

/// The pure rule behind `romm_collections`: keeps the caller's own
/// collections (`user_id == me_id`) and others' public ones, drops anything
/// virtual, and orders each group (own: Favourites first, then by name;
/// public: by name; names compare without case).
pub(crate) fn build_collections(
    handmade: &[RawCollection],
    smart: &[RawCollection],
    me_id: i64,
    resolver: &dyn Fn(&str) -> String,
) -> RommCollections {
    let mut own = Vec::new();
    let mut public = Vec::new();
    let tagged = handmade
        .iter()
        .map(|r| (r, CollectionKind::Handmade))
        .chain(smart.iter().map(|r| (r, CollectionKind::Smart)));
    for (raw, kind) in tagged {
        if raw.is_virtual {
            continue;
        }
        if raw.user_id == me_id {
            own.push(to_collection(raw, kind, resolver));
        } else if raw.is_public {
            public.push(to_collection(raw, kind, resolver));
        }
    }
    own.sort_by(|a, b| {
        b.is_favorite
            .cmp(&a.is_favorite)
            .then_with(|| by_name(a, b))
    });
    public.sort_by(by_name);
    RommCollections {
        state: "ok",
        own,
        public,
    }
}

/// The `/api/roms` filter parameter for a collection's games.
pub(crate) fn games_filter(kind: CollectionKind, id: i64) -> super::RomsFilter {
    match kind {
        CollectionKind::Handmade => ("collection_id", id.to_string()),
        CollectionKind::Smart => ("smart_collection_id", id.to_string()),
    }
}

impl RommClient {
    /// The caller's collections and others' public ones, filtered and
    /// ordered by [`build_collections`]. Asks `/api/users/me` for the
    /// caller's id alongside the two lists. A server without smart
    /// collections (404 on `/api/collections/smart`) gives no smart ones.
    pub async fn collections(&self) -> Result<RommCollections, RommError> {
        let (me, handmade, smart) = tokio::try_join!(
            self.get_json::<UserInfo>("/api/users/me", &[]),
            self.get_json::<Vec<RawCollection>>("/api/collections", &[]),
            async {
                match self
                    .get_json::<Vec<RawCollection>>("/api/collections/smart", &[])
                    .await
                {
                    Err(RommError::Http { status: 404, .. }) => Ok(Vec::new()),
                    other => other,
                }
            },
        )?;
        let resolver = crate::images::urls::server_resolver(&self.base);
        Ok(build_collections(&handmade, &smart, me.id, &resolver))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const BASE: &str = "https://romm.example.test";

    fn resolver() -> impl Fn(&str) -> String {
        crate::images::urls::server_resolver(BASE)
    }

    fn raw(v: serde_json::Value) -> RawCollection {
        serde_json::from_value(v).unwrap()
    }

    fn names(list: &[RommCollection]) -> Vec<&str> {
        list.iter().map(|c| c.name.as_str()).collect()
    }

    #[test]
    fn own_and_public_are_kept_others_private_and_virtual_are_dropped() {
        let handmade = vec![
            raw(json!({"id": 1, "name": "Mine", "user_id": 1, "is_public": false})),
            raw(json!({"id": 2, "name": "Theirs public", "user_id": 2, "is_public": true})),
            raw(json!({"id": 3, "name": "Theirs private", "user_id": 2, "is_public": false})),
            raw(json!({"id": 4, "name": "Virtual", "user_id": 1, "is_virtual": true})),
            raw(
                json!({"id": 5, "name": "Virtual public", "user_id": 2, "is_public": true, "is_virtual": true}),
            ),
        ];
        let out = build_collections(&handmade, &[], 1, &resolver());
        assert_eq!(out.state, "ok");
        assert_eq!(names(&out.own), ["Mine"]);
        assert_eq!(names(&out.public), ["Theirs public"]);
    }

    #[test]
    fn own_public_collection_stays_in_own() {
        let handmade = vec![raw(
            json!({"id": 1, "name": "Shared", "user_id": 7, "is_public": true}),
        )];
        let out = build_collections(&handmade, &[], 7, &resolver());
        assert_eq!(names(&out.own), ["Shared"]);
        assert!(out.public.is_empty());
        assert!(out.own[0].is_public);
    }

    #[test]
    fn favourites_first_then_alphabetical_ignoring_case_across_kinds() {
        let handmade = vec![
            raw(json!({"id": 1, "name": "zelda run", "user_id": 1})),
            raw(json!({"id": 2, "name": "Favourites", "user_id": 1, "is_favorite": true})),
            raw(json!({"id": 3, "name": "Beat em ups", "user_id": 1})),
            raw(json!({"id": 9, "name": "Weekend", "user_id": 2, "is_public": true})),
            raw(json!({"id": 8, "name": "arcade picks", "user_id": 3, "is_public": true})),
        ];
        let smart = vec![
            raw(
                json!({"id": 1, "name": "Mario", "user_id": 1, "filter_summary": "Franchise: Mario"}),
            ),
            raw(json!({"id": 2, "name": "RPGs", "user_id": 2, "is_public": true})),
        ];
        let out = build_collections(&handmade, &smart, 1, &resolver());
        assert_eq!(
            names(&out.own),
            ["Favourites", "Beat em ups", "Mario", "zelda run"]
        );
        assert_eq!(names(&out.public), ["arcade picks", "RPGs", "Weekend"]);
    }

    #[test]
    fn smart_and_handmade_carry_their_kind_and_fields() {
        let handmade = vec![raw(json!({
            "id": 4, "name": "Favourites", "description": "Best", "rom_count": 3,
            "user_id": 1, "owner_username": "me", "is_favorite": true,
            "filter_summary": "ignored"
        }))];
        let smart = vec![raw(json!({
            "id": 4, "name": "Short games", "description": null, "rom_count": 12,
            "user_id": 1, "owner_username": "me", "is_favorite": true,
            "filter_summary": "HLTB under 5h", "filter_criteria": {"x": 1}
        }))];
        let out = build_collections(&handmade, &smart, 1, &resolver());
        let fav = &out.own[0];
        assert_eq!(fav.kind, CollectionKind::Handmade);
        assert_eq!((fav.id, fav.rom_count, fav.is_favorite), (4, 3, true));
        assert_eq!(
            (fav.description.as_str(), fav.owner.as_str()),
            ("Best", "me")
        );
        assert_eq!(fav.filter_summary, "");
        let smart = &out.own[1];
        assert_eq!(smart.kind, CollectionKind::Smart);
        assert_eq!(smart.id, 4);
        assert!(
            !smart.is_favorite,
            "only a handmade collection is Favourites"
        );
        assert_eq!(smart.description, "");
        assert_eq!(smart.filter_summary, "HLTB under 5h");
    }

    #[test]
    fn kind_serializes_lowercase() {
        assert_eq!(
            serde_json::to_value(CollectionKind::Handmade).unwrap(),
            json!("handmade")
        );
        assert_eq!(
            serde_json::to_value(CollectionKind::Smart).unwrap(),
            json!("smart")
        );
    }

    #[test]
    fn covers_use_up_to_four_game_covers_resolved_on_the_server_host() {
        let c = raw(json!({
            "id": 1, "path_cover_small": null,
            "path_covers_small": [
                "/assets/romm/resources/roms/1/101/cover/small.png",
                "",
                "https://elsewhere.example/cover.png",
                "/assets/romm/resources/roms/1/103/cover/small.png",
                "/assets/romm/resources/roms/1/104/cover/small.png",
                "/assets/romm/resources/roms/1/105/cover/small.png",
                "/assets/romm/resources/roms/1/106/cover/small.png"
            ],
            "path_covers_large": [
                "/a/1.png",
                "/assets/romm/resources/roms/1/102/cover/big.png"
            ]
        }));
        assert_eq!(
            covers_of(&c, &resolver()),
            [
                format!("{BASE}/assets/romm/resources/roms/1/101/cover/small.png"),
                format!("{BASE}/assets/romm/resources/roms/1/102/cover/big.png"),
                format!("{BASE}/assets/romm/resources/roms/1/103/cover/small.png"),
                format!("{BASE}/assets/romm/resources/roms/1/104/cover/small.png"),
            ]
        );
    }

    #[test]
    fn a_custom_cover_wins_alone() {
        let c = raw(json!({
            "id": 1,
            "path_cover_small": "/assets/romm/resources/collections/1/cover/small.png",
            "path_covers_small": ["/assets/romm/resources/roms/1/101/cover/small.png"]
        }));
        assert_eq!(
            covers_of(&c, &resolver()),
            [format!(
                "{BASE}/assets/romm/resources/collections/1/cover/small.png"
            )]
        );
    }

    #[test]
    fn missing_cover_fields_give_no_covers() {
        let c = raw(json!({"id": 1, "path_covers_small": null}));
        assert!(covers_of(&c, &resolver()).is_empty());
    }

    #[test]
    fn games_filter_names_the_right_parameter() {
        assert_eq!(
            games_filter(CollectionKind::Handmade, 5),
            ("collection_id", "5".to_string())
        );
        assert_eq!(
            games_filter(CollectionKind::Smart, 6),
            ("smart_collection_id", "6".to_string())
        );
    }

    #[test]
    fn a_collection_page_query_matches_a_platform_page_but_for_the_filter() {
        let q = super::super::games_page_query(
            &games_filter(CollectionKind::Smart, 6),
            200,
            false,
            false,
        );
        let pairs: Vec<(&str, &str)> = q.iter().map(|(k, v)| (*k, v.as_str())).collect();
        assert_eq!(
            pairs,
            [
                ("smart_collection_id", "6"),
                ("limit", "200"),
                ("offset", "200"),
                ("with_char_index", "false"),
                ("with_filter_values", "false"),
                ("with_rom_id_index", "false"),
                ("with_total", "false"),
            ]
        );
        let platform =
            super::super::games_page_query(&super::super::platform_filter(7), 0, true, true);
        assert_eq!(platform[0], ("platform_ids", "7".to_string()));
        assert_eq!(
            platform.last().unwrap(),
            &("with_files", "true".to_string())
        );
    }
}
