//! Unyform API client
//!
//! Handles authentication and recipe management with Unyform.ai.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::MechCrateConfig;
use crate::error::{Error, Result};

/// Unyform API client
#[derive(Debug)]
pub struct UnyformClient {
    config: MechCrateConfig,
    http: reqwest::Client,
    base_url: String,
}

/// Stored credentials
#[derive(Debug, Serialize, Deserialize)]
pub struct Credentials {
    pub api_key: Option<String>,
    pub url: String,
    pub org_id: Option<String>,
    /// The default org's slug: the segment `/v1/orgs/{org}/...` addresses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org_slug: Option<String>,
}

/// Build `{base}/v1/orgs/{org_slug}/{tail}`.
///
/// The ONE path-building convention for org-scoped Unyform routes, shared by
/// the CLI client here and the MCP server's client. The segment is always the
/// org **slug**, never its id: the unyform.ai gateway's JWT-authenticated
/// org routes match `{org}` against the caller's org slugs
/// (`AuthenticatedUser::is_member_of`), and its API-key org routes ignore the
/// segment and resolve the org from the key (bd:mech-crate-rnj).
pub fn org_url(base: &str, org_slug: &str, tail: &str) -> String {
    let base = base.trim_end_matches('/');
    let tail = tail.trim_start_matches('/');
    if tail.is_empty() {
        format!("{}/v1/orgs/{}", base, org_slug)
    } else {
        format!("{}/v1/orgs/{}/{}", base, org_slug, tail)
    }
}

/// Resolve the default org's slug from the on-disk Unyform state both clients
/// share (`credentials.json` and `session.json` under `unyform_dir`).
///
/// Precedence: `credentials.org_slug`; then the cached session user's
/// organizations, picking the one whose id matches `credentials.org_id` when
/// that is set, else the first. Both files are read loosely so either client's
/// session shape resolves. Returns `None` when no slug is on record.
pub fn resolve_org_slug(unyform_dir: &Path) -> Option<String> {
    let read = |name: &str| -> Option<serde_json::Value> {
        let content = std::fs::read_to_string(unyform_dir.join(name)).ok()?;
        serde_json::from_str(&content).ok()
    };
    let as_string = |v: Option<&serde_json::Value>| -> Option<String> {
        v.and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };

    let creds = read("credentials.json");
    if let Some(slug) = as_string(creds.as_ref().and_then(|c| c.get("org_slug"))) {
        return Some(slug);
    }
    let org_id = as_string(creds.as_ref().and_then(|c| c.get("org_id")));

    let session = read("session.json")?;
    let orgs = session
        .get("user")
        .and_then(|u| u.get("organizations"))
        .and_then(|o| o.as_array())?;
    let pick = match org_id {
        Some(id) => orgs
            .iter()
            .find(|o| o.get("id").and_then(|v| v.as_str()) == Some(id.as_str())),
        None => orgs.first(),
    };
    as_string(pick.and_then(|o| o.get("slug")))
}

/// The session both MechCrate clients (the `mx` CLI and `mx-mcp`) keep in
/// `session.json`: the tokens from `POST /v1/auth/login`, when the access
/// token stops working, and the user the login returned.
///
/// One struct for both clients, read tolerantly, because they share the file:
/// the CLI used to write `expires_at` as a number and no `user`, the MCP
/// server a string or `null` plus a `user`, and each failed to parse the
/// other's file (bd:mech-crate-59w).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    /// Unix seconds. `None` when unknown, which is treated as expired.
    #[serde(default, deserialize_with = "deserialize_expires_at")]
    pub expires_at: Option<i64>,
    /// The `user` object of the login response, as returned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<serde_json::Value>,
}

impl Session {
    /// A session to store for a login that answered at `now` (unix seconds)
    /// with a token valid for `expires_in` seconds.
    pub fn from_login(
        access_token: String,
        refresh_token: Option<String>,
        expires_in: i64,
        user: Option<serde_json::Value>,
        now: i64,
    ) -> Self {
        Self {
            access_token,
            refresh_token,
            expires_at: Some(now.saturating_add(expires_in)),
            user,
        }
    }

    /// Whether the access token can still be sent at `now` (unix seconds).
    /// A token inside its last 30 seconds is treated as expired, so a request
    /// does not race the expiry.
    pub fn is_live(&self, now: i64) -> bool {
        self.expires_at
            .is_some_and(|at| at > now.saturating_add(30))
    }
}

