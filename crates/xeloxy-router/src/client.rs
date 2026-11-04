//! OpenAI-compatible provider client with Anthropic / Gemini / Ollama variants.

use serde_json::{json, Value};
use xeloxy_core::{ApiStyle, ChatMessage, ImagePart, ProviderDefinition, Result, XeloxyError};

/// A stateless HTTP client for one provider endpoint.
pub struct ProviderClient {
    http: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
    style: ApiStyle,
}

impl ProviderClient {
    pub fn new(def: &ProviderDefinition, api_key: Option<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .unwrap_or_default();
        Self {
            http,
            base_url: def.base_url.trim_end_matches('/').to_string(),
            api_key,
            style: def.api_style,
        }
    }

    /// One-shot chat completion returning the assistant text.
    pub async fn chat(
        &self,
        model: &str,
        messages: &[ChatMessage],
        temperature: f32,
        max_tokens: u32,
    ) -> Result<String> {
        let body = self.chat_body(model, messages, temperature, max_tokens, false);
        let response = self.post(self.completions_path(), &body).await?;
        let value: Value = response
            .json()
            .await
            .map_err(|e| XeloxyError::Engine(format!("provider returned invalid JSON: {e}")))?;
        extract_text(&value, self.style)
            .ok_or_else(|| XeloxyError::Engine("provider response had no text".into()))
    }

    /// Streaming chat completion; SSE deltas are concatenated into one string.
    pub async fn chat_stream(
        &self,
        model: &str,
        messages: &[ChatMessage],
        temperature: f32,
        max_tokens: u32,
    ) -> Result<String> {
        let body = self.chat_body(model, messages, temperature, max_tokens, true);
        let response = self.post(self.completions_path(), &body).await?;
        let text = response
            .text()
            .await
            .map_err(|e| XeloxyError::Engine(format!("stream read failed: {e}")))?;
        Ok(parse_sse_deltas(&text))
    }

    /// `GET {base}/models` returning the model id list.
    pub async fn list_models(&self) -> Result<Vec<String>> {
        let url = format!("{}/models", self.base_url);
        let mut request = self.http.get(&url);
        if let Some(key) = &self.api_key {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        let response = request
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("list_models request failed: {e}")))?;
        ensure_status(response.status())?;
        let value: Value = response
            .json()
            .await
            .map_err(|e| XeloxyError::Engine(format!("list_models returned invalid JSON: {e}")))?;
        let ids = value
            .get("data")
            .and_then(|d| d.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.get("id").and_then(|v| v.as_str()).map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        Ok(ids)
    }

    /// One-shot chat completion that carries image input.
    ///
    /// Images are sent as OpenAI-style `image_url` parts holding a data URI.
    /// Providers whose API style cannot express image parts are rejected
    /// rather than silently dropping the images.
    pub async fn chat_with_images(
        &self,
        model: &str,
        prompt: &str,
        images: &[ImagePart],
        temperature: f32,
        max_tokens: u32,
    ) -> Result<String> {
        if images.is_empty() {
            return Err(XeloxyError::Engine(
                "a vision request needs at least one image".into(),
            ));
        }
        if !self.style.supports_image_parts() {
            return Err(XeloxyError::Engine(format!(
                "the {} API style cannot carry image input",
                self.style.as_str()
            )));
        }
        let body = self.vision_body(model, prompt, images, temperature, max_tokens);
        let response = self.post(self.completions_path(), &body).await?;
        let value: Value = response
            .json()
            .await
            .map_err(|e| XeloxyError::Engine(format!("provider returned invalid JSON: {e}")))?;
        extract_text(&value, self.style)
            .ok_or_else(|| XeloxyError::Engine("provider response had no text".into()))
    }

    /// Build a multimodal request body without sending it.
    ///
    /// Used by tests and by the UI to show what would be transmitted.
    pub fn preview_vision_body(&self, prompt: &str, images: &[ImagePart]) -> Value {
        self.vision_body("", prompt, images, 0.2, 1024)
    }

