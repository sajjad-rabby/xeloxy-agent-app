//! The MCP authorization flow.
//!
//! An MCP server that needs a sign-in answers with a challenge. This module
//! carries out the half of the flow that does not need the person: it finds
//! out who the authorization server is, registers this app as a client when
//! the server allows it, builds the authorization URL with PKCE, and trades
//! the code that comes back for a token.
//!
//! The person signs in in their own browser. The token is handed back to the
//! caller, which puts it in the vault. This module never stores a secret and
//! never prints one.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;
use xeloxy_core::{Result, XeloxyError};

/// The metadata of an authorization server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuthorizationServer {
    /// The issuer, as the server calls itself.
    pub issuer: String,
    /// Where the person signs in.
    pub authorization_endpoint: String,
    /// Where the code is traded for a token.
    pub token_endpoint: String,
    /// Where this app registers itself, when the server allows it.
    #[serde(default)]
    pub registration_endpoint: Option<String>,
    /// The scopes the server understands.
    #[serde(default)]
    pub scopes_supported: Vec<String>,
    /// The code challenge methods the server accepts.
    #[serde(default)]
    pub code_challenge_methods_supported: Vec<String>,
}

/// The client this app registered as.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClientRegistration {
    pub client_id: String,
    #[serde(default)]
    pub client_secret: Option<String>,
}

/// A sign-in that is waiting for the person.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingAuthorization {
    /// The URL the person opens in their browser.
    pub authorization_url: String,
    /// The value that comes back with the code. It must match.
    pub state: String,
    /// The secret half of the PKCE pair.
    pub code_verifier: String,
    /// The client this app registered as.
    pub client_id: String,
    #[serde(default)]
    pub client_secret: Option<String>,
    /// Where the server sends the code back to.
    pub redirect_uri: String,
    /// Where the code is traded for a token.
    pub token_endpoint: String,
    /// The MCP server the token is for.
    pub resource: String,
}

/// The tokens the server handed over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TokenSet {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_in: Option<u64>,
    #[serde(default = "default_token_type")]
    pub token_type: String,
}

fn default_token_type() -> String {
    "Bearer".to_string()
}

/// The protected resource metadata of an MCP server.
#[derive(Debug, Clone, Deserialize)]
struct ProtectedResource {
    #[serde(default)]
    authorization_servers: Vec<String>,
}

/// The client registration request of RFC 7591.
#[derive(Debug, Serialize)]
struct RegistrationRequest {
    client_name: String,
    redirect_uris: Vec<String>,
    grant_types: Vec<String>,
    response_types: Vec<String>,
    token_endpoint_auth_method: String,
    code_challenge_methods_supported: Vec<String>,
    scope: String,
}

/// The token request of the authorization code grant.
#[derive(Debug, Serialize)]
struct TokenRequest<'a> {
    grant_type: &'a str,
    code: Option<&'a str>,
    redirect_uri: Option<&'a str>,
    client_id: &'a str,
    client_secret: Option<&'a str>,
    code_verifier: Option<&'a str>,
    refresh_token: Option<&'a str>,
    resource: Option<&'a str>,
}

/// The token response of the authorization server.
#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
    #[serde(default)]
    token_type: Option<String>,
}

/// The client that carries out the MCP authorization flow.
#[derive(Clone)]
pub struct OAuthClient {
    http: reqwest::Client,
}

impl Default for OAuthClient {
    fn default() -> Self {
        Self::new()
    }
}

