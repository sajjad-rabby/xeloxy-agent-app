# Provider marks

Provider marks are resolved locally and deterministically. XELOXY does not
request a logo from a provider, a CDN, or an icon API at runtime.

## Resolution order

`crates/xeloxy-ui/src/assets/modules/provider-marks.js` resolves a provider by
its stable catalogue ID:

1. A provider in the vendored licensed table uses its licensed SVG path.
2. A provider without a licensed path that runs on this machine uses
   XELOXY's original local-runtime mark.
3. Any other provider uses a monogram and a colour derived from its stable ID.

A licensed mark takes precedence over the local fallback. This keeps a known
local product, such as Ollama, recognisable while still giving unbranded local
endpoints an honest XELOXY mark.

The resolver receives the backend's `definition.local` value. A display name
alone never decides whether an endpoint is local.

## Source and licence

The licensed paths were copied from Simple Icons icon set **16.34.0**, obtained
from the locally available `@iconify-json/simple-icons` package **1.2.99**.
Both the package metadata and the icon-set metadata declare **CC0-1.0**.

Only the selected path bodies are vendored. XELOXY has no runtime npm
dependency for provider marks, and the release binary embeds the complete
resolver module.

The 33 mappings are:

| XELOXY provider ID | Simple Icons slug |
|---|---|
| `nvidia-nim` | `nvidia` |
| `nvidia-riva` | `nvidia` |
| `minimax` | `minimax` |
| `ollama` | `ollama` |
| `openai` | `openai` |
| `anthropic` | `anthropic` |
| `google-gemini` | `googlegemini` |
| `google-vertex` | `googlecloud` |
| `openrouter` | `openrouter` |
| `opencode-zen` | `opencode` |
| `opencode-go` | `opencode` |
| `deepseek` | `deepseek` |
| `mistral` | `mistralai` |
| `perplexity` | `perplexity` |
| `azure-openai` | `microsoftazure` |
| `amazon-bedrock` | `amazonwebservices` |
| `github-copilot` | `githubcopilot` |
| `lm-studio` | `lmstudio` |
| `huggingface` | `huggingface` |
| `gitlab-duo` | `gitlab` |
| `moonshot` | `moonshotai` |
| `replicate` | `replicate` |
| `scaleway` | `scaleway` |
| `vercel-ai-gateway` | `vercel` |
| `ibm-watsonx` | `ibmwatson` |
| `baidu-qianfan` | `baidu` |
| `clarifai` | `clarifai` |
| `modelscope` | `modelscope` |
| `elevenlabs` | `elevenlabs` |
| `deepgram` | `deepgram` |
| `cloudflare` | `cloudflare` |
| `databricks` | `databricks` |
| `ionos` | `ionos` |

## Verification

Run the focused resolver tests from the repository root:

```powershell
node --test tools/ui-smoke/provider-marks.test.mjs
```

The `xeloxy-ui` Rust suite also checks that the resolver is embedded in the
release module registry and contains no remote URL or fetch call.
