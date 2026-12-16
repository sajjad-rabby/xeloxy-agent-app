//! The default provider directory: 75+ providers ready out of the box.
//!
//! Priority order mirrors the XELOXY directive: NVIDIA NIM, MiniMax, Ollama
//! and Laya/LAI are pre-wired first, then the cloud frontier, then the long
//! tail of OpenAI-compatible endpoints and local speech engines.

use xeloxy_core::{
    ApiStyle, CostTier, ModelDefinition, ProviderDefinition, ProviderKind, TaskClass,
};

#[allow(clippy::too_many_arguments)]
fn p(
    id: &str,
    name: &str,
    kind: ProviderKind,
    base_url: &str,
    env_key: Option<&str>,
    api_style: ApiStyle,
    priority: u8,
    tags: &[&str],
) -> ProviderDefinition {
    ProviderDefinition {
        id: id.to_string(),
        name: name.to_string(),
        kind,
        base_url: base_url.to_string(),
        env_key: env_key.map(str::to_string),
        api_style,
        docs_url: None,
        priority,
        tags: tags.iter().map(|t| t.to_string()).collect(),
        supports_vision: false,
        supports_tools: true,
        supports_streaming: true,
        local: false,
        voice_capable: false,
    }
}

/// True when a base URL is a catalogue template that still names a
/// placeholder instead of a real endpoint — Azure's
/// `YOUR-RESOURCE.openai.azure.com`, Databricks'
/// `your-workspace.cloud.databricks.com`, Cloudflare's
/// `accounts/ACCOUNT`, or a `{…}`/`<…>` template segment.
///
/// Such a provider must never be connected: auto-connecting it from an
/// environment key would send a real credential to a host the user does
/// not own (whoever registers `your-workspace…` first would collect it).
/// The provider becomes usable only once its base URL is replaced with
/// the real endpoint.
pub fn is_placeholder_base_url(base_url: &str) -> bool {
    let lower = base_url.to_ascii_lowercase();
    if lower.contains('{') || lower.contains('}') || lower.contains('<') || lower.contains('>') {
        return true;
    }
    if lower.contains("your-resource") || lower.contains("your-workspace") {
        return true;
    }
    // A path segment that is exactly the template word, e.g.
    // `…/accounts/ACCOUNT/ai/run`. A real account id is never the bare
    // word, and segments merely containing it (`my-account`) are fine.
    let segments: Vec<&str> = lower.split(['/', '.', ':', '?', '#']).collect();
    segments
        .windows(2)
        .any(|pair| pair[0] == "accounts" && pair[1] == "account")
}

/// The error shown when a placeholder provider is asked to connect.
pub fn placeholder_base_url_error(provider_id: &str, base_url: &str) -> String {
    format!(
        "provider `{provider_id}` has a placeholder base URL ({base_url}); \
         set its real endpoint before connecting — refusing to send credentials to a template host"
    )
}

fn local(mut def: ProviderDefinition) -> ProviderDefinition {
    def.local = true;
    def.kind = ProviderKind::Local;
    def
}

fn voice(mut def: ProviderDefinition) -> ProviderDefinition {
    def.voice_capable = true;
    def
}

fn vision(mut def: ProviderDefinition) -> ProviderDefinition {
    def.supports_vision = true;
    def
}

