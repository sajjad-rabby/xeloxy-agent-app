//! Usage, spend and budget accounting.
//!
//! Every provider call is recorded: how many tokens it used, how long it
//! took, how long the first token took, what it cost and how it ended. The
//! ledger is persisted so the numbers survive a restart, and budgets turn
//! those numbers into alerts before a call is made rather than after the
//! money is already spent.
//!
//! Spend is an estimate. A model whose price is not known is reported as
//! unpriced, never as free.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError};

/// How many records the ledger keeps in memory.
const MAX_RECORDS: usize = 5_000;

/// The price of a model, in US dollars per million tokens.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ModelPrice {
    pub input_per_million: f64,
    pub output_per_million: f64,
}

impl ModelPrice {
    /// The cost of a call, in US dollars.
    pub fn cost(&self, prompt_tokens: u64, completion_tokens: u64) -> f64 {
        let input = prompt_tokens as f64 / 1_000_000.0 * self.input_per_million;
        let output = completion_tokens as f64 / 1_000_000.0 * self.output_per_million;
        input + output
    }
}

/// The list prices XELOXY knows about.
///
/// These are published list prices captured on the date below. They are an
/// estimate of what a call costs, not an invoice, and a provider that
/// changes its prices will make the estimate wrong. The table can be
/// overridden in `config/pricing.json`, and a model that is not listed at
/// all is reported as unpriced rather than as free.
pub const PRICES_CAPTURED_ON: &str = "2026-01-15";

/// The built-in price table, keyed by `<provider_id>/<api model name>`.
///
/// The model name is the one the provider is actually called with, so the
/// lookup matches what the request carried.
const BUILTIN_PRICES: &[(&str, ModelPrice)] = &[
    ("openai/gpt-4o", price(2.50, 10.00)),
    ("openai/gpt-4o-mini", price(0.15, 0.60)),
    ("anthropic/claude-sonnet-4-5", price(3.00, 15.00)),
    ("anthropic/claude-haiku-4-5", price(0.80, 4.00)),
    ("google-gemini/gemini-2.0-flash", price(0.30, 2.50)),
    ("xai/grok-4", price(3.00, 15.00)),
    ("mistral/mistral-large-latest", price(2.00, 6.00)),
    ("deepseek/deepseek-chat", price(0.27, 1.10)),
    ("groq/llama-3.3-70b-versatile", price(0.59, 0.79)),
    ("cerebras/llama-3.3-70b", price(0.85, 1.20)),
    (
        "together/meta-llama/Llama-3.3-70B-Instruct-Turbo",
        price(0.88, 0.88),
    ),
    ("meta-llama/Llama-3.3-70B-Instruct-Turbo", price(0.88, 0.88)),
    ("minimax/MiniMax-M2", price(0.30, 1.20)),
    ("minimax/MiniMax-3.1-Flash", price(0.10, 0.40)),
    // NVIDIA build endpoints are free to call with an NVIDIA key.
    (
        "nvidia-nim/nvidia/nemotron-3.5-lightning-30b-a3b",
        price(0.0, 0.0),
    ),
    ("nvidia-nim/nvidia/nemotron-3.5-bolt-e4b", price(0.0, 0.0)),
    (
        "nvidia-nim/nvidia/nemotron-3.5-super-vl-120b-a12b",
        price(0.0, 0.0),
    ),
    (
        "nvidia-nim/nvidia/nemotron-3-nano-omni-30b-a3b-reasoning",
        price(0.0, 0.0),
    ),
    // Local models cost no API money. The hardware cost is not counted here.
    ("ollama/qwen2.5-coder:7b", price(0.0, 0.0)),
    ("ollama/llama3.1:8b", price(0.0, 0.0)),
    ("laya-lai/laya-local", price(0.0, 0.0)),
];

