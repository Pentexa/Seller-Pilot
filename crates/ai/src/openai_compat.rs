//! OpenAI uyumlu LLM sağlayıcısı (chat completions).
//!
//! Sağlayıcı bağımsız [`LlmClient`] arayüzünün HTTP implementasyonu; farklı
//! sağlayıcılar aynı şemayı konuştuğu sürece yalnızca `base_url` değişir.

use std::fmt;
use std::time::Duration;

use sellerpilot_domain::DomainError;
use serde::Deserialize;

use crate::client::{LlmClient, LlmRequest, LlmResponse, TokenUsage};

/// Sağlayıcı ayarları. API anahtarı `Debug` çıktısında maskelenir.
pub struct OpenAiCompatConfig {
    base_url: String,
    api_key: String,
    timeout: Duration,
}

impl OpenAiCompatConfig {
    /// Ayarları doğrular.
    pub fn new(
        base_url: impl Into<String>,
        api_key: impl Into<String>,
        timeout: Duration,
    ) -> Result<Self, DomainError> {
        let base_url = base_url.into();
        let api_key = api_key.into();
        if base_url.trim().is_empty() {
            return Err(DomainError::InvariantViolated("base_url boş olamaz"));
        }
        if api_key.is_empty() {
            return Err(DomainError::InvariantViolated("API anahtarı boş olamaz"));
        }
        if timeout.is_zero() {
            return Err(DomainError::InvariantViolated("timeout pozitif olmalı"));
        }
        Ok(Self {
            base_url,
            api_key,
            timeout,
        })
    }

    /// Sağlayıcı taban adresi.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }
}

impl fmt::Debug for OpenAiCompatConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenAiCompatConfig")
            .field("base_url", &self.base_url)
            .field("api_key", &"***")
            .field("timeout", &self.timeout)
            .finish()
    }
}

/// OpenAI uyumlu sohbet tamamlama istemcisi.
#[derive(Debug)]
pub struct OpenAiCompatClient {
    http: reqwest::Client,
    config: OpenAiCompatConfig,
}

impl OpenAiCompatClient {
    /// Sert timeout'lu HTTP istemcisi kurar (`AGENTS.md` madde 7).
    pub fn new(config: OpenAiCompatConfig) -> Result<Self, DomainError> {
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .user_agent(concat!("sellerpilot/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| DomainError::Config("HTTP istemcisi kurulamadı"))?;
        Ok(Self { http, config })
    }
}

impl LlmClient for OpenAiCompatClient {
    async fn complete(&self, request: &LlmRequest) -> Result<LlmResponse, DomainError> {
        let url = format!(
            "{}/chat/completions",
            self.config.base_url.trim_end_matches('/')
        );
        let body = serde_json::json!({
            "model": request.model,
            "messages": [
                { "role": "system", "content": request.system },
                { "role": "user", "content": request.user },
            ],
            "max_tokens": request.max_output_tokens,
        });

        let response = self
            .http
            .post(&url)
            .bearer_auth(&self.config.api_key)
            .json(&body)
            .send()
            .await
            .map_err(|error| DomainError::AiTransient(format!("LLM bağlantı hatası: {error}")))?;

        let status = response.status();
        let bytes = response
            .bytes()
            .await
            .map_err(|error| DomainError::AiTransient(format!("LLM gövdesi okunamadı: {error}")))?;

        if !status.is_success() {
            let message = format!(
                "LLM {}: {}",
                status.as_u16(),
                truncate(&String::from_utf8_lossy(&bytes), 200)
            );
            return Err(match status.as_u16() {
                408 | 429 | 500..=599 => DomainError::AiTransient(message),
                _ => DomainError::AiPermanent(message),
            });
        }

        let parsed: ChatCompletionDto = serde_json::from_slice(&bytes)
            .map_err(|_| DomainError::AiPermanent("LLM yanıtı ayrıştırılamadı".to_owned()))?;
        let text = parsed
            .choices
            .first()
            .and_then(|choice| choice.message.content.clone())
            .ok_or_else(|| {
                DomainError::AiPermanent(
                    "LLM içerik döndürmedi (reasoning çıktı sınırını tüketmiş olabilir)".to_owned(),
                )
            })?;

        Ok(LlmResponse {
            text,
            usage: TokenUsage {
                input_tokens: parsed.usage.prompt_tokens,
                output_tokens: parsed.usage.completion_tokens,
            },
        })
    }
}

#[derive(Debug, Deserialize)]
struct ChatCompletionDto {
    choices: Vec<ChoiceDto>,
    usage: UsageDto,
}

#[derive(Debug, Deserialize)]
struct ChoiceDto {
    message: MessageDto,
}

#[derive(Debug, Deserialize)]
struct MessageDto {
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UsageDto {
    prompt_tokens: i64,
    completion_tokens: i64,
}

/// Yanıt gövdesini karakter sınırından keser (log/PII güvenliği).
fn truncate(text: &str, max_chars: usize) -> String {
    let mut truncated: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        truncated.push('…');
    }
    truncated
}