/// The default provider catalog (>= 75 entries), sorted by priority.
pub fn default_catalog() -> Vec<ProviderDefinition> {
    let mut catalog = Vec::with_capacity(128);

    // ---- Priority 1-4: pre-wired providers --------------------------------
    catalog.push(voice(vision(p(
        "nvidia-nim",
        "NVIDIA NIM",
        ProviderKind::Cloud,
        "https://integrate.api.nvidia.com/v1",
        Some("NVIDIA_API_KEY"),
        ApiStyle::NvidiaNim,
        1,
        &["voice", "tts", "stt", "vision", "tools"],
    ))));
    catalog.push(voice(p(
        "minimax",
        "MiniMax",
        ProviderKind::Cloud,
        "https://api.minimax.io/v1",
        Some("MINIMAX_API_KEY"),
        ApiStyle::MiniMax,
        2,
        &["voice", "tts", "fast"],
    )));
    catalog.push(voice(local(p(
        "ollama",
        "Ollama",
        ProviderKind::Local,
        "http://localhost:11434/v1",
        Some("OLLAMA_API_KEY"),
        ApiStyle::Ollama,
        3,
        &["local", "voice", "tools"],
    ))));
    catalog.push(voice(local(p(
        "laya-lai",
        "Laya / Local Agent Intelligence",
        ProviderKind::Local,
        "http://localhost:8080/v1",
        Some("LAI_API_KEY"),
        ApiStyle::OpenAiCompatible,
        4,
        &["local", "voice", "tools"],
    ))));

    // ---- Cloud frontier ----------------------------------------------------
    catalog.push(voice(vision(p(
        "openai",
        "OpenAI",
        ProviderKind::Cloud,
        "https://api.openai.com/v1",
        Some("OPENAI_API_KEY"),
        ApiStyle::OpenAiCompatible,
        5,
        &["voice", "tts", "stt", "vision", "realtime"],
    ))));
    catalog.push(vision(p(
        "anthropic",
        "Anthropic",
        ProviderKind::Cloud,
        "https://api.anthropic.com/v1",
        Some("ANTHROPIC_API_KEY"),
        ApiStyle::Anthropic,
        6,
        &["vision", "tools", "coding"],
    )));
    catalog.push(voice(vision(p(
        "google-gemini",
        "Google Gemini",
        ProviderKind::Cloud,
        "https://generativelanguage.googleapis.com/v1beta",
        Some("GEMINI_API_KEY"),
        ApiStyle::Gemini,
        7,
        &["voice", "vision", "fast"],
    ))));
    catalog.push(vision(p(
        "google-vertex",
        "Google Vertex AI",
        ProviderKind::Cloud,
        "https://us-central1-aiplatform.googleapis.com/v1",
        Some("GOOGLE_VERTEX_API_KEY"),
        ApiStyle::OpenAiCompatible,
        8,
        &["vision", "enterprise"],
    )));
    catalog.push(vision(p(
        "openrouter",
        "OpenRouter",
        ProviderKind::Gateway,
        "https://openrouter.ai/api/v1",
        Some("OPENROUTER_API_KEY"),
        ApiStyle::OpenAiCompatible,
        9,
        &["aggregator", "vision", "tools"],
    )));
    catalog.push(p(
        "opencode-zen",
        "OpenCode Zen",
        ProviderKind::Gateway,
        "https://opencode.ai/zen/v1",
        Some("OPENCODE_API_KEY"),
        ApiStyle::OpenAiCompatible,
        10,
        &["coding"],
    ));
    catalog.push(p(
        "opencode-go",
        "OpenCode Go",
        ProviderKind::Gateway,
        "https://opencode.ai/go/v1",
        Some("OPENCODE_GO_API_KEY"),
        ApiStyle::OpenAiCompatible,
        11,
        &["coding"],
    ));
    catalog.push(voice(p(
        "groq",
        "Groq",
        ProviderKind::Cloud,
        "https://api.groq.com/openai/v1",
        Some("GROQ_API_KEY"),
        ApiStyle::OpenAiCompatible,
        12,
        &["fast", "stt", "tts", "voice"],
    )));
    catalog.push(p(
        "deepseek",
        "DeepSeek",
        ProviderKind::Cloud,
        "https://api.deepseek.com/v1",
        Some("DEEPSEEK_API_KEY"),
        ApiStyle::OpenAiCompatible,
        13,
        &["coding", "reasoning"],
    ));
    catalog.push(p(
        "cerebras",
        "Cerebras",
        ProviderKind::Cloud,
        "https://api.cerebras.ai/v1",
        Some("CEREBRAS_API_KEY"),
        ApiStyle::OpenAiCompatible,
        14,
        &["fast"],
    ));
    catalog.push(p(
        "together",
        "Together AI",
        ProviderKind::Cloud,
        "https://api.together.xyz/v1",
        Some("TOGETHER_API_KEY"),
        ApiStyle::OpenAiCompatible,
        15,
        &["open-models"],
    ));
    catalog.push(p(
        "fireworks",
        "Fireworks AI",
        ProviderKind::Cloud,
        "https://api.fireworks.ai/inference/v1",
        Some("FIREWORKS_API_KEY"),
        ApiStyle::OpenAiCompatible,
        16,
        &["open-models"],
    ));
    catalog.push(vision(p(
        "xai",
        "xAI (Grok)",
        ProviderKind::Cloud,
        "https://api.x.ai/v1",
        Some("XAI_API_KEY"),
        ApiStyle::OpenAiCompatible,
        17,
        &["vision", "reasoning"],
    )));
    catalog.push(p(
        "mistral",
        "Mistral",
        ProviderKind::Cloud,
        "https://api.mistral.ai/v1",
        Some("MISTRAL_API_KEY"),
        ApiStyle::OpenAiCompatible,
        18,
        &["open-models"],
    ));
    catalog.push(p(
        "perplexity",
        "Perplexity",
        ProviderKind::Cloud,
        "https://api.perplexity.ai",
        Some("PERPLEXITY_API_KEY"),
        ApiStyle::OpenAiCompatible,
        19,
        &["search"],
    ));
    catalog.push(p(
        "cohere",
        "Cohere",
        ProviderKind::Cloud,
        "https://api.cohere.com/v1",
        Some("COHERE_API_KEY"),
        ApiStyle::OpenAiCompatible,
        20,
        &["rag"],
    ));
    catalog.push(p(
        "deepinfra",
        "DeepInfra",
        ProviderKind::Cloud,
        "https://api.deepinfra.com/v1/openai",
        Some("DEEPINFRA_API_KEY"),
        ApiStyle::OpenAiCompatible,
        21,
        &["open-models"],
    ));
    catalog.push(p(
        "nebius",
        "Nebius AI Studio",
        ProviderKind::Cloud,
        "https://api.studio.nebius.ai/v1",
        Some("NEBIUS_API_KEY"),
        ApiStyle::OpenAiCompatible,
        22,
        &["open-models"],
    ));
    catalog.push(p(
        "venice",
        "Venice AI",
        ProviderKind::Cloud,
        "https://api.venice.ai/api/v1",
        Some("VENICE_API_KEY"),
        ApiStyle::OpenAiCompatible,
        23,
        &["privacy"],
    ));
    catalog.push(p(
        "zai",
        "Z.AI",
        ProviderKind::Cloud,
        "https://api.z.ai/api/paas/v4",
        Some("ZAI_API_KEY"),
        ApiStyle::OpenAiCompatible,
        24,
        &["coding"],
    ));
    catalog.push(p(
        "azure-openai",
        "Azure OpenAI",
        ProviderKind::Cloud,
        "https://YOUR-RESOURCE.openai.azure.com/openai",
        Some("AZURE_OPENAI_API_KEY"),
        ApiStyle::OpenAiCompatible,
        25,
        &["enterprise"],
    ));
    catalog.push(p(
        "amazon-bedrock",
        "Amazon Bedrock",
        ProviderKind::Cloud,
        "https://bedrock-runtime.us-east-1.amazonaws.com",
        Some("AWS_BEARER_TOKEN_BEDROCK"),
        ApiStyle::OpenAiCompatible,
        26,
        &["enterprise"],
    ));
    catalog.push(p(
        "github-copilot",
        "GitHub Copilot",
        ProviderKind::Cloud,
        "https://api.githubcopilot.com",
        Some("GITHUB_COPILOT_TOKEN"),
        ApiStyle::OpenAiCompatible,
        27,
        &["coding"],
    ));
    catalog.push(local(p(
        "lm-studio",
        "LM Studio",
        ProviderKind::Local,
        "http://localhost:1234/v1",
        Some("LM_STUDIO_API_KEY"),
        ApiStyle::OpenAiCompatible,
        28,
        &["local"],
    )));

    // ---- Local runtimes ----------------------------------------------------
    catalog.push(local(p(
        "localai",
        "LocalAI",
        ProviderKind::Local,
        "http://localhost:8080/v1",
        Some("LOCALAI_API_KEY"),
        ApiStyle::OpenAiCompatible,
        30,
        &["local"],
    )));
    catalog.push(local(p(
        "llamacpp",
        "llama.cpp server",
        ProviderKind::Local,
        "http://localhost:8081/v1",
        Some("LLAMACPP_API_KEY"),
        ApiStyle::OpenAiCompatible,
        31,
        &["local"],
    )));
    catalog.push(local(p(
        "jan",
        "Jan",
        ProviderKind::Local,
        "http://localhost:1337/v1",
        Some("JAN_API_KEY"),
        ApiStyle::OpenAiCompatible,
        32,
        &["local"],
    )));
    catalog.push(local(p(
        "gpt4all",
        "GPT4All",
        ProviderKind::Local,
        "http://localhost:4891/v1",
        Some("GPT4ALL_API_KEY"),
        ApiStyle::OpenAiCompatible,
        33,
        &["local"],
    )));
    catalog.push(local(p(
        "koboldcpp",
        "KoboldCpp",
        ProviderKind::Local,
        "http://localhost:5001/v1",
        Some("KOBOLDCPP_API_KEY"),
        ApiStyle::OpenAiCompatible,
        34,
        &["local"],
    )));
    catalog.push(local(p(
        "text-generation-webui",
        "Text Generation WebUI",
        ProviderKind::Local,
        "http://localhost:5000/v1",
        Some("TGW_API_KEY"),
        ApiStyle::OpenAiCompatible,
        35,
        &["local"],
    )));
    catalog.push(local(p(
        "llamafile",
        "LlamaFile",
        ProviderKind::Local,
        "http://localhost:8080/v1",
        Some("LLAMAFILE_API_KEY"),
        ApiStyle::OpenAiCompatible,
        36,
        &["local"],
    )));
    catalog.push(local(p(
        "oobabooga",
        "Oobabooga",
        ProviderKind::Local,
        "http://localhost:5000/v1",
        Some("OOBABOOGA_API_KEY"),
        ApiStyle::OpenAiCompatible,
        37,
        &["local"],
    )));

    // ---- Custom endpoints --------------------------------------------------
    catalog.push(p(
        "custom-openai",
        "Custom OpenAI-compatible",
        ProviderKind::SelfHosted,
        "http://localhost:8000/v1",
        Some("CUSTOM_OPENAI_API_KEY"),
        ApiStyle::Custom,
        40,
        &["custom"],
    ));
    catalog.push(p(
        "custom-anthropic",
        "Custom Anthropic-compatible",
        ProviderKind::SelfHosted,
        "http://localhost:8001/v1",
        Some("CUSTOM_ANTHROPIC_API_KEY"),
        ApiStyle::Custom,
        41,
        &["custom"],
    ));

    // ---- Long tail of cloud providers --------------------------------------
    catalog.push(p(
        "ai21",
        "AI21 Labs",
        ProviderKind::Cloud,
        "https://api.ai21.com/studio/v1",
        Some("AI21_API_KEY"),
        ApiStyle::OpenAiCompatible,
        50,
        &[],
    ));
    catalog.push(p(
        "aleph-alpha",
        "Aleph Alpha",
        ProviderKind::Cloud,
        "https://api.aleph-alpha.com/v1",
        Some("ALEPHALPHA_API_KEY"),
        ApiStyle::OpenAiCompatible,
        51,
        &[],
    ));
    catalog.push(p(
        "anyscale",
        "Anyscale",
        ProviderKind::Cloud,
        "https://api.endpoints.anyscale.com/v1",
        Some("ANYSCALE_API_KEY"),
        ApiStyle::OpenAiCompatible,
        52,
        &[],
    ));
    catalog.push(p(
        "baseten",
        "Baseten",
        ProviderKind::Cloud,
        "https://inference.baseten.co/v1",
        Some("BASETEN_API_KEY"),
        ApiStyle::OpenAiCompatible,
        53,
        &[],
    ));
    catalog.push(p(
        "chutes",
        "Chutes AI",
        ProviderKind::Cloud,
        "https://llm.chutes.ai/v1",
        Some("CHUTES_API_KEY"),
        ApiStyle::OpenAiCompatible,
        54,
        &[],
    ));
    catalog.push(p(
        "cloudflare",
        "Cloudflare Workers AI",
        ProviderKind::Cloud,
        "https://api.cloudflare.com/client/v4/accounts/ACCOUNT/ai/run",
        Some("CLOUDFLARE_API_KEY"),
        ApiStyle::Custom,
        55,
        &[],
    ));
    catalog.push(p(
        "databricks",
        "Databricks",
        ProviderKind::Cloud,
        "https://your-workspace.cloud.databricks.com/serving-endpoints",
        Some("DATABRICKS_TOKEN"),
        ApiStyle::OpenAiCompatible,
        56,
        &["enterprise"],
    ));
    catalog.push(p(
        "eden-ai",
        "Eden AI",
        ProviderKind::Gateway,
        "https://api.edenai.run/v2",
        Some("EDEN_AI_API_KEY"),
        ApiStyle::OpenAiCompatible,
        57,
        &["aggregator"],
    ));
    catalog.push(p(
        "friendliai",
        "FriendliAI",
        ProviderKind::Cloud,
        "https://api.friendli.ai/serverless/v1",
        Some("FRIENDLI_API_KEY"),
        ApiStyle::OpenAiCompatible,
        58,
        &[],
    ));
    catalog.push(p(
        "galadriel",
        "Galadriel",
        ProviderKind::Cloud,
        "https://api.galadriel.ai/v1",
        Some("GALADRIEL_API_KEY"),
        ApiStyle::OpenAiCompatible,
        59,
        &[],
    ));
    catalog.push(p(
        "gitlab-duo",
        "GitLab Duo",
        ProviderKind::Cloud,
        "https://gitlab.com/api/v4",
        Some("GITLAB_TOKEN"),
        ApiStyle::OpenAiCompatible,
        60,
        &["coding"],
    ));
    catalog.push(p(
        "huggingface",
        "Hugging Face",
        ProviderKind::Cloud,
        "https://router.huggingface.co/v1",
        Some("HF_TOKEN"),
        ApiStyle::OpenAiCompatible,
        61,
        &["open-models"],
    ));
    catalog.push(p(
        "hyperbolic",
        "Hyperbolic",
        ProviderKind::Cloud,
        "https://api.hyperbolic.xyz/v1",
        Some("HYPERBOLIC_API_KEY"),
        ApiStyle::OpenAiCompatible,
        62,
        &[],
    ));
    catalog.push(p(
        "ionos",
        "IONOS AI Model Hub",
        ProviderKind::Cloud,
        "https://ai-mesh.ionos.com/v1",
        Some("IONOS_AI_API_KEY"),
        ApiStyle::OpenAiCompatible,
        63,
        &[],
    ));
    catalog.push(p(
        "jina",
        "Jina AI",
        ProviderKind::Cloud,
        "https://api.jina.ai/v1",
        Some("JINA_API_KEY"),
        ApiStyle::OpenAiCompatible,
        64,
        &[],
    ));
    catalog.push(p(
        "lambda",
        "Lambda",
        ProviderKind::Cloud,
        "https://api.lambda.ai/v1",
        Some("LAMBDA_API_KEY"),
        ApiStyle::OpenAiCompatible,
        65,
        &[],
    ));
    catalog.push(p(
        "maritaca",
        "Maritaca AI",
        ProviderKind::Cloud,
        "https://api.maritaca.ai/v1",
        Some("MARITACA_API_KEY"),
        ApiStyle::OpenAiCompatible,
        66,
        &[],
    ));
    catalog.push(p(
        "moonshot",
        "Moonshot AI",
        ProviderKind::Cloud,
        "https://api.moonshot.cn/v1",
        Some("MOONSHOT_API_KEY"),
        ApiStyle::OpenAiCompatible,
        67,
        &[],
    ));
    catalog.push(p(
        "novita",
        "Novita AI",
        ProviderKind::Cloud,
        "https://api.novita.ai/v3/openai",
        Some("NOVITA_API_KEY"),
        ApiStyle::OpenAiCompatible,
        68,
        &[],
    ));
    catalog.push(p(
        "nscale",
        "Nscale",
        ProviderKind::Cloud,
        "https://api.nscale.com/v1",
        Some("NSCALE_API_KEY"),
        ApiStyle::OpenAiCompatible,
        69,
        &[],
    ));
    catalog.push(p(
        "nous",
        "Nous Portal",
        ProviderKind::Cloud,
        "https://portal.nousresearch.com/api/v1",
        Some("NOUS_API_KEY"),
        ApiStyle::OpenAiCompatible,
        70,
        &[],
    ));
    catalog.push(p(
        "nomic",
        "Nomic",
        ProviderKind::Cloud,
        "https://api.nomic.ai/v1",
        Some("NOMIC_API_KEY"),
        ApiStyle::OpenAiCompatible,
        71,
        &[],
    ));
    catalog.push(p(
        "predibase",
        "Predibase",
        ProviderKind::Cloud,
        "https://api.predibase.com/v1",
        Some("PREDIBASE_API_KEY"),
        ApiStyle::OpenAiCompatible,
        72,
        &[],
    ));
    catalog.push(p(
        "replicate",
        "Replicate",
        ProviderKind::Cloud,
        "https://api.replicate.com/v1",
        Some("REPLICATE_API_TOKEN"),
        ApiStyle::OpenAiCompatible,
        73,
        &[],
    ));
    catalog.push(p(
        "sambanova",
        "SambaNova",
        ProviderKind::Cloud,
        "https://api.sambanova.ai/v1",
        Some("SAMBANOVA_API_KEY"),
        ApiStyle::OpenAiCompatible,
        74,
        &["fast"],
    ));
    catalog.push(p(
        "scaleway",
        "Scaleway",
        ProviderKind::Cloud,
        "https://api.scaleway.com/ai/v1",
        Some("SCALEWAY_API_KEY"),
        ApiStyle::OpenAiCompatible,
        75,
        &[],
    ));
    catalog.push(p(
        "siliconflow",
        "SiliconFlow",
        ProviderKind::Cloud,
        "https://api.siliconflow.cn/v1",
        Some("SILICONFLOW_API_KEY"),
        ApiStyle::OpenAiCompatible,
        76,
        &[],
    ));
    catalog.push(p(
        "submind",
        "Submind",
        ProviderKind::Cloud,
        "https://api.submind.io/v1",
        Some("SUBMIND_API_KEY"),
        ApiStyle::OpenAiCompatible,
        77,
        &[],
    ));
    catalog.push(p(
        "tencent-hunyuan",
        "Tencent Hunyuan",
        ProviderKind::Cloud,
        "https://api.hunyuan.cloud.tencent.com/v1",
        Some("HUNYUAN_API_KEY"),
        ApiStyle::OpenAiCompatible,
        78,
        &[],
    ));
    catalog.push(p(
        "upstage",
        "Upstage",
        ProviderKind::Cloud,
        "https://api.upstage.ai/v1",
        Some("UPSTAGE_API_KEY"),
        ApiStyle::OpenAiCompatible,
        79,
        &[],
    ));
    catalog.push(p(
        "vercel-ai-gateway",
        "Vercel AI Gateway",
        ProviderKind::Gateway,
        "https://ai-gateway.vercel.sh/v1",
        Some("AI_GATEWAY_API_KEY"),
        ApiStyle::OpenAiCompatible,
        80,
        &["aggregator"],
    ));
    catalog.push(p(
        "voyage",
        "Voyage AI",
        ProviderKind::Cloud,
        "https://api.voyageai.com/v1",
        Some("VOYAGE_API_KEY"),
        ApiStyle::OpenAiCompatible,
        81,
        &[],
    ));
    catalog.push(p(
        "wandb",
        "W&B Inference",
        ProviderKind::Cloud,
        "https://inference.wandb.ai/v1",
        Some("WANDB_API_KEY"),
        ApiStyle::OpenAiCompatible,
        82,
        &[],
    ));
    catalog.push(p(
        "writer",
        "Writer",
        ProviderKind::Cloud,
        "https://api.writer.com/v1",
        Some("WRITER_API_KEY"),
        ApiStyle::OpenAiCompatible,
        83,
        &[],
    ));
    catalog.push(p(
        "zhipu",
        "Zhipu AI",
        ProviderKind::Cloud,
        "https://open.bigmodel.cn/api/paas/v4",
        Some("ZHIPU_API_KEY"),
        ApiStyle::OpenAiCompatible,
        84,
        &[],
    ));
    catalog.push(p(
        "ibm-watsonx",
        "IBM watsonx.ai",
        ProviderKind::Cloud,
        "https://us-south.ml.cloud.ibm.com/ml/v1/text/chat",
        Some("WATSONX_API_KEY"),
        ApiStyle::OpenAiCompatible,
        85,
        &["enterprise"],
    ));
    catalog.push(p(
        "baidu-qianfan",
        "Baidu Qianfan",
        ProviderKind::Cloud,
        "https://qianfan.baidubce.com/v2",
        Some("QIANFAN_API_KEY"),
        ApiStyle::OpenAiCompatible,
        86,
        &[],
    ));
    catalog.push(p(
        "volcengine-ark",
        "Volcengine Ark",
        ProviderKind::Cloud,
        "https://ark.cn-beijing.volces.com/api/v3",
        Some("ARK_API_KEY"),
        ApiStyle::OpenAiCompatible,
        87,
        &[],
    ));
    catalog.push(vision(p(
        "clarifai",
        "Clarifai",
        ProviderKind::Cloud,
        "https://api.clarifai.com/v2",
        Some("CLARIFAI_API_KEY"),
        ApiStyle::OpenAiCompatible,
        88,
        &["vision"],
    )));
    catalog.push(p(
        "modelscope",
        "ModelScope",
        ProviderKind::Cloud,
        "https://api-inference.modelscope.cn/v1",
        Some("MODELSCOPE_API_KEY"),
        ApiStyle::OpenAiCompatible,
        89,
        &[],
    ));

    // ---- Speech specialists ------------------------------------------------
    catalog.push(voice(p(
        "elevenlabs",
        "ElevenLabs",
        ProviderKind::Cloud,
        "https://api.elevenlabs.io/v1",
        Some("ELEVENLABS_API_KEY"),
        ApiStyle::Custom,
        90,
        &["tts", "stt", "voice"],
    )));
    catalog.push(p(
        "deepgram",
        "Deepgram",
        ProviderKind::Cloud,
        "https://api.deepgram.com/v1",
        Some("DEEPGRAM_API_KEY"),
        ApiStyle::Custom,
        91,
        &["stt"],
    ));
    catalog.push(p(
        "assemblyai",
        "AssemblyAI",
        ProviderKind::Cloud,
        "https://api.assemblyai.com/v2",
        Some("ASSEMBLYAI_API_KEY"),
        ApiStyle::Custom,
        92,
        &["stt"],
    ));
    catalog.push(voice(p(
        "cartesia",
        "Cartesia",
        ProviderKind::Cloud,
        "https://api.cartesia.ai/v1",
        Some("CARTESIA_API_KEY"),
        ApiStyle::Custom,
        93,
        &["tts", "voice"],
    )));
    catalog.push(voice(p(
        "playht",
        "PlayHT",
        ProviderKind::Cloud,
        "https://api.play.ht/api/v2",
        Some("PLAYHT_API_KEY"),
        ApiStyle::Custom,
        94,
        &["tts", "voice"],
    )));
    catalog.push(voice(vision(p(
        "nvidia-riva",
        "NVIDIA Riva",
        ProviderKind::Cloud,
        "https://integrate.api.nvidia.com/v1",
        Some("NVIDIA_API_KEY"),
        ApiStyle::NvidiaNim,
        95,
        &["tts", "stt", "voice", "vision"],
    ))));

    // ---- Local speech engines ----------------------------------------------
    catalog.push(voice(local(p(
        "kokoro",
        "Kokoro TTS (local)",
        ProviderKind::Local,
        "local://kokoro",
        None,
        ApiStyle::Custom,
        100,
        &["tts", "local", "voice"],
    ))));
    catalog.push(voice(local(p(
        "piper",
        "Piper TTS (local)",
        ProviderKind::Local,
        "local://piper",
        None,
        ApiStyle::Custom,
        101,
        &["tts", "local", "voice"],
    ))));
    catalog.push(local(p(
        "whisper-cpp",
        "whisper.cpp STT (local)",
        ProviderKind::Local,
        "local://whisper-cpp",
        None,
        ApiStyle::Custom,
        102,
        &["stt", "local"],
    )));
    catalog.push(voice(local(p(
        "f5-tts",
        "F5-TTS (local)",
        ProviderKind::Local,
        "local://f5-tts",
        None,
        ApiStyle::Custom,
        103,
        &["tts", "local", "voice"],
    ))));
    catalog.push(voice(local(p(
        "xtts",
        "XTTS (local)",
        ProviderKind::Local,
        "local://xtts",
        None,
        ApiStyle::Custom,
        104,
        &["tts", "local", "voice"],
    ))));
    catalog.push(voice(local(p(
        "chatterbox",
        "Chatterbox TTS (local)",
        ProviderKind::Local,
        "local://chatterbox",
        None,
        ApiStyle::Custom,
        105,
        &["tts", "local", "voice"],
    ))));
    catalog.push(voice(local(p(
        "fish-speech",
        "Fish Speech (local)",
        ProviderKind::Local,
        "local://fish-speech",
        None,
        ApiStyle::Custom,
        106,
        &["tts", "local", "voice"],
    ))));
    catalog.push(voice(local(p(
        "cosyvoice",
        "CosyVoice (local)",
        ProviderKind::Local,
        "local://cosyvoice",
        None,
        ApiStyle::Custom,
        107,
        &["tts", "local", "voice"],
    ))));
    catalog.push(voice(local(p(
        "gpt-sovits",
        "GPT-SoVITS (local)",
        ProviderKind::Local,
        "local://gpt-sovits",
        None,
        ApiStyle::Custom,
        108,
        &["tts", "local", "voice"],
    ))));
    catalog.push(voice(local(p(
        "openvoice",
        "OpenVoice (local)",
        ProviderKind::Local,
        "local://openvoice",
        None,
        ApiStyle::Custom,
        109,
        &["tts", "local", "voice"],
    ))));

    catalog.sort_by_key(|d| d.priority);
    catalog
}