/// Providers that run on this machine.
///
/// Their models cost no API money whatever their name, so a model that was
/// discovered at runtime is priced at zero instead of being reported as
/// unpriced. The hardware cost is not counted here.
const LOCAL_PROVIDERS: &[&str] = &[
    "ollama",
    "laya-lai",
    "lm-studio",
    "localai",
    "llamacpp",
    "jan",
    "gpt4all",
    "koboldcpp",
    "text-generation-webui",
    "llamafile",
    "oobabooga",
    "kokoro",
    "piper",
    "whisper-cpp",
    "f5-tts",
    "xtts",
    "chatterbox",
    "fish-speech",
    "cosyvoice",
    "gpt-sovits",
    "openvoice",
];

const fn price(input_per_million: f64, output_per_million: f64) -> ModelPrice {
    ModelPrice {
        input_per_million,
        output_per_million,
    }
}

/// The price of a model, if it is known.
///
/// The lookup tries the full `<provider>/<model>` id first and then the
/// bare model name, so a provider that serves a model under a different id
/// still finds the price.
pub fn builtin_price(provider_id: &str, model: &str) -> Option<ModelPrice> {
    let full = format!("{provider_id}/{model}");
    if let Some((_, price)) = BUILTIN_PRICES.iter().find(|(id, _)| *id == full) {
        return Some(*price);
    }
    if let Some((_, price)) = BUILTIN_PRICES
        .iter()
        .find(|(id, _)| id.rsplit_once('/').map(|(_, name)| name) == Some(model))
    {
        return Some(*price);
    }
    // A local runtime costs no API money, whatever the model is called.
    if LOCAL_PROVIDERS.contains(&provider_id) {
        return Some(price(0.0, 0.0));
    }
    None
}

/// How a provider call ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CallOutcome {
    Success,
    Failed,
}

/// One provider call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageRecord {
    pub provider_id: String,
    pub model_id: String,
    pub task: String,
    pub outcome: CallOutcome,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    /// Wall-clock time of the whole call.
    pub latency_ms: u64,
    /// Time to the first token, when the call streamed.
    pub ttft_ms: Option<u64>,
    /// The estimated cost in US dollars, when the model's price is known.
    pub cost_usd: Option<f64>,
    /// Unix milliseconds.
    pub at_ms: u64,
    /// The failure class, when the call failed.
    pub failure: Option<String>,
}

/// What a budget measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BudgetMetric {
    Spend,
    Tokens,
}

impl BudgetMetric {
    pub fn as_str(&self) -> &'static str {
        match self {
            BudgetMetric::Spend => "spend",
            BudgetMetric::Tokens => "tokens",
        }
    }
}

/// How long a budget covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BudgetPeriod {
    Day,
    Week,
    Month,
}

impl BudgetPeriod {
    pub fn as_str(&self) -> &'static str {
        match self {
            BudgetPeriod::Day => "day",
            BudgetPeriod::Week => "week",
            BudgetPeriod::Month => "month",
        }
    }

    /// The length of the period in milliseconds.
    pub fn length_ms(&self) -> u64 {
        match self {
            BudgetPeriod::Day => 86_400_000,
            BudgetPeriod::Week => 7 * 86_400_000,
            BudgetPeriod::Month => 30 * 86_400_000,
        }
    }
}

/// A limit on spend or tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Budget {
    pub id: String,
    /// `global` or a provider id.
    pub scope: String,
    pub metric: BudgetMetric,
    pub limit: f64,
    pub period: BudgetPeriod,
    /// Whether reaching the limit stops calls or only warns.
    pub enforce: bool,
}

impl Budget {
    /// A budget over the whole ledger.
    pub fn global(id: impl Into<String>, metric: BudgetMetric, limit: f64) -> Self {
        Self {
            id: id.into(),
            scope: "global".to_string(),
            metric,
            limit,
            period: BudgetPeriod::Month,
            enforce: false,
        }
    }
}

/// How close a budget is to its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AlertLevel {
    Ok,
    Warning,
    Exceeded,
}

impl AlertLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            AlertLevel::Ok => "ok",
            AlertLevel::Warning => "warning",
            AlertLevel::Exceeded => "exceeded",
        }
    }
}