    fn completions_path(&self) -> &'static str {
        match self.style {
            ApiStyle::Anthropic => "/messages",
            _ => "/chat/completions",
        }
    }

    /// Build a multimodal request body for the provider's API style.
    fn vision_body(
        &self,
        model: &str,
        prompt: &str,
        images: &[ImagePart],
        temperature: f32,
        max_tokens: u32,
    ) -> Value {
        let parts: Vec<Value> = images
            .iter()
            .map(|image| {
                json!({
                    "type": "image_url",
                    "image_url": {"url": image.data_uri()},
                })
            })
            .collect();
        match self.style {
            ApiStyle::Anthropic => {
                let mut content = vec![json!({"type": "text", "text": prompt})];
                content.extend(parts.into_iter().map(|part| {
                    let url = part
                        .get("image_url")
                        .and_then(|u| u.get("url"))
                        .and_then(|u| u.as_str())
                        .unwrap_or_default()
                        .to_string();
                    json!({
                        "type": "image",
                        "source": {
                            "type": "base64",
                            "media_type": url.split(";")
                                .next()
                                .and_then(|m| m.strip_prefix("data:"))
                                .unwrap_or("image/png"),
                            "data": url.split_once(",").map(|(_, d)| d).unwrap_or_default(),
                        },
                    })
                }));
                json!({
                    "model": model,
                    "messages": [{"role": "user", "content": content}],
                    "max_tokens": max_tokens,
                    "temperature": temperature,
                })
            }
            ApiStyle::Gemini => {
                let mut parts: Vec<Value> = vec![json!({"text": prompt})];
                parts.extend(images.iter().map(|image| {
                    json!({
                        "inline_data": {
                            "mime_type": image.mime_type,
                            "data": image.base64,
                        },
                    })
                }));
                json!({
                    "model": model,
                    "contents": [{"role": "user", "parts": parts}],
                    "generationConfig": {
                        "temperature": temperature,
                        "maxOutputTokens": max_tokens,
                    },
                })
            }
            _ => {
                let mut content = vec![json!({"type": "text", "text": prompt})];
                content.extend(parts);
                json!({
                    "model": model,
                    "messages": [{"role": "user", "content": content}],
                    "temperature": temperature,
                    "max_tokens": max_tokens,
                })
            }
        }
    }

    fn chat_body(
        &self,
        model: &str,
        messages: &[ChatMessage],
        temperature: f32,
        max_tokens: u32,
        stream: bool,
    ) -> Value {
        match self.style {
            ApiStyle::Anthropic => json!({
                "model": model,
                "messages": messages.iter()
                    .filter(|m| m.role != "system")
                    .map(|m| json!({"role": m.role, "content": m.content}))
                    .collect::<Vec<_>>(),
                "system": messages.iter()
                    .find(|m| m.role == "system")
                    .map(|m| m.content.clone())
                    .unwrap_or_default(),
                "max_tokens": max_tokens,
                "temperature": temperature,
                "stream": stream,
            }),
            ApiStyle::Gemini => json!({
                "contents": messages.iter()
                    .filter(|m| m.role != "system")
                    .map(|m| json!({"role": if m.role == "assistant" {"model"} else {"user"}, "parts": [{"text": m.content}]}))
                    .collect::<Vec<_>>(),
                "generationConfig": {
                    "temperature": temperature,
                    "maxOutputTokens": max_tokens,
                },
            }),
            _ => json!({
                "model": model,
                "messages": messages.iter()
                    .map(|m| json!({"role": m.role, "content": m.content}))
                    .collect::<Vec<_>>(),
                "temperature": temperature,
                "max_tokens": max_tokens,
                "stream": stream,
            }),
        }
    }

    async fn post(&self, path: &str, body: &Value) -> Result<reqwest::Response> {
        let url = if self.style == ApiStyle::Gemini {
            format!(
                "{}/models/{}:generateContent",
                self.base_url,
                body.get("model").and_then(|m| m.as_str()).unwrap_or("")
            )
        } else {
            format!("{}{}", self.base_url, path)
        };

        let mut request = self.http.post(&url).json(body);
        match self.style {
            ApiStyle::Anthropic => {
                if let Some(key) = &self.api_key {
                    request = request
                        .header("x-api-key", key)
                        .header("anthropic-version", "2023-06-01");
                }
            }
            ApiStyle::Gemini => {
                if let Some(key) = &self.api_key {
                    request = request.query(&[("key", key)]);
                }
            }
            _ => {
                if let Some(key) = &self.api_key {
                    request = request.header("Authorization", format!("Bearer {key}"));
                }
            }
        }

        let response = request
            .send()
            .await
            .map_err(|e| XeloxyError::Engine(format!("provider request failed: {e}")))?;
        ensure_status(response.status())?;
        Ok(response)
    }
}

fn ensure_status(status: reqwest::StatusCode) -> Result<()> {
    if status.is_success() {
        return Ok(());
    }
    Err(XeloxyError::Engine(format!(
        "provider returned HTTP {}",
        status.as_u16()
    )))
}

/// Pull the assistant text out of a provider response.
///
/// Reasoning models put their working in `reasoning_content` and may leave
/// `content` empty when the token budget ran out during reasoning, so the
/// reasoning text is used as a fallback rather than reporting no answer.
fn extract_text(value: &Value, style: ApiStyle) -> Option<String> {
    match style {
        ApiStyle::Anthropic => value
            .get("content")
            .and_then(|c| c.as_array())
            .and_then(|items| {
                items
                    .iter()
                    .filter_map(|item| item.get("text").and_then(|t| t.as_str()))
                    .next()
                    .map(String::from)
            }),
        ApiStyle::Gemini => value
            .pointer("/candidates/0/content/parts/0/text")
            .and_then(|t| t.as_str())
            .map(String::from),
        _ => value
            .pointer("/choices/0/message/content")
            .and_then(|t| t.as_str())
            .map(String::from)
            .or_else(|| {
                value
                    .pointer("/choices/0/message/reasoning_content")
                    .and_then(|t| t.as_str())
                    .map(String::from)
            })
            .or_else(|| {
                value
                    .pointer("/choices/0/delta/content")
                    .and_then(|t| t.as_str())
                    .map(String::from)
            }),
    }
}

/// Concatenate `choices[0].delta.content` from an SSE body.
pub fn parse_sse_deltas(body: &str) -> String {
    let mut out = String::new();
    for line in body.lines() {
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data == "[DONE]" {
            break;
        }
        if let Ok(value) = serde_json::from_str::<Value>(data) {
            if let Some(delta) = value
                .pointer("/choices/0/delta/content")
                .and_then(|t| t.as_str())
            {
                out.push_str(delta);
            }
        }
    }
    out
}
