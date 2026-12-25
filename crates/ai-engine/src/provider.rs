use crate::prompt::{build_learning_user_prompt, SYSTEM_PROMPT};
use crate::schema::{parse_ai_rule_json, ParsedAiRuleOutput};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use vericode_core::{
    AiConnectionTestResult, AiProviderKind, NormalizedEmail, Redacted, VericodeError,
    VericodeResult,
};

/// Runtime request configuration for calling an AI provider. API key is never logged.
#[derive(Clone)]
pub struct AiRequestConfig {
    pub kind: AiProviderKind,
    pub base_url: String,
    pub api_key: Option<Redacted<String>>,
    pub model: String,
    pub timeout_secs: u32,
    pub max_retries: u32,
}

impl std::fmt::Debug for AiRequestConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiRequestConfig")
            .field("kind", &self.kind)
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "[REDACTED]"))
            .field("model", &self.model)
            .field("timeout_secs", &self.timeout_secs)
            .field("max_retries", &self.max_retries)
            .finish()
    }
}

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Serialize)]
struct OpenAiChatRequest<'a> {
    model: &'a str,
    temperature: f32,
    messages: Vec<ChatMessage<'a>>,
}

#[derive(Deserialize)]
struct OpenAiChatResponse {
    choices: Vec<OpenAiChoice>,
}

#[derive(Deserialize)]
struct OpenAiChoice {
    message: OpenAiMessage,
}

#[derive(Deserialize)]
struct OpenAiMessage {
    content: Option<String>,
}

#[derive(Serialize)]
struct OllamaChatRequest<'a> {
    model: &'a str,
    stream: bool,
    format: &'a str,
    messages: Vec<ChatMessage<'a>>,
}

#[derive(Deserialize)]
struct OllamaChatResponse {
    message: Option<OllamaMessage>,
}

#[derive(Deserialize)]
struct OllamaMessage {
    content: String,
}

#[derive(Deserialize)]
struct OllamaTagsResponse {
    models: Option<Vec<OllamaTagModel>>,
}

#[derive(Deserialize)]
struct OllamaTagModel {
    name: String,
}

fn build_http_client(timeout_secs: u32) -> VericodeResult<Client> {
    Client::builder()
        .timeout(Duration::from_secs(u64::from(timeout_secs.clamp(5, 180))))
        .build()
        .map_err(|err| VericodeError::Ai(format!("Failed to initialize HTTP client: {err}")))
}