/// `(id, name, local)` triples for the UI provider directory.
pub fn catalog_summary() -> Vec<(String, String, bool)> {
    default_catalog()
        .into_iter()
        .map(|d| (d.id.clone(), d.name.clone(), d.is_local()))
        .collect()
}

/// Numeric limits for a catalog model.
#[derive(Debug, Clone, Copy)]
struct Limits {
    context_window: u32,
    cost_tier: CostTier,
    ttft_ms: u32,
}

/// Boolean traits of a catalog model.
#[derive(Debug, Clone, Copy)]
struct Flags {
    voice_capable: bool,
    local: bool,
}

fn m(
    id: &str,
    provider_id: &str,
    model: &str,
    display_name: &str,
    limits: Limits,
    capabilities: &[TaskClass],
    flags: Flags,
) -> ModelDefinition {
    ModelDefinition {
        id: id.to_string(),
        provider_id: provider_id.to_string(),
        model: model.to_string(),
        display_name: display_name.to_string(),
        context_window: limits.context_window,
        cost_tier: limits.cost_tier,
        ttft_ms: limits.ttft_ms,
        capabilities: capabilities.to_vec(),
        /* The levels the provider documents for this model. Empty when the
        provider documents none, so the model gets no effort control. */
        effort_levels: crate::effort::documented_levels(provider_id, model)
            .map(|documented| {
                documented
                    .levels
                    .iter()
                    .map(|level| level.to_string())
                    .collect()
            })
            .unwrap_or_default(),
        voice_capable: flags.voice_capable,
        tts_capable: false,
        stt_capable: false,
        local: flags.local,
    }
}