/// `expires_at` as written by any version of either client: unix seconds as a
/// number or a numeric string, an RFC 3339 timestamp, or `null`. Anything
/// unreadable is `None` (expired), never an error: a stale session file must
/// not lock a client out of its API key.
fn deserialize_expires_at<'de, D>(deserializer: D) -> std::result::Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(serde_json::Value::Number(n)) => n.as_i64(),
        Some(serde_json::Value::String(s)) => s.trim().parse::<i64>().ok().or_else(|| {
            chrono::DateTime::parse_from_rfc3339(s.trim())
                .ok()
                .map(|t| t.timestamp())
        }),
        _ => None,
    })
}

/// User information from API
#[derive(Debug, Deserialize)]
pub struct UserInfo {
    pub id: String,
    pub email: String,
    pub name: String,
    pub organizations: Vec<OrgInfo>,
}

/// Organization information
#[derive(Debug, Deserialize)]
pub struct OrgInfo {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub role: String,
}

/// `POST /v1/auth/login` response. `user` is kept as returned so the session
/// file stores exactly what the API said.
#[derive(Debug, Deserialize)]
struct LoginResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    expires_in: i64,
    user: serde_json::Value,
}

/// Recipe listing response
#[derive(Debug, Deserialize)]
pub struct RecipeListResponse {
    pub recipes: Vec<RecipeSummary>,
}

/// Recipe summary
#[derive(Debug, Deserialize, Serialize)]
pub struct RecipeSummary {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub version: String,
}

/// Full recipe data
#[derive(Debug, Deserialize, Serialize)]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub version: String,
    pub patterns: Vec<serde_json::Value>,
    pub dependencies: Vec<serde_json::Value>,
    pub infrastructure: Option<serde_json::Value>,
}

/// Recipe version info
#[derive(Debug, Deserialize)]
pub struct RecipeVersion {
    pub version: String,
    pub is_latest: bool,
    pub generated_at: String,
}

/// Recipe versions response
#[derive(Debug, Deserialize)]
pub struct RecipeVersionsResponse {
    pub versions: Vec<RecipeVersion>,
}

impl UnyformClient {
    /// Default Unyform API URL
    pub const DEFAULT_URL: &'static str = "https://api.unyform.ai";

    /// Create a new Unyform client
    pub fn new() -> Self {
        let config = MechCrateConfig::default();
        Self {
            config,
            http: reqwest::Client::new(),
            base_url: Self::DEFAULT_URL.to_string(),
        }
    }

    /// Create client with custom config
    pub fn with_config(config: MechCrateConfig) -> Self {
        Self {
            config,
            http: reqwest::Client::new(),
            base_url: Self::DEFAULT_URL.to_string(),
        }
    }

    /// Get the credentials file path
    fn credentials_path(&self) -> PathBuf {
        self.config.unyform_dir().join("credentials.json")
    }

    /// Get the session file path
    fn session_path(&self) -> PathBuf {
        self.config.unyform_dir().join("session.json")
    }

    /// Check if user is logged in
    pub fn is_logged_in(&self) -> bool {
        self.credentials_path().exists()
    }

    /// Load stored credentials
    pub fn load_credentials(&self) -> Result<Credentials> {
        let path = self.credentials_path();
        if !path.exists() {
            return Err(Error::AuthRequired);
        }

        let content = std::fs::read_to_string(&path)?;
        let creds: Credentials = serde_json::from_str(&content)?;
        Ok(creds)
    }

    /// Save credentials
    pub fn save_credentials(&self, creds: &Credentials) -> Result<()> {
        self.config.ensure_dirs()?;
        let path = self.credentials_path();
        let content = serde_json::to_string_pretty(creds)?;
        std::fs::write(&path, content)?;

        // Set restrictive permissions on Unix
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        }

