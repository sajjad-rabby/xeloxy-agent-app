//! Router crate tests: catalog coverage, classification, scoring and failover.

use xeloxy_core::{
    ApiStyle, CostTier, HealthReport, HealthState, ModelDefinition, ProviderDefinition,
    ProviderKind, TaskClass,
};

use crate::catalog::{catalog_summary, default_catalog, default_models, is_placeholder_base_url};
use crate::classify::classify;
use crate::failover::{build_failover_plan, is_retryable_status};
use crate::registry::ProviderRegistry;
use crate::router::Router;
use crate::score::score_model;

fn provider(id: &str, priority: u8, local: bool, voice: bool) -> ProviderDefinition {
    ProviderDefinition {
        id: id.to_string(),
        name: id.to_string(),
        kind: if local {
            ProviderKind::Local
        } else {
            ProviderKind::Cloud
        },
        base_url: format!("https://api.{id}.example.com/v1"),
        env_key: None,
        api_style: ApiStyle::OpenAiCompatible,
        docs_url: None,
        priority,
        tags: Vec::new(),
        supports_vision: false,
        supports_tools: true,
        supports_streaming: true,
        local,
        voice_capable: voice,
    }
}

fn model(
    id: &str,
    provider_id: &str,
    ttft_ms: u32,
    tier: CostTier,
    local: bool,
) -> ModelDefinition {
    ModelDefinition {
        id: id.to_string(),
        provider_id: provider_id.to_string(),
        model: id.split('/').next_back().unwrap_or(id).to_string(),
        display_name: id.to_string(),
        context_window: 32_000,
        cost_tier: tier,
        ttft_ms,
        capabilities: vec![TaskClass::DeepCoding, TaskClass::FastToolCall],
        effort_levels: Vec::new(),
        voice_capable: false,
        tts_capable: false,
        stt_capable: false,
        local,
    }
}

fn health(state: HealthState) -> HealthReport {
    HealthReport {
        provider_id: "p".into(),
        state,
        latency_ms: Some(50),
        checked_at_ms: 0,
        detail: None,
    }
}

#[test]
fn catalog_has_at_least_75_providers() {
    let catalog = default_catalog();
    assert!(
        catalog.len() >= 75,
        "expected 75+ providers, found {}",
        catalog.len()
    );
}

#[test]
fn priority_providers_are_pre_wired() {
    let catalog = default_catalog();
    let by_id = |id: &str| catalog.iter().find(|p| p.id == id).expect("provider");

    assert_eq!(by_id("nvidia-nim").priority, 1);
    assert_eq!(by_id("minimax").priority, 2);
    assert_eq!(by_id("ollama").priority, 3);
    assert_eq!(by_id("laya-lai").priority, 4);

    assert_eq!(
        by_id("nvidia-nim").env_key.as_deref(),
        Some("NVIDIA_API_KEY")
    );
    assert_eq!(by_id("minimax").env_key.as_deref(), Some("MINIMAX_API_KEY"));
    assert!(by_id("ollama").local);
    assert!(by_id("laya-lai").local);
    assert!(by_id("nvidia-nim").voice_capable);
    assert!(by_id("minimax").voice_capable);
}

#[test]
fn catalog_is_sorted_by_priority() {
    let catalog = default_catalog();
    let priorities: Vec<u8> = catalog.iter().map(|p| p.priority).collect();
    let mut sorted = priorities.clone();
    sorted.sort_unstable();
    assert_eq!(priorities, sorted);
}

#[test]
fn catalog_summary_matches_catalog() {
    let summary = catalog_summary();
    assert_eq!(summary.len(), default_catalog().len());
    assert!(summary.iter().any(|(_, _, local)| *local));
}

#[test]
fn default_models_include_a_fast_voice_model() {
    let models = default_models();
    assert!(models.iter().any(|m| m.voice_capable && m.ttft_ms <= 150));
    assert!(models.iter().any(|m| m.local));
    assert!(models.iter().any(|m| m.provider_id == "nvidia-nim"));
    assert!(models.iter().any(|m| m.provider_id == "minimax"));
}