/// The state of one budget.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BudgetAlert {
    pub budget_id: String,
    pub scope: String,
    pub metric: BudgetMetric,
    pub limit: f64,
    pub used: f64,
    /// `used / limit`, or `1.0` when the limit is zero.
    pub ratio: f64,
    pub level: AlertLevel,
    pub message: String,
}

/// Totals for one provider or one model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageGroup {
    /// The provider id or the model id.
    pub id: String,
    pub calls: u64,
    pub failures: u64,
    pub total_tokens: u64,
    pub estimated_spend_usd: Option<f64>,
    pub mean_latency_ms: u64,
}

/// Totals over a set of records.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageSummary {
    pub calls: u64,
    pub successes: u64,
    pub failures: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    /// The estimated spend, when every priced call had a known price.
    pub estimated_spend_usd: Option<f64>,
    /// Calls whose price was known.
    pub priced_calls: u64,
    /// Calls whose price was not known.
    pub unpriced_calls: u64,
    pub mean_latency_ms: u64,
    pub p95_latency_ms: u64,
    pub mean_ttft_ms: Option<u64>,
    pub by_provider: Vec<UsageGroup>,
    pub by_model: Vec<UsageGroup>,
    pub failures_by_class: BTreeMap<String, u64>,
}

/// The usage ledger.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageLedger {
    pub records: Vec<UsageRecord>,
    pub budgets: Vec<Budget>,
    /// Prices that override the built-in table, keyed by `<provider>/<model>`.
    pub prices: BTreeMap<String, ModelPrice>,
}

impl UsageLedger {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record one provider call.
    pub fn record(&mut self, mut record: UsageRecord) {
        if record.cost_usd.is_none() {
            record.cost_usd = self
                .price_for(&record.provider_id, &record.model_id)
                .map(|price| price.cost(record.prompt_tokens, record.completion_tokens));
        }
        self.records.push(record);
        if self.records.len() > MAX_RECORDS {
            let excess = self.records.len() - MAX_RECORDS;
            self.records.drain(0..excess);
        }
    }

    /// The price of a model, preferring an override over the built-in table.
    pub fn price_for(&self, provider_id: &str, model_id: &str) -> Option<ModelPrice> {
        let full = format!("{provider_id}/{model_id}");
        if let Some(price) = self.prices.get(&full) {
            return Some(*price);
        }
        builtin_price(provider_id, model_id)
    }

    /// Set an override price for a model.
    pub fn set_price(&mut self, provider_id: &str, model_id: &str, price: ModelPrice) {
        self.prices
            .insert(format!("{provider_id}/{model_id}"), price);
    }

    /// Add or replace a budget.
    pub fn set_budget(&mut self, budget: Budget) {
        match self.budgets.iter_mut().find(|item| item.id == budget.id) {
            Some(existing) => *existing = budget,
            None => self.budgets.push(budget),
        }
    }

    /// Remove a budget.
    pub fn remove_budget(&mut self, id: &str) -> bool {
        let before = self.budgets.len();
        self.budgets.retain(|budget| budget.id != id);
        self.budgets.len() != before
    }

    /// Totals over every record.
    pub fn summary(&self) -> UsageSummary {
        self.summarize(&self.records)
    }

    /// Totals over the records of one provider.
    pub fn summary_for_provider(&self, provider_id: &str) -> UsageSummary {
        let records: Vec<UsageRecord> = self
            .records
            .iter()
            .filter(|record| record.provider_id == provider_id)
            .cloned()
            .collect();
        self.summarize(&records)
    }