        Ok(())
    }

    /// Load session
    pub fn load_session(&self) -> Result<Session> {
        let path = self.session_path();
        if !path.exists() {
            return Err(Error::AuthRequired);
        }

        let content = std::fs::read_to_string(&path)?;
        let session: Session = serde_json::from_str(&content)?;
        Ok(session)
    }

    /// Save session
    pub fn save_session(&self, session: &Session) -> Result<()> {
        self.config.ensure_dirs()?;
        let path = self.session_path();
        let content = serde_json::to_string_pretty(session)?;
        std::fs::write(&path, content)?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        }

        Ok(())
    }

    /// Clear credentials and session (logout)
    pub fn logout(&self) -> Result<()> {
        let creds_path = self.credentials_path();
        let session_path = self.session_path();

        if creds_path.exists() {
            std::fs::remove_file(&creds_path)?;
        }
        if session_path.exists() {
            std::fs::remove_file(&session_path)?;
        }

        Ok(())
    }

    /// Get the default organization's slug, the `/v1/orgs/{org}` segment.
    ///
    /// Reads only local state; see [`resolve_org_slug`]. Network callers use
    /// [`Self::org_slug`], which can also recover a slug for credentials
    /// written before the slug was recorded.
    pub fn get_default_org(&self) -> Result<String> {
        resolve_org_slug(&self.config.unyform_dir()).ok_or_else(|| {
            Error::Config(
                "No default organization slug on record; run `mx unyform login` again".into(),
            )
        })
    }

    /// Resolve the default org's slug, recovering it from `/v1/auth/me` (and
    /// persisting it) when the credentials predate `org_slug`.
    async fn org_slug(&self) -> Result<String> {
        if let Ok(slug) = self.get_default_org() {
            return Ok(slug);
        }
        let mut creds = self.load_credentials()?;
        let user = self.whoami().await?;
        let org = match creds.org_id.as_deref() {
            Some(id) => user.organizations.iter().find(|o| o.id == id),
            None => user.organizations.first(),
        }
        .ok_or_else(|| Error::Config("No default organization set".into()))?;
        let slug = org.slug.clone();
        creds.org_id.get_or_insert_with(|| org.id.clone());
        creds.org_slug = Some(slug.clone());
        self.save_credentials(&creds)?;
        Ok(slug)
    }

    /// Get the API URL (from credentials, instance base_url, or default)
    pub fn get_url(&self) -> String {
        // Priority: credentials file > instance base_url > default
        self.load_credentials()
            .map(|c| c.url)
            .unwrap_or_else(|_| self.base_url.clone())
    }

    /// Get authentication header value
    pub fn get_auth_header(&self) -> Result<String> {
        // A live session token first
        if let Ok(session) = self.load_session() {
            if session.is_live(chrono::Utc::now().timestamp()) {
                return Ok(format!("Bearer {}", session.access_token));
            }
        }

        // Fall back to API key
        let creds = self.load_credentials()?;
        if let Some(api_key) = creds.api_key {
            return Ok(format!("Bearer {}", api_key));
        }

        Err(Error::AuthRequired)
    }

    /// Login with API key
    pub async fn login_with_api_key(&self, api_key: &str, url: Option<&str>) -> Result<UserInfo> {
        let base_url = url.unwrap_or(Self::DEFAULT_URL).trim_end_matches('/');

        // Exchange the key for a session. `/v1/auth/me` only accepts a
        // session token, so it cannot be used to check an API key; the login
        // endpoint both checks the key and says which organization it is for.
        let response = self
            .http
            .post(format!("{}/v1/auth/login", base_url))
            .json(&serde_json::json!({ "api_key": api_key }))
            .send()
            .await?;

        if !response.status().is_success() {
            let status = response.status();
            let message = response
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|body| {
                    body.pointer("/error/message")
                        .and_then(|m| m.as_str())
                        .map(str::to_string)
                })
                .unwrap_or_else(|| status.to_string());
            return Err(Error::Api(format!("Authentication failed: {}", message)));
        }

        let login: LoginResponse = response.json().await?;
        let user: UserInfo = serde_json::from_value(login.user.clone())?;

        // Credentials first: the API key is what a client falls back to when
        // the session has expired.
        let creds = Credentials {
            api_key: Some(api_key.to_string()),
            url: base_url.to_string(),
            org_id: user.organizations.first().map(|o| o.id.clone()),
            org_slug: user.organizations.first().map(|o| o.slug.clone()),
        };
        self.save_credentials(&creds)?;
        self.save_session(&Session::from_login(
            login.access_token,
            login.refresh_token,
            login.expires_in,
            Some(login.user),
            chrono::Utc::now().timestamp(),
        ))?;

        Ok(user)
    }

    /// Get current user info
    pub async fn whoami(&self) -> Result<UserInfo> {
        let auth = self.get_auth_header()?;
        let url = self.get_url();

        let response = self
            .http
            .get(format!("{}/v1/auth/me", url))
            .header("Authorization", &auth)
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(Error::Api(format!(
                "Failed to get user info: {}",
                response.status()
            )));
        }

        let user: UserInfo = response.json().await?;
        Ok(user)
    }

    /// List recipes for the organization
    pub async fn list_recipes(&self) -> Result<RecipeListResponse> {
        let auth = self.get_auth_header()?;
        let url = self.get_url();
        let org = self.org_slug().await?;

        let response = self
            .http
            .get(org_url(&url, &org, "recipes"))
            .header("Authorization", &auth)
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(Error::Api(format!(
                "Failed to list blueprints: {}",
                response.status()
            )));
        }

        let recipes: RecipeListResponse = response.json().await?;
        Ok(recipes)
    }

    /// Get a specific recipe
    pub async fn get_recipe(&self, name: &str, version: Option<&str>) -> Result<Recipe> {
        let auth = self.get_auth_header()?;
        let url = self.get_url();
        let org = self.org_slug().await?;

        let endpoint = match version {
            Some(v) => org_url(&url, &org, &format!("recipes/{}/versions/{}", name, v)),
            None => org_url(&url, &org, &format!("recipes/{}", name)),
        };

        let response = self
            .http
            .get(&endpoint)
            .header("Authorization", &auth)
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(Error::Api(format!(
                "Failed to get blueprint: {}",
                response.status()
            )));
        }

        let recipe: Recipe = response.json().await?;
        Ok(recipe)
    }

    /// Get recipe versions
    pub async fn get_recipe_versions(&self, name: &str) -> Result<RecipeVersionsResponse> {
        let auth = self.get_auth_header()?;
        let url = self.get_url();
        let org = self.org_slug().await?;

        let response = self
            .http
            .get(org_url(&url, &org, &format!("recipes/{}/versions", name)))
            .header("Authorization", &auth)
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(Error::Api(format!(
                "Failed to get blueprint versions: {}",
                response.status()
            )));
        }

        let versions: RecipeVersionsResponse = response.json().await?;
        Ok(versions)
    }

    /// Cache a recipe locally
    pub fn cache_recipe(&self, org: &str, recipe: &Recipe) -> Result<PathBuf> {
        let cache_dir = self
            .config
            .recipes_dir()
            .join(org)
            .join(&recipe.name)
            .join(&recipe.version);

        std::fs::create_dir_all(&cache_dir)?;

        let recipe_file = cache_dir.join("recipe.json");
        let content = serde_json::to_string_pretty(recipe)?;
        std::fs::write(&recipe_file, content)?;

        // Create/update "latest" symlink
        let latest_link = cache_dir.parent().unwrap().join("latest");
        let _ = std::fs::remove_file(&latest_link);

        #[cfg(unix)]
        std::os::unix::fs::symlink(&recipe.version, &latest_link)?;

        Ok(cache_dir)
    }

    /// List cached recipes
    pub fn list_cached_recipes(&self) -> Result<Vec<(String, String, Vec<String>)>> {
        let recipes_dir = self.config.recipes_dir();
        let mut result = Vec::new();

        if !recipes_dir.exists() {
            return Ok(result);
        }

        // org/name/version structure
        for org_entry in std::fs::read_dir(&recipes_dir)? {
            let org_entry = org_entry?;
            if !org_entry.path().is_dir() {
                continue;
            }

            let org = org_entry.file_name().to_string_lossy().to_string();

            for recipe_entry in std::fs::read_dir(org_entry.path())? {
                let recipe_entry = recipe_entry?;
                if !recipe_entry.path().is_dir() {
                    continue;
                }

                let name = recipe_entry.file_name().to_string_lossy().to_string();
                let mut versions = Vec::new();

                for version_entry in std::fs::read_dir(recipe_entry.path())? {
                    let version_entry = version_entry?;
                    let version_name = version_entry.file_name().to_string_lossy().to_string();

                    // Skip "latest" symlink
                    if version_name != "latest" && version_entry.path().is_dir() {
                        versions.push(version_name);
                    }
                }

                if !versions.is_empty() {
                    versions.sort();
                    result.push((org.clone(), name, versions));
                }
            }
        }

        Ok(result)
    }

    /// Clear recipe cache
    pub fn clear_cache(&self) -> Result<()> {
        let recipes_dir = self.config.recipes_dir();
        if recipes_dir.exists() {
            std::fs::remove_dir_all(&recipes_dir)?;
            std::fs::create_dir_all(&recipes_dir)?;
        }
        Ok(())
    }
}

