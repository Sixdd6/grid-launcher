use grid_core::romm::{CollectionKind, RommClient};
use grid_core::secrets::Credential;
use secrecy::SecretString;
use wiremock::matchers::{method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn client(uri: &str) -> RommClient {
    RommClient::new(
        uri,
        Credential::Token(SecretString::from("FAKE-TEST-TOKEN-not-real")),
    )
    .unwrap()
}

async fn me(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/api/users/me"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"id": 1, "username": "player"})),
        )
        .mount(server)
        .await;
}

#[tokio::test]
async fn collections_join_both_lists_filter_and_order_and_never_ask_for_virtual() {
    let server = MockServer::start().await;
    me(&server).await;
    Mock::given(method("GET"))
        .and(path("/api/collections"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            {"id": 3, "name": "Couch co-op", "user_id": 1, "owner_username": "player",
             "rom_count": 2, "is_public": false, "is_favorite": false,
             "path_covers_small": ["/assets/romm/resources/roms/1/101/cover/small.png"]},
            {"id": 1, "name": "Favourites", "user_id": 1, "owner_username": "player",
             "rom_count": 1, "is_favorite": true},
            {"id": 7, "name": "Their picks", "user_id": 2, "owner_username": "friend",
             "is_public": true},
            {"id": 8, "name": "Their secret", "user_id": 2, "owner_username": "friend",
             "is_public": false}
        ])))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/collections/smart"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            {"id": 3, "name": "Arcade", "user_id": 1, "owner_username": "player",
             "filter_summary": "Platform: Arcade", "filter_criteria": {}}
        ])))
        .mount(&server)
        .await;
    // Any other request (a virtual collection list included) would 404 and
    // fail the call; the received-requests check below pins it.
    let out = client(&server.uri()).collections().await.unwrap();
    assert_eq!(out.state, "ok");
    let own: Vec<_> = out
        .own
        .iter()
        .map(|c| (c.kind, c.id, c.name.as_str()))
        .collect();
    assert_eq!(
        own,
        [
            (CollectionKind::Handmade, 1, "Favourites"),
            (CollectionKind::Smart, 3, "Arcade"),
            (CollectionKind::Handmade, 3, "Couch co-op"),
        ]
    );
    let public: Vec<_> = out.public.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(public, ["Their picks"]);
    assert_eq!(
        out.own[2].covers,
        [format!(
            "{}/assets/romm/resources/roms/1/101/cover/small.png",
            server.uri()
        )]
    );
    let paths: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| r.url.path().to_string())
        .collect();
    assert!(paths.iter().all(|p| !p.contains("virtual")), "{paths:?}");
}

#[tokio::test]
async fn a_server_without_smart_collections_gives_handmade_only() {
    let server = MockServer::start().await;
    me(&server).await;
    Mock::given(method("GET"))
        .and(path("/api/collections"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            {"id": 1, "name": "Mine", "user_id": 1}
        ])))
        .mount(&server)
        .await;
    let out = client(&server.uri()).collections().await.unwrap();
    assert_eq!(out.own.len(), 1);
}

#[tokio::test]
async fn collections_reject_like_other_catalog_calls_on_401() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    let e = client(&server.uri()).collections().await.unwrap_err();
    assert!(matches!(e, grid_core::romm::RommError::Unauthorized));
}

fn rom(id: i64) -> serde_json::Value {
    serde_json::json!({
        "id": id, "name": format!("Game {id}"), "platform_id": 7,
        "path_cover_small": format!("/assets/romm/resources/roms/{id}/cover/small.png")
    })
}

#[tokio::test]
async fn handmade_collection_games_page_by_collection_id() {
    let server = MockServer::start().await;
    let page1: Vec<_> = (0..200).map(rom).collect();
    let page2: Vec<_> = (200..203).map(rom).collect();
    Mock::given(method("GET"))
        .and(path("/api/roms"))
        .and(query_param("collection_id", "5"))
        .and(query_param_is_missing("platform_ids"))
        .and(query_param_is_missing("smart_collection_id"))
        .and(query_param("offset", "0"))
        .and(query_param("with_total", "true"))
        .and(query_param("with_rom_id_index", "false"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"items": page1, "total": 203})),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/roms"))
        .and(query_param("collection_id", "5"))
        .and(query_param("offset", "200"))
        .and(query_param("with_total", "false"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"items": page2})))
        .mount(&server)
        .await;
    let games = client(&server.uri())
        .collection_games(CollectionKind::Handmade, 5)
        .await
        .unwrap();
    assert_eq!(games.len(), 203);
    assert_eq!(games[0].name, "Game 0");
    assert_eq!(
        games[0].cover_path.as_deref(),
        Some("/assets/romm/resources/roms/0/cover/small.png")
    );
}

#[tokio::test]
async fn smart_collection_games_use_smart_collection_id() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/roms"))
        .and(query_param("smart_collection_id", "5"))
        .and(query_param_is_missing("collection_id"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"items": [rom(9)], "total": 1})),
        )
        .mount(&server)
        .await;
    let games = client(&server.uri())
        .collection_games(CollectionKind::Smart, 5)
        .await
        .unwrap();
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].id, 9);
}

#[tokio::test]
async fn platform_covers_ask_one_small_page_per_platform_and_never_fail() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/roms"))
        .and(query_param("platform_ids", "1"))
        .and(query_param("limit", "4"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "items": [
                {"id": 11, "name": "A", "platform_id": 1,
                 "path_cover_small": "/assets/romm/resources/roms/1/11/cover/small.png"},
                {"id": 12, "name": "B", "platform_id": 1,
                 "path_cover_large": "/assets/romm/resources/roms/1/12/cover/big.png"},
                {"id": 13, "name": "C", "platform_id": 1}
            ]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/roms"))
        .and(query_param("platform_ids", "2"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    let out = client(&server.uri()).platform_covers(&[1, 2]).await;
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].platform_id, 1);
    assert_eq!(out[0].covers.len(), 2);
    assert!(out[0].covers[0].ends_with("/roms/1/11/cover/small.png"));
    assert!(out[0].covers[1].ends_with("/roms/1/12/cover/big.png"));
    assert_eq!(out[1].platform_id, 2);
    assert!(out[1].covers.is_empty());
}