    /// Totals over the records inside one budget period.
    fn summarize(&self, records: &[UsageRecord]) -> UsageSummary {
        let mut summary = UsageSummary {
            calls: records.len() as u64,
            successes: 0,
            failures: 0,
            prompt_tokens: 0,
            completion_tokens: 0,
            total_tokens: 0,
            estimated_spend_usd: None,
            priced_calls: 0,
            unpriced_calls: 0,
            mean_latency_ms: 0,
            p95_latency_ms: 0,
            mean_ttft_ms: None,
            by_provider: Vec::new(),
            by_model: Vec::new(),
            failures_by_class: BTreeMap::new(),
        };

        let mut latencies: Vec<u64> = Vec::new();
        let mut ttfts: Vec<u64> = Vec::new();
        let mut spend = 0.0f64;
        let mut spend_known = true;

        for record in records {
            match record.outcome {
                CallOutcome::Success => summary.successes += 1,
                CallOutcome::Failed => {
                    summary.failures += 1;
                    if let Some(class) = &record.failure {
                        *summary.failures_by_class.entry(class.clone()).or_insert(0) += 1;
                    }
                }
            }
            summary.prompt_tokens += record.prompt_tokens;
            summary.completion_tokens += record.completion_tokens;
            summary.total_tokens += record.total_tokens;
            latencies.push(record.latency_ms);
            if let Some(ttft) = record.ttft_ms {
                ttfts.push(ttft);
            }
            match record.cost_usd {
                Some(cost) => {
                    summary.priced_calls += 1;
                    spend += cost;
                }
                None => {
                    summary.unpriced_calls += 1;
                    spend_known = false;
                }
            }
        }

        summary.estimated_spend_usd = if summary.priced_calls == 0 {
            None
        } else if spend_known {
            Some(spend)
        } else {
            // Some calls had a known price and some did not. The known part
            // is still worth reporting, but it is a floor rather than a
            // total, so it is marked as such by the unpriced call count.
            Some(spend)
        };

        if !latencies.is_empty() {
            let mut sorted = latencies.clone();
            sorted.sort_unstable();
            let sum: u64 = sorted.iter().sum();
            summary.mean_latency_ms = sum / sorted.len() as u64;
            let index = ((sorted.len() as f64 * 0.95).ceil() as usize).saturating_sub(1);
            summary.p95_latency_ms = sorted[index.min(sorted.len() - 1)];
        }
        if !ttfts.is_empty() {
            let sum: u64 = ttfts.iter().sum();
            summary.mean_ttft_ms = Some(sum / ttfts.len() as u64);
        }

        summary.by_provider = self.group_by(records, |record| record.provider_id.clone());
        summary.by_model = self.group_by(records, |record| record.model_id.clone());

        summary
    }

    /// Group records by a key and total each group.
    fn group_by(
        &self,
        records: &[UsageRecord],
        key: impl Fn(&UsageRecord) -> String,
    ) -> Vec<UsageGroup> {
        let mut groups: BTreeMap<String, Vec<&UsageRecord>> = BTreeMap::new();
        for record in records {
            groups.entry(key(record)).or_default().push(record);
        }
        groups
            .into_iter()
            .map(|(id, group)| {
                let calls = group.len() as u64;
                let failures = group
                    .iter()
                    .filter(|record| record.outcome == CallOutcome::Failed)
                    .count() as u64;
                let total_tokens = group.iter().map(|record| record.total_tokens).sum();
                let priced: Vec<f64> = group.iter().filter_map(|record| record.cost_usd).collect();
                let estimated_spend_usd = if priced.is_empty() {
                    None
                } else {
                    Some(priced.iter().sum())
                };
                let mean_latency_ms = if group.is_empty() {
                    0
                } else {
                    group.iter().map(|record| record.latency_ms).sum::<u64>() / calls
                };
                UsageGroup {
                    id,
                    calls,
                    failures,
                    total_tokens,
                    estimated_spend_usd,
                    mean_latency_ms,
                }
            })
            .collect()
    }

    /// The state of every budget.
    pub fn alerts(&self, now_ms: u64) -> Vec<BudgetAlert> {
        self.budgets
            .iter()
            .map(|budget| self.alert_for(budget, now_ms))
            .collect()
    }

