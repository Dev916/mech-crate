//! API-key login and the session file, across both Unyform clients.
//!
//! Lives in `mx-mcp-server` for the same reason as `known_broken_unyform.rs`:
//! it is the only crate with the CLI client (`mx_lib::unyform`) and the MCP
//! server's client (`mx_mcp_server::unyform`) both in scope. They share
//! `credentials.json` and `session.json`, so what one writes the other reads.
//!
//! The stub answers in the shapes the unyform.ai gateway serves:
//! `POST /v1/auth/login` (`crates/gateway/src/api/auth.rs`) and the
//! `/v1/orgs/{org}/recipes` routes (`crates/gateway/src/api/recipes.rs`).
//!
//! Each test sets `HOME`; nextest runs every test in its own process.

use std::path::{Path, PathBuf};

use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const API_KEY: &str = "uny_gw_0123456789abcdef0123456789abcdef";

fn sandbox() -> (tempfile::TempDir, PathBuf) {
    let home = tempfile::tempdir().expect("setup: home tempdir");
    let dir = home.path().join(".mech-crate/config/unyform");
    std::fs::create_dir_all(&dir).expect("setup: unyform config dir");
    std::env::set_var("HOME", home.path());
    std::env::remove_var("MX_HOME");
    (home, dir)
}

fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).expect("file written"))
        .expect("file is JSON")
}

fn login_body(access_token: &str, expires_in: i64) -> serde_json::Value {
    serde_json::json!({
        "access_token": access_token,
        "refresh_token": "refresh-1",
        "token_type": "Bearer",
        "expires_in": expires_in,
        "user": {
            "id": "0b6a3c0e-0000-4000-8000-000000000001",
            "email": "key-1@api-key.unyform.invalid",
            "name": "laptop key",
            "avatar_url": null,
            "organizations": [{
                "id": "0b6a3c0e-0000-4000-8000-0000000000aa",
                "name": "Acme",
                "slug": "acme",
                "role": "member"
            }]
        }
    })
}

/// The list response as the gateway serves it: the union of what the two
/// clients require.
fn recipes_body() -> serde_json::Value {
    serde_json::json!({
        "recipes": [{
            "id": "0b6a3c0e-0000-4000-8000-0000000000b1",
            "name": "api",
            "description": "Rust API conventions",
            "version": "v2",
            "generated_at": "2026-12-01T10:00:00Z",
            "patterns_count": 3,
            "source_repos_count": 1
        }]
    })
}

async fn mount_login(server: &MockServer, access_token: &str, expires_in: i64) {
    Mock::given(method("POST"))
        .and(path("/v1/auth/login"))
        .and(body_json(serde_json::json!({ "api_key": API_KEY })))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(login_body(access_token, expires_in)),
        )
        .mount(server)
        .await;
}