fn normalized_base_url(base_url: &str) -> VericodeResult<String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty()
        || (!trimmed.starts_with("http://") && !trimmed.starts_with("https://"))
    {
        return Err(VericodeError::InvalidInput(
            "AI Base URL must start with http:// or https://".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

/// Tests connectivity to an OpenAI-compatible API or Ollama instance.
pub async fn test_ai_connection(
    config: &AiRequestConfig,
) -> VericodeResult<AiConnectionTestResult> {
    let base_url = normalized_base_url(&config.base_url)?;
    let model = config.model.trim();
    if model.is_empty() {
        return Err(VericodeError::InvalidInput(
            "AI model name must not be empty".to_string(),
        ));
    }

    let client = build_http_client(config.timeout_secs)?;
    let started = Instant::now();

    match config.kind {
        AiProviderKind::OpenAiCompatible => {
            let url = if base_url.ends_with("/v1") {
                format!("{base_url}/models")
            } else {
                format!("{base_url}/v1/models")
            };
            let mut req = client.get(&url);
            if let Some(key) = &config.api_key {
                if !key.expose().trim().is_empty() {
                    req = req.bearer_auth(key.expose().trim());
                }
            }
            let resp = req
                .send()
                .await
                .map_err(|err| VericodeError::Ai(format!("Failed to reach AI endpoint: {err}")))?;
            let status = resp.status();
            if !status.is_success() {
                return Err(VericodeError::Ai(format!(
                    "AI provider returned HTTP {status} on connection test"
                )));
            }
            let latency_ms = started.elapsed().as_millis() as u64;
            Ok(AiConnectionTestResult {
                ok: true,
                latency_ms,
                model: model.to_string(),
                message: format!("Connected to OpenAI-compatible endpoint ({latency_ms} ms)"),
            })
        }
        AiProviderKind::Ollama => {
            let url = format!("{base_url}/api/tags");
            let mut req = client.get(&url);
            if let Some(key) = &config.api_key {
                if !key.expose().trim().is_empty() {
                    req = req.bearer_auth(key.expose().trim());
                }
            }
            let resp = req
                .send()
                .await
                .map_err(|err| VericodeError::Ai(format!("Failed to reach Ollama server: {err}")))?;
            let status = resp.status();
            if !status.is_success() {
                return Err(VericodeError::Ai(format!(
                    "Ollama returned HTTP {status} on connection test"
                )));
            }
            let tags = resp.json::<OllamaTagsResponse>().await.ok();
            let model_found = tags
                .and_then(|t| t.models)
                .map(|models| {
                    models
                        .iter()
                        .any(|m| m.name == model || m.name.starts_with(&format!("{model}:")))
                })
                .unwrap_or(false);

            let latency_ms = started.elapsed().as_millis() as u64;
            let message = if model_found {
                format!("Connected to Ollama; model '{model}' is available ({latency_ms} ms)")
            } else {
                format!(
                    "Connected to Ollama ({latency_ms} ms); ensure model '{model}' is pulled locally"
                )
            };
            Ok(AiConnectionTestResult {
                ok: true,
                latency_ms,
                model: model.to_string(),
                message,
            })
        }
    }
}

/// Calls the configured AI provider to synthesize a structured local parsing rule.
pub async fn synthesize_parsing_rule(
    config: &AiRequestConfig,
    email: &NormalizedEmail,
    candidate_hint: Option<&str>,
) -> VericodeResult<ParsedAiRuleOutput> {
    let base_url = normalized_base_url(&config.base_url)?;
    let model = config.model.trim();
    if model.is_empty() {
        return Err(VericodeError::InvalidInput(
            "AI model name must not be empty".to_string(),
        ));
    }

    let client = build_http_client(config.timeout_secs)?;
    let user_prompt = build_learning_user_prompt(email, candidate_hint);
    let max_attempts = config.max_retries.min(3) + 1;

    let mut last_err: Option<VericodeError> = None;

    for attempt in 0..max_attempts {
        let result = match config.kind {
            AiProviderKind::OpenAiCompatible => {
                call_openai_chat(&client, &base_url, config.api_key.as_ref(), model, &user_prompt)
                    .await
            }
            AiProviderKind::Ollama => {
                call_ollama_chat(&client, &base_url, config.api_key.as_ref(), model, &user_prompt)
                    .await
            }
        };

        match result {
            Ok(raw_content) => return parse_ai_rule_json(&raw_content),
            Err(err) => {
                last_err = Some(err);
                if attempt + 1 < max_attempts {
                    tokio::time::sleep(Duration::from_millis(400 * u64::from(attempt + 1))).await;
                }
            }
        }
    }

    Err(last_err.unwrap_or_else(|| VericodeError::Ai("AI request failed".to_string())))
}

async fn call_openai_chat(
    client: &Client,
    base_url: &str,
    api_key: Option<&Redacted<String>>,
    model: &str,
    user_prompt: &str,
) -> VericodeResult<String> {
    let url = if base_url.ends_with("/chat/completions") {
        base_url.to_string()
    } else if base_url.ends_with("/v1") {
        format!("{base_url}/chat/completions")
    } else {
        format!("{base_url}/v1/chat/completions")
    };

    let body = OpenAiChatRequest {
        model,
        temperature: 0.0,
        messages: vec![
            ChatMessage {
                role: "system",
                content: SYSTEM_PROMPT,
            },
            ChatMessage {
                role: "user",
                content: user_prompt,
            },
        ],
    };

    let mut req = client.post(&url).json(&body);
    if let Some(key) = api_key {
        if !key.expose().trim().is_empty() {
            req = req.bearer_auth(key.expose().trim());
        }
    }

    let resp = req
        .send()
        .await
        .map_err(|err| VericodeError::Ai(format!("OpenAI-compatible request failed: {err}")))?;

    let status = resp.status();
    if !status.is_success() {
        return Err(VericodeError::Ai(format!(
            "OpenAI-compatible API returned HTTP {status}"
        )));
    }

    let parsed = resp
        .json::<OpenAiChatResponse>()
        .await
        .map_err(|err| VericodeError::Ai(format!("Invalid OpenAI-compatible JSON body: {err}")))?;

    parsed
        .choices
        .into_iter()
        .next()
        .and_then(|c| c.message.content)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| VericodeError::Ai("AI provider returned empty message content".to_string()))
}

async fn call_ollama_chat(
    client: &Client,
    base_url: &str,
    api_key: Option<&Redacted<String>>,
    model: &str,
    user_prompt: &str,
) -> VericodeResult<String> {
    let url = format!("{base_url}/api/chat");
    let body = OllamaChatRequest {
        model,
        stream: false,
        format: "json",
        messages: vec![
            ChatMessage {
                role: "system",
                content: SYSTEM_PROMPT,
            },
            ChatMessage {
                role: "user",
                content: user_prompt,
            },
        ],
    };

    let mut req = client.post(&url).json(&body);
    if let Some(key) = api_key {
        if !key.expose().trim().is_empty() {
            req = req.bearer_auth(key.expose().trim());
        }
    }

    let resp = req
        .send()
        .await
        .map_err(|err| VericodeError::Ai(format!("Ollama chat request failed: {err}")))?;

    let status = resp.status();
    if !status.is_success() {
        return Err(VericodeError::Ai(format!(
            "Ollama API returned HTTP {status}"
        )));
    }

    let parsed = resp
        .json::<OllamaChatResponse>()
        .await
        .map_err(|err| VericodeError::Ai(format!("Invalid Ollama JSON response: {err}")))?;

    parsed
        .message
        .map(|m| m.content)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| VericodeError::Ai("Ollama returned empty response content".to_string()))
}
