//! End-to-end tests for the Slack connector against the mock Slack service.
//!
//! These tests never touch the real Slack API and never need a workspace.

use xeloxy_security::PermissionSet;

use crate::slack::api::SlackClient;
use crate::slack::mock::MockSlack;
use crate::slack::oauth::SlackOAuthConfig;
use crate::slack::scopes;
use crate::slack::store::{SlackToken, SlackTokenStore};
use crate::slack::{SlackConnector, SlackError, SlackOperation, SlackPolicy};
use crate::test_support::fixture_slack_token;

fn token_from(response: &crate::slack::oauth::SlackTokenResponse) -> SlackToken {
    SlackToken {
        access_token: response.access_token.clone().expect("access token"),
        refresh_token: None,
        token_type: response.token_type.clone().unwrap_or_else(|| "bot".into()),
        scopes: scopes::parse_scope_string(response.scope.as_deref().unwrap_or_default()),
        workspace_id: response
            .team
            .as_ref()
            .map(|t| t.id.clone())
            .unwrap_or_else(|| "T-MOCK".into()),
        workspace_name: response
            .team
            .as_ref()
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "Mock Workspace".into()),
        app_id: response.app_id.clone(),
        bot_user_id: response.bot_user_id.clone(),
        authed_user_id: response.authed_user.as_ref().map(|u| u.id.clone()),
        connected_at: chrono::Utc::now(),
        last_sync: None,
    }
}

#[tokio::test]
async fn oauth_exchange_returns_a_usable_installation() {
    let mock = MockSlack::start().await;
    let token = fixture_slack_token();
    mock.state.add_oauth_code("code-123", &token);

    let config = SlackOAuthConfig::new("123.456", "client-secret", "http://127.0.0.1/callback")
        .with_oauth_base(mock.oauth_base())
        .with_api_base(mock.base_url.clone());

    let response = config
        .exchange_code("code-123")
        .await
        .expect("exchange should succeed");

    assert!(response.ok);
    assert_eq!(response.access_token.as_deref(), Some(token.as_str()));
    assert_eq!(response.team.as_ref().unwrap().name, "Mock Workspace");
    assert!(scopes::scope_allows(
        &scopes::parse_scope_string(response.scope.as_deref().unwrap()),
        "channels:read"
    ));
}

#[tokio::test]
async fn oauth_exchange_reports_a_bad_code() {
    let mock = MockSlack::start().await;
    let config = SlackOAuthConfig::new("123.456", "client-secret", "http://127.0.0.1/callback")
        .with_oauth_base(mock.oauth_base());

    let err = config
        .exchange_code("nope")
        .await
        .expect_err("the mock rejects unknown codes");
    match err {
        crate::slack::oauth::SlackOAuthError::Api(code) => assert_eq!(code, "invalid_code"),
        other => panic!("unexpected error: {other}"),
    }
}

#[tokio::test]
async fn connector_lists_channels_through_the_mock() {
    let mock = MockSlack::start().await;
    let token = fixture_slack_token();
    let connector = SlackConnector::new(
        SlackClient::new(mock.base_url.clone(), token.clone()),
        SlackToken {
            access_token: token,
            refresh_token: None,
            token_type: "bot".into(),
            scopes: vec![
                "channels:read".into(),
                "channels:history".into(),
                "users:read".into(),
                "team:read".into(),
            ],
            workspace_id: "T-MOCK".into(),
            workspace_name: "Mock Workspace".into(),
            app_id: None,
            bot_user_id: None,
            authed_user_id: None,
            connected_at: chrono::Utc::now(),
            last_sync: None,
        },
        SlackPolicy::for_connected_workspace(),
    );

    let channels = connector
        .list_channels(10)
        .await
        .expect("listing channels should succeed");
    assert_eq!(channels.len(), 1);
    assert_eq!(channels[0].name, "general");

    let history = connector
        .channel_history("C100", 10)
        .await
        .expect("reading history should succeed");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].text, "hello from the mock");

    let user = connector
        .lookup_user("U100")
        .await
        .expect("looking up a user should succeed");
    assert_eq!(user.name, "sajjad");
}