impl OAuthClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .unwrap_or_default();
        Self { http }
    }

    /// Find the authorization server of an MCP server.
    ///
    /// The protected resource metadata names the authorization server. When
    /// the server does not publish it, the well-known path of the MCP server
    /// itself is tried, and then the server is treated as its own
    /// authorization server.
    pub async fn discover(&self, server_url: &str) -> Result<AuthorizationServer> {
        let server = Url::parse(server_url)
            .map_err(|err| XeloxyError::Mcp(format!("the server address is not a URL: {err}")))?;

        let issuer = self
            .protected_resource_issuer(&server)
            .await
            .unwrap_or_else(|| {
                let mut issuer = server.clone();
                issuer.set_path("/");
                issuer.set_query(None);
                issuer.set_fragment(None);
                issuer.to_string().trim_end_matches('/').to_string()
            });

        self.authorization_server_metadata(&issuer).await
    }

    /// The authorization server named by the protected resource metadata.
    async fn protected_resource_issuer(&self, server: &Url) -> Option<String> {
        let origin = server.origin().ascii_serialization();
        let path = server.path().trim_end_matches('/');
        let candidates = [
            format!("{origin}/.well-known/oauth-protected-resource{path}"),
            format!("{origin}/.well-known/oauth-protected-resource"),
        ];
        for candidate in candidates {
            let Ok(response) = self.http.get(&candidate).send().await else {
                continue;
            };
            if !response.status().is_success() {
                continue;
            }
            let Ok(metadata) = response.json::<ProtectedResource>().await else {
                continue;
            };
            if let Some(issuer) = metadata.authorization_servers.into_iter().next() {
                return Some(issuer.trim_end_matches('/').to_string());
            }
        }
        None
    }

    /// The metadata of an authorization server.
    async fn authorization_server_metadata(&self, issuer: &str) -> Result<AuthorizationServer> {
        let issuer_url = Url::parse(issuer)
            .map_err(|err| XeloxyError::Mcp(format!("the issuer is not a URL: {err}")))?;
        let origin = issuer_url.origin().ascii_serialization();
        let path = issuer_url.path().trim_end_matches('/');
        let candidates = [
            format!("{origin}/.well-known/oauth-authorization-server{path}"),
            format!("{origin}/.well-known/openid-configuration{path}"),
            format!("{origin}/.well-known/oauth-authorization-server"),
            format!("{origin}/.well-known/openid-configuration"),
        ];

        for candidate in candidates {
            let Ok(response) = self.http.get(&candidate).send().await else {
                continue;
            };
            if !response.status().is_success() {
                continue;
            }
            let Ok(metadata) = response.json::<AuthorizationServer>().await else {
                continue;
            };
            if metadata.authorization_endpoint.is_empty() || metadata.token_endpoint.is_empty() {
                continue;
            }
            /* The endpoints have to belong to the issuer. Metadata that
            names another origin would send the person to one place to
            sign in and the code to another, and neither is the place the
            person agreed to. */
            if !same_origin(&metadata.authorization_endpoint, &issuer_url)
                || !same_origin(&metadata.token_endpoint, &issuer_url)
                || metadata
                    .registration_endpoint
                    .as_deref()
                    .is_some_and(|endpoint| !same_origin(endpoint, &issuer_url))
            {
                continue;
            }
            return Ok(metadata);
        }

        Err(XeloxyError::Mcp(
            "the server did not publish where to sign in".to_string(),
        ))
    }

    /// Register this app as a client of the authorization server.
    pub async fn register(
        &self,
        metadata: &AuthorizationServer,
        client_name: &str,
        redirect_uri: &str,
        scope: &str,
    ) -> Result<ClientRegistration> {
        let Some(endpoint) = &metadata.registration_endpoint else {
            return Err(XeloxyError::Mcp(
                "the server does not accept new clients; add a client id by hand".to_string(),
            ));
        };

        let request = RegistrationRequest {
            client_name: client_name.to_string(),
            redirect_uris: vec![redirect_uri.to_string()],
            grant_types: vec![
                "authorization_code".to_string(),
                "refresh_token".to_string(),
            ],
            response_types: vec!["code".to_string()],
            token_endpoint_auth_method: "none".to_string(),
            code_challenge_methods_supported: vec!["S256".to_string()],
            scope: scope.to_string(),
        };

        let response = self
            .http
            .post(endpoint)
            .json(&request)
            .send()
            .await
            .map_err(|err| {
                XeloxyError::Mcp(format!("the client could not be registered: {err}"))
            })?;

        if !response.status().is_success() {
            return Err(XeloxyError::Mcp(format!(
                "the client could not be registered: the server answered {}",
                response.status().as_u16()
            )));
        }

        let registration: ClientRegistration = response.json().await.map_err(|err| {
            XeloxyError::Mcp(format!("the registration answer was not usable: {err}"))
        })?;

        if registration.client_id.is_empty() {
            return Err(XeloxyError::Mcp(
                "the server registered the client without a client id".to_string(),
            ));
        }

        Ok(registration)
    }

    /// Start a sign-in.
    ///
    /// The returned value carries the URL the person opens and everything the
    /// exchange needs. The caller keeps it until the code comes back.
    pub async fn start(
        &self,
        server_url: &str,
        client_name: &str,
        redirect_uri: &str,
        scope: Option<&str>,
    ) -> Result<PendingAuthorization> {
        let metadata = self.discover(server_url).await?;

        if !metadata
            .code_challenge_methods_supported
            .iter()
            .any(|method| method == "S256")
        {
            return Err(XeloxyError::Mcp(
                "the server does not accept the proof key the app uses".to_string(),
            ));
        }

        let registration = self
            .register(
                &metadata,
                client_name,
                redirect_uri,
                scope.unwrap_or_default(),
            )
            .await?;

        let state = random_string(32);
        let code_verifier = random_string(64);
        let challenge = code_challenge(&code_verifier);

        let mut url = Url::parse(&metadata.authorization_endpoint)
            .map_err(|err| XeloxyError::Mcp(format!("the sign-in address is not a URL: {err}")))?;
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &registration.client_id)
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("state", &state)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256");
        if let Some(scope) = scope {
            if !scope.is_empty() {
                url.query_pairs_mut().append_pair("scope", scope);
            }
        }
        url.query_pairs_mut().append_pair("resource", server_url);

        Ok(PendingAuthorization {
            authorization_url: url.to_string(),
            state,
            code_verifier,
            client_id: registration.client_id,
            client_secret: registration.client_secret,
            redirect_uri: redirect_uri.to_string(),
            token_endpoint: metadata.token_endpoint,
            resource: server_url.to_string(),
        })
    }

    /// Trade the code for a token.
    pub async fn exchange(&self, pending: &PendingAuthorization, code: &str) -> Result<TokenSet> {
        let request = TokenRequest {
            grant_type: "authorization_code",
            code: Some(code),
            redirect_uri: Some(&pending.redirect_uri),
            client_id: &pending.client_id,
            client_secret: pending.client_secret.as_deref(),
            code_verifier: Some(&pending.code_verifier),
            refresh_token: None,
            resource: Some(&pending.resource),
        };
        self.token(&pending.token_endpoint, request).await
    }

    /// Trade a refresh token for a new access token.
    pub async fn refresh(
        &self,
        pending: &PendingAuthorization,
        refresh_token: &str,
    ) -> Result<TokenSet> {
        let request = TokenRequest {
            grant_type: "refresh_token",
            code: None,
            redirect_uri: None,
            client_id: &pending.client_id,
            client_secret: pending.client_secret.as_deref(),
            code_verifier: None,
            refresh_token: Some(refresh_token),
            resource: Some(&pending.resource),
        };
        self.token(&pending.token_endpoint, request).await
    }

    /// Ask the token endpoint for a token.
    async fn token(&self, endpoint: &str, request: TokenRequest<'_>) -> Result<TokenSet> {
        let response = self
            .http
            .post(endpoint)
            .form(&request)
            .send()
            .await
            .map_err(|err| XeloxyError::Mcp(format!("the token request failed: {err}")))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|err| XeloxyError::Mcp(format!("the token answer was not readable: {err}")))?;

        if !status.is_success() {
            /* The body of a failed token request names the reason, but it can
            also echo the code, so only the status is reported. */
            return Err(XeloxyError::Mcp(format!(
                "the server refused the token: it answered {}",
                status.as_u16()
            )));
        }

        let token: TokenResponse = serde_json::from_str(&body)
            .map_err(|err| XeloxyError::Mcp(format!("the token answer was not usable: {err}")))?;

        if token.access_token.is_empty() {
            return Err(XeloxyError::Mcp(
                "the server handed over an empty token".to_string(),
            ));
        }

        Ok(TokenSet {
            access_token: token.access_token,
            refresh_token: token.refresh_token,
            expires_in: token.expires_in,
            token_type: token.token_type.unwrap_or_else(default_token_type),
        })
    }
}