/// Recipes are served only to the given bearer token, so a client that sends
/// anything else gets wiremock's 404 and the test fails on the call.
async fn mount_recipes_for(server: &MockServer, bearer: &str) {
    Mock::given(method("GET"))
        .and(path("/v1/orgs/acme/recipes"))
        .and(header("authorization", format!("Bearer {bearer}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(recipes_body()))
        .mount(server)
        .await;
}

/// `mx unyform login --api-key` used to check the key with `GET /v1/auth/me`,
/// which only accepts a session token, so a real API key could never log in.
/// It now exchanges the key at `POST /v1/auth/login`, and the session it
/// stores is one the MCP client can use as well.
#[tokio::test]
async fn cli_api_key_login_exchanges_the_key_and_both_clients_use_the_session() {
    let server = MockServer::start().await;
    mount_login(&server, "jwt-1", 3600).await;
    mount_recipes_for(&server, "jwt-1").await;
    let (_home, dir) = sandbox();

    let user = mx_lib::unyform::UnyformClient::new()
        .login_with_api_key(API_KEY, Some(&server.uri()))
        .await
        .expect("API-key login");
    assert_eq!(user.organizations[0].slug, "acme");

    let creds = read_json(&dir.join("credentials.json"));
    assert_eq!(creds["api_key"], API_KEY);
    assert_eq!(creds["org_slug"], "acme");
    assert_eq!(creds["url"], server.uri());

    let session = read_json(&dir.join("session.json"));
    assert_eq!(session["access_token"], "jwt-1");
    assert_eq!(session["refresh_token"], "refresh-1");
    let expires_at = session["expires_at"].as_i64().expect("unix seconds");
    let now = chrono::Utc::now().timestamp();
    assert!((3590..=3610).contains(&(expires_at - now)), "{expires_at}");
    assert_eq!(session["user"]["organizations"][0]["slug"], "acme");

    let listed = mx_lib::unyform::UnyformClient::new()
        .list_recipes()
        .await
        .expect("the CLI client lists with the session token");
    assert_eq!(listed.recipes[0].name, "api");
    let listed = mx_mcp_server::unyform::UnyformClient::new()
        .list_recipes()
        .await
        .expect("the MCP client reads the CLI's session and lists with it");
    assert_eq!(listed.recipes[0].patterns_count, 3);

    let me_calls = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.url.path() == "/v1/auth/me")
        .count();
    assert_eq!(me_calls, 0, "login must not go through /v1/auth/me");
}

/// The other direction: a session written by the MCP client's login is read
/// by the CLI. Before bd:mech-crate-59w the CLI could not parse it.
#[tokio::test]
async fn a_session_written_by_the_mcp_client_is_used_by_the_cli() {
    let server = MockServer::start().await;
    mount_login(&server, "jwt-mcp", 3600).await;
    mount_recipes_for(&server, "jwt-mcp").await;
    let (_home, _dir) = sandbox();

    mx_mcp_server::unyform::UnyformClient::new()
        .login_with_api_key(API_KEY, Some(&server.uri()))
        .await
        .expect("MCP API-key login");

    mx_lib::unyform::UnyformClient::new()
        .list_recipes()
        .await
        .expect("the CLI client lists with the MCP client's session token");
}

/// An expired access token is not sent. Both clients fall back to the API
/// key, which the gateway's recipe routes accept directly.
#[tokio::test]
async fn an_expired_session_falls_back_to_the_api_key_in_both_clients() {
    let server = MockServer::start().await;
    mount_login(&server, "jwt-short", 0).await;
    mount_recipes_for(&server, API_KEY).await;
    let (_home, _dir) = sandbox();

    mx_lib::unyform::UnyformClient::new()
        .login_with_api_key(API_KEY, Some(&server.uri()))
        .await
        .expect("API-key login");

    mx_lib::unyform::UnyformClient::new()
        .list_recipes()
        .await
        .expect("the CLI client falls back to the API key");
    mx_mcp_server::unyform::UnyformClient::new()
        .list_recipes()
        .await
        .expect("the MCP client falls back to the API key");
}

/// Session files written by earlier versions still load: the old MCP shape
/// (`expires_at` as an RFC 3339 string or `null`) and the old CLI shape (a
/// number, no `user`).
#[tokio::test]
async fn session_files_from_earlier_versions_still_load_in_both_clients() {
    let server = MockServer::start().await;
    mount_recipes_for(&server, "jwt-old").await;
    mount_recipes_for(&server, API_KEY).await;
    let (_home, dir) = sandbox();
    std::fs::write(
        dir.join("credentials.json"),
        serde_json::json!({ "api_key": API_KEY, "url": server.uri(), "org_slug": "acme" })
            .to_string(),
    )
    .unwrap();

    let far = chrono::Utc::now().timestamp() + 86_400;
    for (label, session, want_bearer) in [
        (
            "old MCP, RFC 3339",
            serde_json::json!({ "access_token": "jwt-old", "refresh_token": null,
                                "expires_at": "2099-01-01T00:00:00Z", "user": null }),
            "jwt-old",
        ),
        (
            "old MCP, null expiry",
            serde_json::json!({ "access_token": "jwt-old", "refresh_token": "r",
                                "expires_at": null }),
            API_KEY,
        ),
        (
            "old CLI, number",
            serde_json::json!({ "access_token": "jwt-old", "refresh_token": "r",
                                "expires_at": far }),
            "jwt-old",
        ),
    ] {
        std::fs::write(dir.join("session.json"), session.to_string()).unwrap();
        let before = server.received_requests().await.unwrap().len();

        mx_lib::unyform::UnyformClient::new()
            .list_recipes()
            .await
            .unwrap_or_else(|e| panic!("{label}: CLI: {e}"));
        mx_mcp_server::unyform::UnyformClient::new()
            .list_recipes()
            .await
            .unwrap_or_else(|e| panic!("{label}: MCP: {e}"));

        let requests = server.received_requests().await.unwrap();
        for request in &requests[before..] {
            let sent = request.headers["authorization"].to_str().unwrap();
            assert_eq!(sent, format!("Bearer {want_bearer}"), "{label}");
        }
    }
}

/// A rejected key reports the gateway's reason and writes nothing.
#[tokio::test]
async fn a_rejected_api_key_reports_why_and_stores_nothing() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/auth/login"))
        .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
            "error": { "message": "API key has expired", "type": "authentication_error" }
        })))
        .mount(&server)
        .await;
    let (_home, dir) = sandbox();

    let err = mx_lib::unyform::UnyformClient::new()
        .login_with_api_key(API_KEY, Some(&server.uri()))
        .await
        .expect_err("login must fail");
    assert!(err.to_string().contains("API key has expired"), "{err}");
    assert!(!dir.join("credentials.json").exists());
    assert!(!dir.join("session.json").exists());
}