#[tokio::test]
async fn a_missing_scope_blocks_the_operation_before_the_network_call() {
    let mock = MockSlack::start().await;
    let token = fixture_slack_token();
    let connector = SlackConnector::new(
        SlackClient::new(mock.base_url.clone(), token.clone()),
        SlackToken {
            access_token: token,
            refresh_token: None,
            token_type: "bot".into(),
            scopes: vec!["channels:read".into()],
            workspace_id: "T-MOCK".into(),
            workspace_name: "Mock Workspace".into(),
            app_id: None,
            bot_user_id: None,
            authed_user_id: None,
            connected_at: chrono::Utc::now(),
            last_sync: None,
        },
        SlackPolicy::for_connected_workspace(),
    );

    let err = connector
        .channel_history("C100", 10)
        .await
        .expect_err("channels:history was never granted");
    match err {
        SlackError::ScopeMissing { required, .. } => assert_eq!(required, "channels:history"),
        other => panic!("unexpected error: {other}"),
    }
}

#[tokio::test]
async fn posting_a_message_needs_approval_and_then_succeeds() {
    let mock = MockSlack::start().await;
    let token = fixture_slack_token();
    let mut connector = SlackConnector::new(
        SlackClient::new(mock.base_url.clone(), token.clone()),
        SlackToken {
            access_token: token,
            refresh_token: None,
            token_type: "bot".into(),
            scopes: vec!["channels:read".into(), "chat:write".into()],
            workspace_id: "T-MOCK".into(),
            workspace_name: "Mock Workspace".into(),
            app_id: None,
            bot_user_id: None,
            authed_user_id: None,
            connected_at: chrono::Utc::now(),
            last_sync: None,
        },
        SlackPolicy::for_connected_workspace(),
    );

    let err = connector
        .post_message("C100", "hello", None)
        .await
        .expect_err("posting needs an approval");
    match err {
        SlackError::ApprovalRequired { operation, .. } => {
            assert_eq!(operation, SlackOperation::PostMessage)
        }
        other => panic!("unexpected error: {other}"),
    }
    assert!(mock.state.posted_messages().is_empty());

    connector.policy_mut().approve(SlackOperation::PostMessage);
    let message = connector
        .post_message("C100", "hello", None)
        .await
        .expect("posting should succeed once approved");
    assert_eq!(message.text, "hello");

    let posted = mock.state.posted_messages();
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].channel, "C100");
    assert_eq!(posted[0].text, "hello");
}

#[tokio::test]
async fn uploading_a_file_needs_approval_and_then_succeeds() {
    let mock = MockSlack::start().await;
    let token = fixture_slack_token();
    let mut connector = SlackConnector::new(
        SlackClient::new(mock.base_url.clone(), token.clone()),
        SlackToken {
            access_token: token,
            refresh_token: None,
            token_type: "bot".into(),
            scopes: vec!["files:write".into()],
            workspace_id: "T-MOCK".into(),
            workspace_name: "Mock Workspace".into(),
            app_id: None,
            bot_user_id: None,
            authed_user_id: None,
            connected_at: chrono::Utc::now(),
            last_sync: None,
        },
        SlackPolicy::for_connected_workspace(),
    );

    let err = connector
        .upload_file("C100", "report.txt", "text/plain", b"hello".to_vec())
        .await
        .expect_err("uploading needs an approval");
    assert!(matches!(err, SlackError::ApprovalRequired { .. }));

    connector.policy_mut().approve(SlackOperation::UploadFile);
    let file = connector
        .upload_file("C100", "report.txt", "text/plain", b"hello".to_vec())
        .await
        .expect("upload should succeed once approved");
    assert_eq!(file.name, "report.txt");

    let uploaded = mock.state.uploaded_files();
    assert_eq!(uploaded.len(), 1);
    assert_eq!(uploaded[0].size, 5);
}

