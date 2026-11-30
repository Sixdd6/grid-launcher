//! The user's GOG tags and hidden games, from embed's
//! `account/getFilteredProducts` (the list GOG's own library page reads).
//! Read-only: GRID never changes a tag or a hidden flag.
//!
//! `GET <embed>/account/getFilteredProducts?mediaType=1&sortBy=title&page=N`
//! with the Galaxy bearer and `X-Requested-With: XMLHttpRequest`. Each page
//! has `totalPages` (0 when the library is empty), the full `tags` list
//! (`{id, name, productCount}`, ids and counts as strings), `products`
//! (`{id, title, tags: [tag id], isHidden, …}`) and `hasHiddenProducts`.
//! The default `hiddenFlag=0` leaves hidden games out; `hiddenFlag=1`
//! returns only them, so GRID asks a second time when `hasHiddenProducts`.
//!
//! A body that isn't JSON (embed answering with a page) is
//! [`GogTagsError::Unreadable`]; a 401 is [`GogTagsError::LoginExpired`].
//! Bodies are never logged; errors are GRID's words.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use super::api;
use super::GogEndpoints;
use crate::stores::StoreError;
use secrecy::SecretString;

/// A guard against a server that never stops paging.
const MAX_PAGES: u32 = 200;

/// Why the tags couldn't be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GogTagsError {
    NotSignedIn,
    LoginExpired,
    Network,
    /// GOG answered with something that isn't the list (a page, not JSON).
    Unreadable,
}

impl From<StoreError> for GogTagsError {
    fn from(error: StoreError) -> GogTagsError {
        match error {
            StoreError::NotSignedIn => GogTagsError::NotSignedIn,
            StoreError::LoginExpired => GogTagsError::LoginExpired,
            _ => GogTagsError::Network,
        }
    }
}

/// One tag the user made on GOG.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GogTag {
    pub id: String,
    pub name: String,
}

/// One product of the list: its tags and whether it is hidden.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GogTaggedProduct {
    pub id: String,
    pub tags: Vec<String>,
    pub hidden: bool,
}

/// Everything the tag list says, in GOG's title order (visible products,
/// then hidden ones). Product metadata only: cached on disk as is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GogTagList {
    pub tags: Vec<GogTag>,
    pub products: Vec<GogTaggedProduct>,
}

/// What kind of collection it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GogCollectionKind {
    Tag,
    Hidden,
}

/// One collection matched to GRID's games.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GogCollection {
    pub id: String,
    pub name: String,
    pub kind: GogCollectionKind,
    /// GRID's product ids in it, GOG's title order.
    pub ids: Vec<String>,
    /// Tagged products GRID doesn't list here: hidden games and products
    /// that aren't in GRID's GOG library. Always 0 for Hidden.
    pub not_shown: u32,
}

/// The tags A–Z then Hidden, and the hidden games GRID has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GogCollections {
    pub collections: Vec<GogCollection>,
    pub hidden: Vec<String>,
}

/// The hidden collection's id (no GOG tag id is a word).
pub const HIDDEN_ID: &str = "hidden";

fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// One page: its tags, its products, `totalPages` and `hasHiddenProducts`.
/// `None` when the value isn't a product list.
pub fn parse_page(value: &Value) -> Option<(Vec<GogTag>, Vec<GogTaggedProduct>, u32, bool)> {
    let obj = value.as_object()?;
    let products = obj.get("products")?.as_array()?;
    let tags = obj
        .get("tags")
        .and_then(Value::as_array)
        .map(|tags| {
            tags.iter()
                .filter_map(|tag| {
                    let id = text(tag.get("id"));
                    (!id.is_empty()).then(|| GogTag {
                        id,
                        name: text(tag.get("name")),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let products = products
        .iter()
        .filter_map(|p| {
            let id = text(p.get("id"));
            (!id.is_empty()).then(|| GogTaggedProduct {
                id,
                tags: p
                    .get("tags")
                    .and_then(Value::as_array)
                    .map(|t| {
                        t.iter()
                            .map(|v| text(Some(v)))
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default(),
                hidden: p.get("isHidden").and_then(Value::as_bool).unwrap_or(false),
            })
        })
        .collect();
    let total = obj
        .get("totalPages")
        .and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()))
        .map(|n| u32::try_from(n).unwrap_or(u32::MAX))
        .unwrap_or(1);
    let has_hidden = obj
        .get("hasHiddenProducts")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Some((tags, products, total, has_hidden))
}

fn page_url(ep: &GogEndpoints, page: u32, hidden: bool) -> Result<Url, GogTagsError> {
    let mut url = ep
        .embed
        .join("account/getFilteredProducts")
        .map_err(|_| GogTagsError::Network)?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("mediaType", "1")
            .append_pair("sortBy", "title")
            .append_pair("page", &page.to_string());
        if hidden {
            q.append_pair("hiddenFlag", "1");
        }
    }
    Ok(url)
}

/// Every page of one pass (visible or hidden products): the tags of the
/// first page, every product, and `hasHiddenProducts`.
async fn fetch_pass(
    http: &reqwest::Client,
    ep: &GogEndpoints,
    bearer: &SecretString,
    hidden: bool,
) -> Result<(Vec<GogTag>, Vec<GogTaggedProduct>, bool), GogTagsError> {
    let mut tags = Vec::new();
    let mut products = Vec::new();
    let mut has_hidden = false;
    let mut page = 1;
    loop {
        let body = api::get_text(http, page_url(ep, page, hidden)?, Some(bearer), true)
            .await?
            .ok_or(GogTagsError::Unreadable)?;
        let value: Value = serde_json::from_str(&body).map_err(|_| GogTagsError::Unreadable)?;
        let (page_tags, page_products, total, page_hidden) =
            parse_page(&value).ok_or(GogTagsError::Unreadable)?;
        if page == 1 {
            tags = page_tags;
            has_hidden = page_hidden;
        }
        products.extend(page_products);
        if page >= total || page >= MAX_PAGES {
            break;
        }
        page += 1;
    }
    Ok((tags, products, has_hidden))
}

/// The user's tags and every product's tags and hidden flag: the visible
/// pass, then the hidden pass when GOG says there are hidden games.
pub async fn fetch(
    http: &reqwest::Client,
    ep: &GogEndpoints,
    bearer: &SecretString,
) -> Result<GogTagList, GogTagsError> {
    let (tags, mut products, has_hidden) = fetch_pass(http, ep, bearer, false).await?;
    if has_hidden {
        let (_, mut hidden, _) = fetch_pass(http, ep, bearer, true).await?;
        for product in &mut hidden {
            product.hidden = true;
        }
        products.extend(hidden);
    }
    let mut seen = HashSet::new();
    products.retain(|p| seen.insert(p.id.clone()));
    Ok(GogTagList { tags, products })
}

/// The collections GRID shows: each tag A–Z (ignoring case) with the games
/// GRID has (`known` product ids) and no hidden one, then Hidden when GRID
/// has any hidden game. A tag with no games stays (the user made it).
pub fn assemble(list: &GogTagList, known: &HashSet<String>) -> GogCollections {
    let hidden: Vec<String> = list
        .products
        .iter()
        .filter(|p| p.hidden && known.contains(&p.id))
        .map(|p| p.id.clone())
        .collect();
    let mut by_tag: HashMap<&str, Vec<String>> = HashMap::new();
    for product in list
        .products
        .iter()
        .filter(|p| !p.hidden && known.contains(&p.id))
    {
        for tag in &product.tags {
            let ids = by_tag.entry(tag.as_str()).or_default();
            if !ids.contains(&product.id) {
                ids.push(product.id.clone());
            }
        }
    }
    let mut unlisted: HashMap<&str, HashSet<&str>> = HashMap::new();
    for product in list
        .products
        .iter()
        .filter(|p| p.hidden || !known.contains(&p.id))
    {
        for tag in &product.tags {
            unlisted
                .entry(tag.as_str())
                .or_default()
                .insert(product.id.as_str());
        }
    }
    let mut seen = HashSet::new();
    let mut collections: Vec<GogCollection> = list
        .tags
        .iter()
        .filter(|tag| seen.insert(tag.id.clone()))
        .map(|tag| GogCollection {
            id: tag.id.clone(),
            name: tag.name.clone(),
            kind: GogCollectionKind::Tag,
            ids: by_tag.remove(tag.id.as_str()).unwrap_or_default(),
            not_shown: unlisted.get(tag.id.as_str()).map_or(0, |s| s.len() as u32),
        })
        .collect();
    collections.sort_by_cached_key(|c| (c.name.to_lowercase(), c.id.clone()));
    if !hidden.is_empty() {
        collections.push(GogCollection {
            id: HIDDEN_ID.to_string(),
            name: crate::stores::steam::collections::HIDDEN_NAME.to_string(),
            kind: GogCollectionKind::Hidden,
            ids: hidden.clone(),
            not_shown: 0,
        });
    }
    GogCollections {
        collections,
        hidden,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn product(id: &str, tags: &[&str], hidden: bool) -> GogTaggedProduct {
        GogTaggedProduct {
            id: id.into(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            hidden,
        }
    }

    #[test]
    fn a_page_parses_string_ids_and_counts() {
        let value = json!({
            "totalPages": 3,
            "hasHiddenProducts": true,
            "tags": [{"id": "111", "name": "Backlog", "productCount": "2"}, {"id": "", "name": "x"}],
            "products": [
                {"id": 5, "title": "A", "tags": ["111"], "isHidden": false},
                {"id": 6, "title": "B", "tags": [], "isHidden": true},
                {"title": "no id"}
            ]
        });
        let (tags, products, total, hidden) = parse_page(&value).unwrap();
        assert_eq!(
            tags,
            vec![GogTag {
                id: "111".into(),
                name: "Backlog".into()
            }]
        );
        assert_eq!(
            products,
            vec![product("5", &["111"], false), product("6", &[], true)]
        );
        assert_eq!((total, hidden), (3, true));
        assert!(parse_page(&json!({"tags": []})).is_none());
        assert!(parse_page(&json!([1, 2])).is_none());
    }

    #[test]
    fn tags_join_products_a_to_z_with_hidden_last_and_unknowns_dropped() {
        let list = GogTagList {
            tags: vec![
                GogTag {
                    id: "2".into(),
                    name: "zebra".into(),
                },
                GogTag {
                    id: "1".into(),
                    name: "Alpha".into(),
                },
                GogTag {
                    id: "3".into(),
                    name: "Empty".into(),
                },
            ],
            products: vec![
                product("10", &["1", "2"], false),
                product("20", &["2"], false),
                product("99", &["1"], false),
                product("30", &["1"], true),
            ],
        };
        let known: HashSet<String> = ["10", "20", "30"].iter().map(|s| s.to_string()).collect();
        let out = assemble(&list, &known);
        let view: Vec<(&str, GogCollectionKind, Vec<&str>)> = out
            .collections
            .iter()
            .map(|c| {
                (
                    c.name.as_str(),
                    c.kind,
                    c.ids.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            view,
            vec![
                ("Alpha", GogCollectionKind::Tag, vec!["10"]),
                ("Empty", GogCollectionKind::Tag, vec![]),
                ("zebra", GogCollectionKind::Tag, vec!["10", "20"]),
                ("Hidden games", GogCollectionKind::Hidden, vec!["30"]),
            ]
        );
        assert_eq!(out.hidden, vec!["30".to_string()]);
        // Alpha's 99 (not GRID's) and 30 (hidden) are counted, not listed.
        let not_shown: Vec<(&str, u32)> = out
            .collections
            .iter()
            .map(|c| (c.name.as_str(), c.not_shown))
            .collect();
        assert_eq!(
            not_shown,
            vec![
                ("Alpha", 2),
                ("Empty", 0),
                ("zebra", 0),
                ("Hidden games", 0)
            ]
        );
        // No hidden game GRID has: no Hidden collection.
        let known: HashSet<String> = ["10"].iter().map(|s| s.to_string()).collect();
        assert!(assemble(&list, &known)
            .collections
            .iter()
            .all(|c| c.kind == GogCollectionKind::Tag));
    }
}