/// Every task class except vision.
///
/// Vision is deliberately excluded: image input is a property of the
/// concrete model, not of the provider, and a text-only model must never be
/// offered for image analysis.
const ALL: &[TaskClass] = &[
    TaskClass::DeepCoding,
    TaskClass::FastToolCall,
    TaskClass::VoiceConversation,
    TaskClass::ArchitecturePlanning,
    TaskClass::CreativeContent,
    TaskClass::BackgroundMemory,
    TaskClass::Conversation,
];

/// Models that accept image input.
const VISION: &[TaskClass] = &[
    TaskClass::VisionAnalysis,
    TaskClass::FastToolCall,
    TaskClass::ArchitecturePlanning,
    TaskClass::CreativeContent,
];

/// Text-capable models that also accept image input.
const MULTIMODAL: &[TaskClass] = &[
    TaskClass::DeepCoding,
    TaskClass::FastToolCall,
    TaskClass::VoiceConversation,
    TaskClass::ArchitecturePlanning,
    TaskClass::VisionAnalysis,
    TaskClass::CreativeContent,
    TaskClass::BackgroundMemory,
];

const CODE: &[TaskClass] = &[
    TaskClass::DeepCoding,
    TaskClass::FastToolCall,
    TaskClass::ArchitecturePlanning,
];