#[test]
fn classifier_maps_representative_prompts() {
    assert_eq!(
        classify("fix this rust borrow checker error"),
        TaskClass::DeepCoding
    );
    assert_eq!(
        classify("```rust\nfn main() {}\n```"),
        TaskClass::DeepCoding
    );
    assert_eq!(
        classify("speak this out loud to me"),
        TaskClass::VoiceConversation
    );
    assert_eq!(
        classify("design the system architecture for the router"),
        TaskClass::ArchitecturePlanning
    );
    assert_eq!(
        classify("analyze this screenshot of the dashboard"),
        TaskClass::VisionAnalysis
    );
    assert_eq!(
        classify("write a blog post about agents"),
        TaskClass::CreativeContent
    );
    assert_eq!(
        classify("remember that the deploy key rotates weekly"),
        TaskClass::BackgroundMemory
    );
    assert_eq!(
        classify("search the web for rust 1.99 release notes"),
        TaskClass::FastToolCall
    );
}

#[test]
fn classifier_is_fast_on_large_prompts() {
    let big = "please refactor this code ".repeat(500);
    let started = std::time::Instant::now();
    let _ = classify(&big);
    assert!(
        started.elapsed().as_millis() < 50,
        "classifier must stay fast"
    );
}

#[test]
fn scoring_prefers_capable_healthy_fast_models() {
    let good = model("p/good", "p", 100, CostTier::Low, false);
    let slow = model("p/slow", "p", 2000, CostTier::High, false);
    let healthy = health(HealthState::Healthy);
    let unhealthy = health(HealthState::Unhealthy);

    let good_score = score_model(&good, TaskClass::DeepCoding, &healthy);
    let slow_score = score_model(&slow, TaskClass::DeepCoding, &healthy);
    let broken_score = score_model(&good, TaskClass::DeepCoding, &unhealthy);

    assert!(good_score > slow_score);
    assert!(good_score > broken_score);
}

#[test]
fn scoring_prefers_local_models() {
    let remote = model("p/remote", "p", 200, CostTier::Low, false);
    let local = model("p/local", "p", 200, CostTier::Low, true);
    let healthy = health(HealthState::Healthy);
    assert!(
        score_model(&local, TaskClass::DeepCoding, &healthy)
            > score_model(&remote, TaskClass::DeepCoding, &healthy)
    );
}

#[test]
fn scoring_penalises_incapable_models() {
    let capable = model("p/a", "p", 100, CostTier::Low, false);
    let mut incapable = capable.clone();
    incapable.capabilities = vec![TaskClass::CreativeContent];
    let healthy = health(HealthState::Healthy);
    assert!(
        score_model(&capable, TaskClass::DeepCoding, &healthy)
            > score_model(&incapable, TaskClass::DeepCoding, &healthy)
    );
}

#[test]
fn router_picks_the_best_connected_model() {
    let mut registry = ProviderRegistry::new();
    registry.register_provider(provider("fast", 1, false, false));
    registry.register_provider(provider("slow", 2, false, false));
    registry.set_connected("fast", true);
    registry.set_connected("slow", true);
    registry.register_model(model("fast/flash", "fast", 100, CostTier::Low, false));
    registry.register_model(model("slow/thinker", "slow", 3000, CostTier::High, false));

    let router = Router::new(registry);
    let decision = router.route("fix the bug in this module").expect("route");
    assert_eq!(decision.model.id, "fast/flash");
    assert_eq!(decision.task, TaskClass::DeepCoding);
    assert!(!decision.alternatives.is_empty());
    assert!(decision.rationale.contains("DeepCoding"));
}

#[test]
fn router_errors_when_nothing_is_connected() {
    let router = Router::new(ProviderRegistry::new());
    let err = router.route("hello").expect_err("must fail");
    assert!(matches!(err, xeloxy_core::XeloxyError::NoModelForTask(_)));
}