impl Default for UnyformClient {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, value: serde_json::Value) {
        std::fs::write(dir.join(name), value.to_string()).unwrap();
    }

    fn session_with(orgs: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "access_token": "t",
            "user": { "id": "u", "email": "e", "name": "n", "organizations": orgs }
        })
    }

    #[test]
    fn session_reads_every_expires_at_spelling_either_client_has_written() {
        let parse = |expires_at: serde_json::Value| -> Session {
            serde_json::from_value(serde_json::json!({
                "access_token": "t",
                "expires_at": expires_at
            }))
            .expect("a session file must always load")
        };
        assert_eq!(
            parse(serde_json::json!(1_900_000_000)).expires_at,
            Some(1_900_000_000)
        );
        assert_eq!(
            parse(serde_json::json!("1900000000")).expires_at,
            Some(1_900_000_000)
        );
        assert_eq!(
            parse(serde_json::json!("2030-03-17T17:46:40Z")).expires_at,
            Some(1_900_000_000)
        );
        assert_eq!(parse(serde_json::Value::Null).expires_at, None);
        assert_eq!(parse(serde_json::json!("soon")).expires_at, None);
        assert_eq!(parse(serde_json::json!({ "at": 1 })).expires_at, None);

        // No expires_at key at all, and no refresh token or user.
        let bare: Session = serde_json::from_str(r#"{ "access_token": "t" }"#).unwrap();
        assert_eq!(bare.expires_at, None);
        assert!(bare.refresh_token.is_none() && bare.user.is_none());
    }

    #[test]
    fn a_session_is_live_only_with_a_known_expiry_comfortably_in_the_future() {
        let now = 1_000_000;
        let session = |expires_at| Session {
            access_token: "t".into(),
            refresh_token: None,
            expires_at,
            user: None,
        };
        assert!(session(Some(now + 3600)).is_live(now));
        assert!(
            !session(Some(now + 30)).is_live(now),
            "inside the 30 s margin"
        );
        assert!(!session(Some(now - 1)).is_live(now));
        assert!(!session(None).is_live(now), "an unknown expiry is expired");

        let fresh = Session::from_login("t".into(), None, 900, None, now);
        assert_eq!(fresh.expires_at, Some(now + 900));
        assert!(fresh.is_live(now));
    }

    #[test]
    fn org_url_puts_the_slug_in_the_org_segment() {
        assert_eq!(
            org_url("https://api.unyform.ai", "acme", "recipes"),
            "https://api.unyform.ai/v1/orgs/acme/recipes"
        );
        assert_eq!(
            org_url("http://h/", "acme", "/recipes/demo/versions/1.0.0"),
            "http://h/v1/orgs/acme/recipes/demo/versions/1.0.0"
        );
        assert_eq!(org_url("http://h", "acme", ""), "http://h/v1/orgs/acme");
    }

    #[test]
    fn resolve_org_slug_prefers_the_recorded_credentials_slug() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "credentials.json",
            serde_json::json!({ "url": "u", "org_id": "org_1", "org_slug": "acme" }),
        );
        write(
            dir.path(),
            "session.json",
            session_with(serde_json::json!([{ "id": "org_1", "slug": "other" }])),
        );
        assert_eq!(resolve_org_slug(dir.path()).as_deref(), Some("acme"));
    }

    #[test]
    fn resolve_org_slug_maps_the_credentials_org_id_through_the_session() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "credentials.json",
            serde_json::json!({ "url": "u", "org_id": "org_2" }),
        );
        write(
            dir.path(),
            "session.json",
            session_with(serde_json::json!([
                { "id": "org_1", "slug": "first" },
                { "id": "org_2", "slug": "second" }
            ])),
        );
        assert_eq!(resolve_org_slug(dir.path()).as_deref(), Some("second"));
    }

    #[test]
    fn resolve_org_slug_falls_back_to_the_first_session_org_without_an_id() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "session.json",
            session_with(serde_json::json!([{ "id": "org_1", "slug": "first" }])),
        );
        assert_eq!(resolve_org_slug(dir.path()).as_deref(), Some("first"));
    }

    #[test]
    fn resolve_org_slug_never_returns_the_id_when_no_slug_is_on_record() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "credentials.json",
            serde_json::json!({ "url": "u", "org_id": "org_1" }),
        );
        assert_eq!(resolve_org_slug(dir.path()), None);
    }
}