/// The recipe and version responses, as the gateway serves them, deserialize
/// in both clients. The two declare different structs for the same endpoints.
#[tokio::test]
async fn gateway_recipe_and_version_responses_deserialize_in_both_clients() {
    let server = MockServer::start().await;
    let recipe = serde_json::json!({
        "id": "0b6a3c0e-0000-4000-8000-0000000000b1",
        "name": "api",
        "description": null,
        "version": "v2",
        "generated_at": "2026-12-01T10:00:00Z",
        "patterns": [{ "name": "errors", "description": "Use thiserror", "rules": ["no unwrap"] }],
        "dependencies": [{ "name": "tokio", "version": "1", "ecosystem": "rust" }],
        "infrastructure": null,
        "metadata": {}
    });
    for route in [
        "/v1/orgs/acme/recipes/api",
        "/v1/orgs/acme/recipes/api/versions/v2",
    ] {
        Mock::given(method("GET"))
            .and(path(route))
            .respond_with(ResponseTemplate::new(200).set_body_json(recipe.clone()))
            .mount(&server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/v1/orgs/acme/recipes/api/versions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "recipe_id": "0b6a3c0e-0000-4000-8000-0000000000b1",
            "recipe_name": "api",
            "versions": [
                { "version": "v2", "is_latest": true, "generated_at": "2026-12-01T10:00:00Z" },
                { "version": "v1", "is_latest": false, "generated_at": "2026-11-01T10:00:00Z" }
            ]
        })))
        .mount(&server)
        .await;
    let (_home, dir) = sandbox();
    std::fs::write(
        dir.join("credentials.json"),
        serde_json::json!({ "api_key": API_KEY, "url": server.uri(), "org_slug": "acme" })
            .to_string(),
    )
    .unwrap();

    let cli = mx_lib::unyform::UnyformClient::new();
    let latest = cli.get_recipe("api", None).await.expect("CLI: latest");
    assert_eq!(latest.patterns.len(), 1);
    assert_eq!(latest.infrastructure, None);
    cli.get_recipe("api", Some("v2"))
        .await
        .expect("CLI: pinned");
    let versions = cli.get_recipe_versions("api").await.expect("CLI: versions");
    assert!(versions.versions[0].is_latest);

    let mcp = mx_mcp_server::unyform::UnyformClient::new();
    let pinned = mcp
        .get_recipe("api", Some("v2"))
        .await
        .expect("MCP: pinned");
    assert_eq!(pinned.version, "v2");
    let versions = mcp.get_recipe_versions("api").await.expect("MCP: versions");
    assert_eq!(versions.recipe_name, "api");
}