#[test]
fn retryable_statuses_are_recognised() {
    // A rejected credential and an exhausted balance are not transient:
    // trying the same provider again cannot fix either one.
    for status in [401, 402] {
        assert!(
            !is_retryable_status(status),
            "{status} must not be retried against the same provider"
        );
    }
    for status in [408, 425, 429, 500, 502, 503] {
        assert!(is_retryable_status(status), "{status} should be retryable");
    }
    for status in [200, 201, 204, 400, 404, 422] {
        assert!(
            !is_retryable_status(status),
            "{status} should not be retryable"
        );
    }
}

#[test]
fn failover_plan_is_ordered_and_skips_disconnected_providers() {
    let mut registry = ProviderRegistry::new();
    registry.register_provider(provider("a", 1, false, false));
    registry.register_provider(provider("b", 2, false, false));
    registry.register_provider(provider("c", 3, false, false));
    registry.set_connected("a", true);
    registry.set_connected("b", false);
    registry.set_connected("c", true);
    registry.register_model(model("a/one", "a", 100, CostTier::Low, false));
    registry.register_model(model("b/two", "b", 50, CostTier::Free, false));
    registry.register_model(model("c/three", "c", 900, CostTier::Medium, false));

    let plan = build_failover_plan(&registry, TaskClass::DeepCoding);
    assert_eq!(plan.len(), 2);
    assert_eq!(plan[0], ("a".to_string(), "a/one".to_string()));
    assert!(!plan.iter().any(|(provider, _)| provider == "b"));
}

#[test]
fn registry_connect_disconnect_and_health() {
    let mut registry = ProviderRegistry::new();
    registry.register_provider(provider("x", 1, false, false));

    let connected = registry
        .connect("x", Some("secret-key-value".into()))
        .expect("connect");
    assert!(connected.connected);
    assert!(connected.masked_key.is_some());
    assert!(!connected
        .masked_key
        .as_deref()
        .unwrap()
        .contains("secret-key-value"));

    registry.set_health(HealthReport {
        provider_id: "x".into(),
        state: HealthState::Healthy,
        latency_ms: Some(42),
        checked_at_ms: 1,
        detail: None,
    });
    assert_eq!(
        registry.health("x").map(|h| h.state),
        Some(HealthState::Healthy)
    );

    registry.disconnect("x").expect("disconnect");
    assert!(!registry.is_connected("x"));
    assert!(registry.health_or_unknown("x").state == HealthState::Unknown);
}

#[test]
fn registry_connect_unknown_provider_fails() {
    let mut registry = ProviderRegistry::new();
    assert!(registry.connect("nope", None).is_err());
}

#[test]
fn a_provider_key_is_resolved_from_its_vault_entry() {
    let mut registry = ProviderRegistry::new();
    // Two catalogue providers share the NVIDIA key, so both are resolved.
    let expected = registry
        .catalog()
        .iter()
        .filter(|def| def.env_key.as_deref() == Some("NVIDIA_API_KEY"))
        .count();
    assert!(expected >= 1, "the catalogue has no NVIDIA provider");

    let resolved = registry.resolve_credentials(|entry| {
        if entry == "provider/NVIDIA_API_KEY" {
            Some("nvapi-secret-value".to_string())
        } else {
            None
        }
    });

    assert_eq!(resolved, expected);
    assert!(registry.is_connected("nvidia-nim"));
    assert_eq!(
        registry.api_key("nvidia-nim").as_deref(),
        Some("nvapi-secret-value")
    );

    // The key is only ever shown masked.
    let view = registry
        .providers()
        .into_iter()
        .find(|p| p.definition.id == "nvidia-nim")
        .expect("the provider view");
    let masked = view.masked_key.expect("a masked key");
    assert!(!masked.contains("nvapi-secret-value"), "got {masked}");
}