    /// The state of one budget.
    pub fn alert_for(&self, budget: &Budget, now_ms: u64) -> BudgetAlert {
        let window_start = now_ms.saturating_sub(budget.period.length_ms());
        let records: Vec<&UsageRecord> = self
            .records
            .iter()
            .filter(|record| record.at_ms >= window_start)
            .filter(|record| budget.scope == "global" || record.provider_id == budget.scope)
            .collect();

        let used = match budget.metric {
            BudgetMetric::Spend => {
                let mut total = 0.0f64;
                for record in &records {
                    if let Some(cost) = record.cost_usd {
                        total += cost;
                    }
                }
                total
            }
            BudgetMetric::Tokens => records
                .iter()
                .map(|record| record.total_tokens as f64)
                .sum::<f64>(),
        };

        let ratio = if budget.limit > 0.0 {
            used / budget.limit
        } else {
            1.0
        };
        let level = if ratio >= 1.0 {
            AlertLevel::Exceeded
        } else if ratio >= 0.8 {
            AlertLevel::Warning
        } else {
            AlertLevel::Ok
        };

        let where_ = if budget.scope == "global" {
            "across all providers".to_string()
        } else {
            format!("on {}", budget.scope)
        };
        let message = match budget.metric {
            BudgetMetric::Spend => format!(
                "{:.2} of {:.2} USD spent {} this {}",
                used,
                budget.limit,
                where_,
                budget.period.as_str()
            ),
            BudgetMetric::Tokens => format!(
                "{:.0} of {:.0} tokens used {} this {}",
                used,
                budget.limit,
                where_,
                budget.period.as_str()
            ),
        };

        BudgetAlert {
            budget_id: budget.id.clone(),
            scope: budget.scope.clone(),
            metric: budget.metric,
            limit: budget.limit,
            used,
            ratio,
            level,
            message,
        }
    }

    /// The budget that blocks a call to one provider, if any.
    ///
    /// Only budgets marked `enforce` can block a call, and only when they
    /// have been exceeded.
    pub fn blocking_budget(&self, provider_id: &str, now_ms: u64) -> Option<BudgetAlert> {
        self.budgets
            .iter()
            .filter(|budget| budget.enforce)
            .filter(|budget| budget.scope == "global" || budget.scope == provider_id)
            .map(|budget| self.alert_for(budget, now_ms))
            .find(|alert| alert.level == AlertLevel::Exceeded)
    }