#[tokio::test]
async fn a_denied_connector_permission_blocks_every_operation() {
    let mock = MockSlack::start().await;
    let mut permissions = PermissionSet::default_agent();
    permissions.refuse(xeloxy_security::Capability::Connector);

    let token = fixture_slack_token();
    let connector = SlackConnector::new(
        SlackClient::new(mock.base_url.clone(), token.clone()),
        SlackToken {
            access_token: token,
            refresh_token: None,
            token_type: "bot".into(),
            scopes: vec!["channels:read".into()],
            workspace_id: "T-MOCK".into(),
            workspace_name: "Mock Workspace".into(),
            app_id: None,
            bot_user_id: None,
            authed_user_id: None,
            connected_at: chrono::Utc::now(),
            last_sync: None,
        },
        SlackPolicy::new(permissions),
    );

    let err = connector
        .list_channels(10)
        .await
        .expect_err("the connector is denied");
    assert!(matches!(err, SlackError::PermissionDenied(_)));
}

#[tokio::test]
async fn a_request_without_a_token_is_rejected_by_the_service() {
    let mock = MockSlack::start().await;
    let connector = SlackConnector::new(
        SlackClient::new(mock.base_url.clone(), ""),
        SlackToken {
            access_token: String::new(),
            refresh_token: None,
            token_type: "bot".into(),
            scopes: vec!["channels:read".into()],
            workspace_id: "T-MOCK".into(),
            workspace_name: "Mock Workspace".into(),
            app_id: None,
            bot_user_id: None,
            authed_user_id: None,
            connected_at: chrono::Utc::now(),
            last_sync: None,
        },
        SlackPolicy::for_connected_workspace(),
    );

    let err = connector
        .list_channels(10)
        .await
        .expect_err("the mock rejects unauthenticated requests");
    match err {
        SlackError::Api(api) => {
            assert!(api.to_string().contains("invalid_auth"));
        }
        other => panic!("unexpected error: {other}"),
    }
}

#[tokio::test]
async fn revoking_a_token_is_recorded_by_the_service() {
    let mock = MockSlack::start().await;
    let config = SlackOAuthConfig::new("123.456", "client-secret", "http://127.0.0.1/callback")
        .with_api_base(mock.base_url.clone());

    let token = fixture_slack_token();
    config.revoke(&token).await.expect("revoke should succeed");

    let revoked = mock.state.revoked_tokens();
    assert_eq!(revoked.len(), 1);
    assert_eq!(revoked[0], token);
}

#[cfg(windows)]
#[tokio::test]
async fn a_token_survives_a_vault_round_trip() {
    let mock = MockSlack::start().await;
    let fixture = fixture_slack_token();
    mock.state.add_oauth_code("code-abc", &fixture);

    let config = SlackOAuthConfig::new("123.456", "client-secret", "http://127.0.0.1/callback")
        .with_oauth_base(mock.oauth_base());
    let response = config.exchange_code("code-abc").await.expect("exchange");
    let token = token_from(&response);

    // The vault is machine-global: vault-touching tests run one at a time.
    // The guard is taken after the last await so it is never held across
    // one.
    let _vault = crate::test_support::vault_guard();
    // A temporary index directory and a vault that removes its own entries
    // keep this test out of the real profile and out of the way of other
    // runs, even when the test fails halfway through.
    let index_dir = tempfile::tempdir().expect("a temporary index directory");
    let vault = xeloxy_security::test_support::test_vault("slack-rt", index_dir.path());
    let store = SlackTokenStore::with_vault(vault);
    store.save(&token).expect("save");
    let loaded = store.load("T-MOCK").expect("load");
    assert_eq!(loaded.access_token, token.access_token);
    assert_eq!(loaded.workspace_name, "Mock Workspace");
    assert!(loaded.scopes.contains(&"channels:read".to_string()));

    store.touch_last_sync("T-MOCK").expect("touch");
    let touched = store.load("T-MOCK").expect("load after touch");
    assert!(touched.last_sync.is_some());

    assert!(store.delete("T-MOCK").expect("delete"));
}