#[test]
fn providers_that_share_a_credential_are_connected_and_disconnected_as_one_family() {
    let mut registry = ProviderRegistry::new();
    let family = registry.credential_family("nvidia-nim");
    assert!(family.contains(&"nvidia-nim".to_string()));
    assert!(family.contains(&"nvidia-riva".to_string()));

    registry
        .connect_family("nvidia-nim", Some("shared-nvidia-key".to_string()))
        .expect("the family connects");
    assert!(registry.is_connected("nvidia-nim"));
    assert!(registry.is_connected("nvidia-riva"));

    registry
        .disconnect_family("nvidia-nim")
        .expect("the family disconnects");
    assert!(!registry.is_connected("nvidia-nim"));
    assert!(!registry.is_connected("nvidia-riva"));
}

#[test]
fn a_provider_without_a_stored_key_is_left_alone() {
    let mut registry = ProviderRegistry::new();
    let mut definition = provider("nvidia-nim", 1, false, false);
    definition.env_key = Some("NVIDIA_API_KEY".to_string());
    registry.register_provider(definition);

    let resolved = registry.resolve_credentials(|_| None);

    assert_eq!(resolved, 0);
    assert!(!registry.is_connected("nvidia-nim"));
    assert!(registry.api_key("nvidia-nim").is_none());
}

#[test]
fn an_empty_stored_key_is_not_treated_as_a_credential() {
    let mut registry = ProviderRegistry::new();
    let mut definition = provider("nvidia-nim", 1, false, false);
    definition.env_key = Some("NVIDIA_API_KEY".to_string());
    registry.register_provider(definition);

    let resolved = registry.resolve_credentials(|_| Some("   ".to_string()));

    assert_eq!(resolved, 0);
    assert!(!registry.is_connected("nvidia-nim"));
}

#[test]
fn the_credential_name_follows_the_migration_convention() {
    assert_eq!(
        crate::registry::credential_name("NVIDIA_API_KEY"),
        "provider/NVIDIA_API_KEY"
    );
}

#[test]
fn connected_models_only_lists_connected_providers() {
    let mut registry = ProviderRegistry::new();
    registry.register_provider(provider("a", 1, false, false));
    registry.register_provider(provider("b", 2, false, false));
    registry.set_connected("a", true);
    registry.register_model(model("a/one", "a", 100, CostTier::Low, false));
    registry.register_model(model("b/two", "b", 100, CostTier::Low, false));

    let connected = registry.connected_models();
    assert_eq!(connected.len(), 1);
    assert_eq!(connected[0].provider_id, "a");
}

// --- Live NVIDIA NIM test ------------------------------------------------
//
// Ignored by default: it needs the `provider/NVIDIA_API_KEY` credential in
// the vault and a network connection. Run it explicitly with:
//
//   cargo test -p xeloxy-router -- --ignored --nocapture
//
// The credential is read from the vault and is never printed.

#[tokio::test]
#[ignore = "live: needs the NVIDIA_API_KEY credential in the vault and network access"]
async fn live_nvidia_nim_answers_a_real_prompt() {
    use xeloxy_core::ChatMessage;
    use xeloxy_security::vault::CredentialVault;

    let Ok(secret) = CredentialVault::new().load("provider/NVIDIA_API_KEY") else {
        println!("skipped: no `provider/NVIDIA_API_KEY` credential in the vault");
        return;
    };
    let key = secret.expose().to_string();

    let def = default_catalog()
        .into_iter()
        .find(|def| def.id == "nvidia-nim")
        .expect("the catalog holds nvidia-nim");

    let health = crate::health::HealthChecker::new()
        .probe(&def, Some(&key))
        .await;
    println!(
        "probe: {:?} in {:?} ms, detail {:?}",
        health.state, health.latency_ms, health.detail
    );
    assert_eq!(
        health.state,
        HealthState::Healthy,
        "the live probe failed: {:?}",
        health.detail
    );

    let client = crate::client::ProviderClient::new(&def, Some(key));
    let (text, observation) = client
        .chat_observed(
            "nvidia/nemotron-3.5-lightning-30b-a3b",
            &[ChatMessage::user("Reply with the single word: ready.")],
            0.2,
            16,
            None,
        )
        .await
        .expect("the live chat call failed");

    println!(
        "chat: {} ms, tokens prompt={} completion={} total={}",
        observation.latency_ms,
        observation.prompt_tokens,
        observation.completion_tokens,
        observation.total_tokens
    );
    assert!(!text.trim().is_empty(), "the provider returned no text");
    println!("reply: {}", text.trim());
}