/// Whether an endpoint belongs to the same origin as the issuer.
///
/// The metadata of an authorization server names where the person signs in
/// and where the code is traded. An endpoint on another origin would send
/// the code and the token somewhere the person never agreed to, so it is
/// refused.
fn same_origin(endpoint: &str, issuer: &Url) -> bool {
    let Ok(url) = Url::parse(endpoint) else {
        return false;
    };
    url.origin() == issuer.origin()
}

/// A random string of unreserved characters, for the state and the verifier.
fn random_string(length: usize) -> String {
    let mut text = String::with_capacity(length);
    while text.len() < length {
        text.push_str(&uuid::Uuid::new_v4().simple().to_string());
    }
    text.truncate(length);
    text
}

/// The PKCE challenge of a verifier.
fn code_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_challenge_is_the_base64url_sha256_of_the_verifier() {
        // The example from RFC 7636, appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            code_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn a_random_string_has_the_length_it_was_asked_for() {
        assert_eq!(random_string(32).len(), 32);
        assert_eq!(random_string(64).len(), 64);
        assert_ne!(random_string(32), random_string(32));
    }

    #[test]
    fn a_random_string_only_holds_unreserved_characters() {
        let text = random_string(64);
        assert!(text
            .chars()
            .all(|character| character.is_ascii_alphanumeric()
                || character == '-'
                || character == '.'
                || character == '_'
                || character == '~'));
    }

    /// A `blob:` address that holds another `blob:` address used to send the
    /// reader of the origin into an endless descent, and the stack ran out.
    /// The address comes from a server the person asked to connect to, so
    /// reading its origin must not be able to end the application.
    #[test]
    fn a_nested_blob_address_does_not_overflow_the_stack() {
        let mut address = String::from("https://example.com/");
        for _ in 0..10_000 {
            address.insert_str(0, "blob:");
        }
        let url = Url::parse(&address).expect("the address is a URL");
        assert!(!url.origin().is_tuple());
        assert_eq!(url.origin().ascii_serialization(), "null");
    }

    /// The same address, read through the check that decides whether an
    /// endpoint belongs to the issuer.
    #[test]
    fn a_nested_blob_endpoint_is_not_the_issuer() {
        let issuer = Url::parse("https://issuer.example/").expect("the issuer is a URL");
        assert!(!same_origin("blob:blob:https://issuer.example/", &issuer));
    }

    /// A fake authorization server, so the whole flow can be tried without a
    /// network and without a real account.
    mod fake_server {
        use std::collections::HashMap;
        use std::sync::{Arc, Mutex};

        use axum::extract::{Form, State};
        use axum::routing::{get, post};
        use axum::{Json, Router};
        use serde_json::json;
        use tokio::net::TcpListener;

        #[derive(Clone)]
        pub struct FakeState {
            pub base: String,
            pub token_requests: Arc<Mutex<Vec<HashMap<String, String>>>>,
        }

        async fn protected_resource(State(state): State<FakeState>) -> Json<serde_json::Value> {
            Json(json!({ "authorization_servers": [state.base] }))
        }

        async fn authorization_server(State(state): State<FakeState>) -> Json<serde_json::Value> {
            Json(json!({
                "issuer": state.base,
                "authorization_endpoint": format!("{}/authorize", state.base),
                "token_endpoint": format!("{}/token", state.base),
                "registration_endpoint": format!("{}/register", state.base),
                "scopes_supported": ["mcp"],
                "code_challenge_methods_supported": ["S256"],
            }))
        }

        async fn register() -> Json<serde_json::Value> {
            Json(json!({ "client_id": "test-client" }))
        }

        async fn token(
            State(state): State<FakeState>,
            Form(form): Form<HashMap<String, String>>,
        ) -> Json<serde_json::Value> {
            state
                .token_requests
                .lock()
                .expect("the lock")
                .push(form.clone());
            Json(json!({
                "access_token": "test-access-token",
                "refresh_token": "test-refresh-token",
                "token_type": "Bearer",
                "expires_in": 3600,
            }))
        }

        /// Start the fake server and return its base address.
        pub async fn start() -> (String, Arc<Mutex<Vec<HashMap<String, String>>>>) {
            let listener = TcpListener::bind("127.0.0.1:0")
                .await
                .expect("the fake server binds");
            let address = listener.local_addr().expect("the address");
            let base = format!("http://{address}");
            let token_requests = Arc::new(Mutex::new(Vec::new()));
            let state = FakeState {
                base: base.clone(),
                token_requests: token_requests.clone(),
            };
            let app = Router::new()
                .route(
                    "/.well-known/oauth-protected-resource",
                    get(protected_resource),
                )
                .route(
                    "/.well-known/oauth-authorization-server",
                    get(authorization_server),
                )
                .route("/register", post(register))
                .route("/token", post(token))
                .with_state(state);
            tokio::spawn(async move {
                let _ = axum::serve(listener, app).await;
            });
            (base, token_requests)
        }

        /// Start a server that publishes nothing about authorization.
        pub async fn start_without_metadata() -> String {
            let listener = TcpListener::bind("127.0.0.1:0")
                .await
                .expect("the fake server binds");
            let address = listener.local_addr().expect("the address");
            let app = Router::new().fallback(|| async { "not found" });
            tokio::spawn(async move {
                let _ = axum::serve(listener, app).await;
            });
            format!("http://{address}")
        }
    }

    #[tokio::test]
    async fn the_flow_registers_the_client_and_asks_for_a_code() {
        use std::collections::HashMap;

        let (base, requests) = fake_server::start().await;
        let client = OAuthClient::new();

        let pending = client
            .start(
                &format!("{base}/mcp"),
                "XELOXY",
                "http://127.0.0.1:9999/callback",
                Some("mcp"),
            )
            .await
            .expect("the sign-in starts");

        assert_eq!(pending.client_id, "test-client");
        assert_eq!(pending.token_endpoint, format!("{base}/token"));

        let url = Url::parse(&pending.authorization_url).expect("the sign-in URL");
        let pairs: HashMap<String, String> = url
            .query_pairs()
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        assert_eq!(pairs.get("response_type").map(String::as_str), Some("code"));
        assert_eq!(
            pairs.get("client_id").map(String::as_str),
            Some("test-client")
        );
        assert_eq!(
            pairs.get("code_challenge_method").map(String::as_str),
            Some("S256")
        );
        assert_eq!(pairs.get("state"), Some(&pending.state));
        assert_eq!(
            pairs.get("code_challenge").map(String::as_str),
            Some(code_challenge(&pending.code_verifier).as_str())
        );
        assert_eq!(
            pairs.get("resource").map(String::as_str),
            Some(format!("{base}/mcp").as_str())
        );

        let tokens = client
            .exchange(&pending, "the-code")
            .await
            .expect("the code is traded");
        assert_eq!(tokens.access_token, "test-access-token");
        assert_eq!(tokens.refresh_token.as_deref(), Some("test-refresh-token"));
        assert_eq!(tokens.token_type, "Bearer");

        let sent = requests.lock().expect("the lock").clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(
            sent[0].get("grant_type").map(String::as_str),
            Some("authorization_code")
        );
        assert_eq!(sent[0].get("code").map(String::as_str), Some("the-code"));
        assert_eq!(sent[0].get("code_verifier"), Some(&pending.code_verifier));
    }

    #[tokio::test]
    async fn a_refresh_token_buys_a_new_access_token() {
        let (base, requests) = fake_server::start().await;
        let client = OAuthClient::new();

        let pending = client
            .start(
                &format!("{base}/mcp"),
                "XELOXY",
                "http://127.0.0.1:9999/callback",
                None,
            )
            .await
            .expect("the sign-in starts");

        let tokens = client
            .refresh(&pending, "test-refresh-token")
            .await
            .expect("the refresh works");
        assert_eq!(tokens.access_token, "test-access-token");

        let sent = requests.lock().expect("the lock").clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(
            sent[0].get("grant_type").map(String::as_str),
            Some("refresh_token")
        );
        assert_eq!(
            sent[0].get("refresh_token").map(String::as_str),
            Some("test-refresh-token")
        );
    }

    #[tokio::test]
    async fn a_server_without_metadata_cannot_be_signed_in_to() {
        let base = fake_server::start_without_metadata().await;
        let client = OAuthClient::new();
        let error = client
            .discover(&format!("{base}/mcp"))
            .await
            .expect_err("the server publishes nothing");
        assert!(error.to_string().contains("did not publish"));
    }
}