    /// Write the ledger to disk.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::io(parent, e))?;
        }
        let raw = serde_json::to_string_pretty(self)
            .map_err(|e| XeloxyError::Config(format!("could not encode usage ledger: {e}")))?;
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, raw).map_err(|e| XeloxyError::io(&temporary, e))?;
        std::fs::rename(&temporary, path).map_err(|e| XeloxyError::io(path, e))
    }

    /// Read a ledger from disk. A missing file yields an empty ledger.
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::new());
        }
        let raw = std::fs::read_to_string(path).map_err(|e| XeloxyError::io(path, e))?;
        if raw.trim().is_empty() {
            return Ok(Self::new());
        }
        serde_json::from_str(&raw).map_err(|e| {
            XeloxyError::Config(format!(
                "usage ledger at {} is not valid JSON: {e}",
                path.display()
            ))
        })
    }

    /// Forget every record. Budgets and prices are kept.
    pub fn clear(&mut self) {
        self.records.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(provider: &str, model: &str, tokens: u64, cost: Option<f64>) -> UsageRecord {
        UsageRecord {
            provider_id: provider.to_string(),
            model_id: model.to_string(),
            task: "chat".to_string(),
            outcome: CallOutcome::Success,
            prompt_tokens: tokens,
            completion_tokens: tokens,
            total_tokens: tokens * 2,
            latency_ms: 100,
            ttft_ms: Some(40),
            cost_usd: cost,
            at_ms: 1_000,
            failure: None,
        }
    }

    #[test]
    fn a_record_is_totalled() {
        let mut ledger = UsageLedger::new();
        ledger.record(record("openai", "gpt-4o", 1_000, Some(0.03)));
        ledger.record(record("openai", "gpt-4o", 2_000, Some(0.06)));
        let summary = ledger.summary();
        assert_eq!(summary.calls, 2);
        assert_eq!(summary.successes, 2);
        assert_eq!(summary.total_tokens, 6_000);
        assert_eq!(summary.estimated_spend_usd, Some(0.09));
        assert_eq!(summary.mean_latency_ms, 100);
        assert_eq!(summary.mean_ttft_ms, Some(40));
    }

    #[test]
    fn an_unpriced_model_is_not_reported_as_free() {
        let mut ledger = UsageLedger::new();
        ledger.record(record("openrouter", "auto", 1_000, None));
        let summary = ledger.summary();
        assert_eq!(summary.unpriced_calls, 1);
        assert_eq!(summary.priced_calls, 0);
        assert_eq!(summary.estimated_spend_usd, None);
    }

    #[test]
    fn a_known_price_is_applied_when_the_record_has_none() {
        let mut ledger = UsageLedger::new();
        ledger.record(record("openai", "gpt-4o", 1_000, None));
        let summary = ledger.summary();
        assert_eq!(summary.priced_calls, 1);
        let spend = summary.estimated_spend_usd.expect("spend");
        assert!(spend > 0.0, "the built-in price must be applied");
    }

    #[test]
    fn a_price_override_wins_over_the_built_in_table() {
        let mut ledger = UsageLedger::new();
        ledger.set_price(
            "openai",
            "gpt-4o",
            ModelPrice {
                input_per_million: 1.0,
                output_per_million: 1.0,
            },
        );
        ledger.record(record("openai", "gpt-4o", 1_000, None));
        let spend = ledger.summary().estimated_spend_usd.expect("spend");
        assert!((spend - 0.002).abs() < 1e-9, "spend was {spend}");
    }

    #[test]
    fn every_catalogue_model_has_a_price() {
        // A model whose price is missing would be reported as unpriced, so
        // the table has to follow the catalogue. OpenRouter picks the model
        // at run time, so its price cannot be known in advance.
        for model in crate::catalog::default_models() {
            if model.provider_id == "openrouter" {
                continue;
            }
            assert!(
                builtin_price(&model.provider_id, &model.model).is_some(),
                "the catalogue model `{}` has no price in the built-in table",
                model.id
            );
        }
    }

    #[test]
    fn a_budget_warns_before_it_blocks() {
        let mut ledger = UsageLedger::new();
        let mut budget = Budget::global("monthly", BudgetMetric::Spend, 10.0);
        budget.period = BudgetPeriod::Month;
        ledger.set_budget(budget);

        ledger.record(record("openai", "gpt-4o", 1_000, Some(8.0)));
        let alert = ledger.alerts(1_000).remove(0);
        assert_eq!(alert.level, AlertLevel::Warning);
        assert!(ledger.blocking_budget("openai", 1_000).is_none());

        ledger.record(record("openai", "gpt-4o", 1_000, Some(3.0)));
        let alert = ledger.alerts(1_000).remove(0);
        assert_eq!(alert.level, AlertLevel::Exceeded);
    }

    #[test]
    fn only_an_enforced_budget_blocks() {
        let mut ledger = UsageLedger::new();
        let mut budget = Budget::global("monthly", BudgetMetric::Spend, 1.0);
        budget.enforce = false;
        ledger.set_budget(budget);
        ledger.record(record("openai", "gpt-4o", 1_000, Some(5.0)));
        assert!(ledger.blocking_budget("openai", 1_000).is_none());

        let mut enforced = Budget::global("hard", BudgetMetric::Spend, 1.0);
        enforced.enforce = true;
        ledger.set_budget(enforced);
        assert!(ledger.blocking_budget("openai", 1_000).is_some());
    }

    #[test]
    fn a_budget_only_counts_its_own_scope() {
        let mut ledger = UsageLedger::new();
        let mut budget = Budget::global("openai-only", BudgetMetric::Spend, 1.0);
        budget.scope = "openai".to_string();
        ledger.set_budget(budget);
        ledger.record(record("groq", "llama-3.3-70b", 1_000, Some(5.0)));
        let alert = ledger.alerts(1_000).remove(0);
        assert_eq!(alert.level, AlertLevel::Ok);
        assert_eq!(alert.used, 0.0);
    }

    #[test]
    fn an_empty_budget_reads_as_zero_not_negative_zero() {
        let mut ledger = UsageLedger::new();
        ledger.set_budget(Budget::global("empty", BudgetMetric::Spend, 5.0));
        let alert = ledger.alerts(1_000).remove(0);
        assert_eq!(alert.used, 0.0);
        assert!(alert.used.is_sign_positive(), "the total must not be -0.0");
        assert!(alert.ratio.is_sign_positive(), "the ratio must not be -0.0");
        assert!(
            alert
                .message
                .starts_with("0.00 of 5.00 USD spent across all providers"),
            "the message reads `{}`",
            alert.message
        );
    }

    #[test]
    fn a_budget_ignores_records_outside_its_period() {
        let mut ledger = UsageLedger::new();
        let mut budget = Budget::global("daily", BudgetMetric::Spend, 1.0);
        budget.period = BudgetPeriod::Day;
        ledger.set_budget(budget);
        let mut old = record("openai", "gpt-4o", 1_000, Some(5.0));
        old.at_ms = 1;
        ledger.record(old);
        let alert = ledger.alerts(10_000_000_000).remove(0);
        assert_eq!(alert.used, 0.0);
    }

    #[test]
    fn failures_are_counted_by_class() {
        let mut ledger = UsageLedger::new();
        let mut failed = record("openai", "gpt-4o", 0, None);
        failed.outcome = CallOutcome::Failed;
        failed.failure = Some("auth".to_string());
        ledger.record(failed);
        let summary = ledger.summary();
        assert_eq!(summary.failures, 1);
        assert_eq!(summary.failures_by_class.get("auth"), Some(&1));
    }

    #[test]
    fn the_ledger_survives_a_round_trip() {
        let dir = std::env::temp_dir().join(format!("xeloxy-usage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("usage.json");

        let mut ledger = UsageLedger::new();
        ledger.record(record("openai", "gpt-4o", 1_000, Some(0.03)));
        ledger.set_budget(Budget::global("monthly", BudgetMetric::Spend, 10.0));
        ledger.save(&path).expect("save");

        let loaded = UsageLedger::load(&path).expect("load");
        assert_eq!(loaded.records.len(), 1);
        assert_eq!(loaded.budgets.len(), 1);
        assert_eq!(loaded.summary().total_tokens, 2_000);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_history_is_bounded() {
        let mut ledger = UsageLedger::new();
        for _ in 0..(MAX_RECORDS + 10) {
            ledger.record(record("openai", "gpt-4o", 1, Some(0.001)));
        }
        assert_eq!(ledger.records.len(), MAX_RECORDS);
    }

    #[test]
    fn a_local_model_is_priced_at_zero_but_still_counted() {
        let mut ledger = UsageLedger::new();
        ledger.record(record("ollama", "qwen2.5-coder:7b", 1_000, None));
        let summary = ledger.summary();
        assert_eq!(summary.priced_calls, 1);
        assert_eq!(summary.estimated_spend_usd, Some(0.0));
        assert_eq!(summary.total_tokens, 2_000);
    }

    #[test]
    fn a_discovered_local_model_is_priced_at_zero() {
        // The model name is not in the table, because it was found on the
        // machine at runtime. A local model still costs no API money.
        let mut ledger = UsageLedger::new();
        ledger.record(record("ollama", "gemma4:e2b-it-qat", 1_000, None));
        let summary = ledger.summary();

        assert_eq!(summary.priced_calls, 1);
        assert_eq!(summary.unpriced_calls, 0);
        assert_eq!(summary.estimated_spend_usd, Some(0.0));
    }

    #[test]
    fn a_cloud_model_that_is_not_in_the_table_stays_unpriced() {
        let mut ledger = UsageLedger::new();
        ledger.record(record("openai", "some-model-nobody-priced", 1_000, None));
        let summary = ledger.summary();

        assert_eq!(summary.priced_calls, 0);
        assert_eq!(summary.unpriced_calls, 1);
        assert_eq!(summary.estimated_spend_usd, None);
    }
}