#[test]
fn the_catalogue_placeholder_templates_are_recognised() {
    for base in [
        "https://YOUR-RESOURCE.openai.azure.com/openai",
        "https://your-workspace.cloud.databricks.com/serving-endpoints",
        "https://api.cloudflare.com/client/v4/accounts/ACCOUNT/ai/run",
        "https://{resource}.openai.azure.com/openai",
    ] {
        assert!(is_placeholder_base_url(base), "{base} is a template");
    }
    for base in [
        "https://api.openai.com/v1",
        "https://my-resource.openai.azure.com/openai",
        "https://acme.cloud.databricks.com/serving-endpoints",
        "https://api.cloudflare.com/client/v4/accounts/0123abcd/ai/run",
        "http://localhost:11434/v1",
        "local://kokoro",
    ] {
        assert!(!is_placeholder_base_url(base), "{base} is a real endpoint");
    }
    // The shipped catalogue's templates are exactly the three known ones.
    let catalog = default_catalog();
    let placeholders: Vec<&str> = catalog
        .iter()
        .filter(|def| is_placeholder_base_url(&def.base_url))
        .map(|def| def.id.as_str())
        .collect();
    assert_eq!(placeholders, ["azure-openai", "cloudflare", "databricks"]);
}

#[test]
fn a_placeholder_provider_cannot_be_connected() {
    let mut registry = ProviderRegistry::new();
    for id in ["azure-openai", "cloudflare", "databricks"] {
        let error = registry
            .connect(id, Some("real-key".to_string()))
            .expect_err("a placeholder must refuse to connect");
        assert!(
            error.to_string().contains("placeholder"),
            "clear error for {id}: {error}"
        );
        assert!(!registry.is_connected(id));
        registry.set_connected(id, true);
        assert!(
            !registry.is_connected(id),
            "set_connected must not bypass {id}"
        );
    }
}

#[test]
fn a_placeholder_provider_never_auto_connects_from_the_environment() {
    const KEY: &str = "XELOXY_TEST_PLACEHOLDER_AUTO_CONNECT_KEY";
    std::env::set_var(KEY, "real-key-value");

    let mut placeholder = provider("placeholder-env", 1, false, false);
    placeholder.base_url = "https://YOUR-RESOURCE.openai.azure.com/openai".to_string();
    placeholder.env_key = Some(KEY.to_string());

    let mut real = provider("real-env", 2, false, false);
    real.env_key = Some(KEY.to_string());

    let registry = ProviderRegistry::with_catalog(vec![placeholder, real], Vec::new());
    assert!(
        !registry.is_connected("placeholder-env"),
        "an env key must not auto-connect a template host"
    );
    assert!(
        registry.is_connected("real-env"),
        "the same env key still auto-connects a real endpoint"
    );

    // Registering later follows the same rule, and vault resolution (which
    // goes through `connect`) cannot connect it either.
    let mut registry = registry;
    let mut late = provider("placeholder-late", 3, false, false);
    late.base_url = "https://your-workspace.cloud.databricks.com/serving-endpoints".to_string();
    late.env_key = Some(KEY.to_string());
    registry.register_provider(late);
    assert!(!registry.is_connected("placeholder-late"));

    std::env::remove_var(KEY);
}