const FAST: &[TaskClass] = &[
    TaskClass::FastToolCall,
    TaskClass::VoiceConversation,
    TaskClass::BackgroundMemory,
    TaskClass::Conversation,
];

/// Curated default model registry.
pub fn default_models() -> Vec<ModelDefinition> {
    vec![
        // NVIDIA NIM
        m(
            "nvidia-nim/nemotron-3.5-lightning",
            "nvidia-nim",
            "nvidia/nemotron-3.5-lightning-30b-a3b",
            "Nemotron 3.5 Lightning 30B (NIM)",
            Limits {
                context_window: 128_000,
                cost_tier: CostTier::Low,
                ttft_ms: 180,
            },
            ALL,
            Flags {
                voice_capable: true,
                local: false,
            },
        ),
        m(
            "nvidia-nim/nemotron-3.5-bolt",
            "nvidia-nim",
            "nvidia/nemotron-3.5-bolt-e4b",
            "Nemotron 3.5 Bolt 4B (NIM)",
            Limits {
                context_window: 32_000,
                cost_tier: CostTier::Free,
                ttft_ms: 90,
            },
            FAST,
            Flags {
                voice_capable: true,
                local: false,
            },
        ),
        m(
            "nvidia-nim/nemotron-3.5-super-vl",
            "nvidia-nim",
            "nvidia/nemotron-3.5-super-vl-120b-a12b",
            "Nemotron 3.5 Super VL 120B (NIM)",
            Limits {
                context_window: 128_000,
                cost_tier: CostTier::Low,
                ttft_ms: 260,
            },
            VISION,
            Flags {
                voice_capable: false,
                local: false,
            },
        ),
        m(
            "nvidia-nim/nemotron-3-nano-omni",
            "nvidia-nim",
            "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning",
            "Nemotron 3 Nano Omni 30B (NIM)",
            Limits {
                context_window: 128_000,
                cost_tier: CostTier::Free,
                ttft_ms: 220,
            },
            VISION,
            Flags {
                voice_capable: false,
                local: false,
            },
        ),
        // MiniMax
        m(
            "minimax/m2",
            "minimax",
            "MiniMax-M2",
            "MiniMax M2",
            Limits {
                context_window: 200_000,
                cost_tier: CostTier::Low,
                ttft_ms: 140,
            },
            ALL,
            Flags {
                voice_capable: true,
                local: false,
            },
        ),
        m(
            "minimax/3.1-flash",
            "minimax",
            "MiniMax-3.1-Flash",
            "MiniMax 3.1 Flash",
            Limits {
                context_window: 128_000,
                cost_tier: CostTier::Low,
                ttft_ms: 120,
            },
            FAST,
            Flags {
                voice_capable: true,
                local: false,
            },
        ),
        // Ollama (local)
        m(
            "ollama/qwen2.5-coder",
            "ollama",
            "qwen2.5-coder:7b",
            "Qwen2.5 Coder 7B (local)",
            Limits {
                context_window: 32_000,
                cost_tier: CostTier::Free,
                ttft_ms: 80,
            },
            CODE,
            Flags {
                voice_capable: true,
                local: true,
            },
        ),
        m(
            "ollama/llama3.1-8b",
            "ollama",
            "llama3.1:8b",
            "Llama 3.1 8B (local)",
            Limits {
                context_window: 128_000,
                cost_tier: CostTier::Free,
                ttft_ms: 90,
            },
            ALL,
            Flags {
                voice_capable: true,
                local: true,
            },
        ),
        // Laya / LAI (local)
        m(
            "laya-lai/laya-local",
            "laya-lai",
            "laya-local",
            "Laya Local (LAI)",
            Limits {
                context_window: 32_000,
                cost_tier: CostTier::Free,
                ttft_ms: 70,
            },
            ALL,
            Flags {
                voice_capable: true,
                local: true,
            },
        ),
        // OpenAI
        m(
            "openai/gpt-4o",
            "openai",
            "gpt-4o",
            "GPT-4o",
            Limits {
                context_window: 128_000,
                cost_tier: CostTier::Medium,
                ttft_ms: 250,
            },
            MULTIMODAL,
            Flags {
                voice_capable: true,
                local: false,
            },
        ),
        m(
            "openai/gpt-4o-mini",
            "openai",
            "gpt-4o-mini",
            "GPT-4o mini",
            Limits {
                context_window: 128_000,
                cost_tier: CostTier::Low,
                ttft_ms: 150,
            },
            MULTIMODAL,
            Flags {
                voice_capable: true,
                local: false,
            },
        ),
        // Anthropic
        m(
            "anthropic/claude-sonnet",
            "anthropic",
            "claude-sonnet-4-5",
            "Claude Sonnet 4.5",
            Limits {
                context_window: 200_000,
                cost_tier: CostTier::High,
                ttft_ms: 300,
            },
            CODE,
            Flags {
                voice_capable: false,
                local: false,
            },
        ),
        m(
            "anthropic/claude-haiku",
            "anthropic",
            "claude-haiku-4-5",
            "Claude Haiku 4.5",
            Limits {
                context_window: 200_000,
                cost_tier: CostTier::Low,
                ttft_ms: 180,
            },
            FAST,
            Flags {
                voice_capable: false,
                local: false,
            },
        ),
        // Google
        m(
            "google-gemini/gemini-flash",
            "google-gemini",
            "gemini-2.0-flash",
            "Gemini 2.0 Flash",
            Limits {
                context_window: 1_000_000,
                cost_tier: CostTier::Low,
                ttft_ms: 110,
            },
            MULTIMODAL,
            Flags {
                voice_capable: true,
                local: false,
            },
        ),
        // OpenRouter
        m(
            "openrouter/auto",
            "openrouter",
            "openrouter/auto",
            "OpenRouter Auto",
            Limits {
                context_window: 128_000,
                cost_tier: CostTier::Low,
                ttft_ms: 200,
            },
            MULTIMODAL,
            Flags {
                voice_capable: false,
                local: false,
            },
        ),
        // Groq
        m(
            "groq/llama-3.3-70b",
            "groq",
            "llama-3.3-70b-versatile",
            "Llama 3.3 70B (Groq)",
            Limits {
                context_window: 128_000,
                cost_tier: CostTier::Free,
                ttft_ms: 100,
            },
            ALL,
            Flags {
                voice_capable: true,
                local: false,
            },
        ),
        // DeepSeek
        m(
            "deepseek/deepseek-chat",
            "deepseek",
            "deepseek-chat",
            "DeepSeek Chat",
            Limits {
                context_window: 64_000,
                cost_tier: CostTier::Low,
                ttft_ms: 220,
            },
            CODE,
            Flags {
                voice_capable: false,
                local: false,
            },
        ),
        // Cerebras
        m(
            "cerebras/llama-3.3-70b",
            "cerebras",
            "llama-3.3-70b",
            "Llama 3.3 70B (Cerebras)",
            Limits {
                context_window: 128_000,
                cost_tier: CostTier::Free,
                ttft_ms: 80,
            },
            FAST,
            Flags {
                voice_capable: true,
                local: false,
            },
        ),
        // Together
        m(
            "together/llama-3.3-70b",
            "together",
            "meta-llama/Llama-3.3-70B-Instruct-Turbo",
            "Llama 3.3 70B (Together)",
            Limits {
                context_window: 128_000,
                cost_tier: CostTier::Low,
                ttft_ms: 160,
            },
            ALL,
            Flags {
                voice_capable: false,
                local: false,
            },
        ),
        // xAI
        m(
            "xai/grok-4",
            "xai",
            "grok-4",
            "Grok 4",
            Limits {
                context_window: 256_000,
                cost_tier: CostTier::High,
                ttft_ms: 240,
            },
            MULTIMODAL,
            Flags {
                voice_capable: false,
                local: false,
            },
        ),
        // Mistral
        m(
            "mistral/mistral-large",
            "mistral",
            "mistral-large-latest",
            "Mistral Large",
            Limits {
                context_window: 128_000,
                cost_tier: CostTier::Medium,
                ttft_ms: 230,
            },
            MULTIMODAL,
            Flags {
                voice_capable: false,
                local: false,
            },
        ),
    ]
}
