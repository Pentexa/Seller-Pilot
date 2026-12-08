//! Sağlayıcıdan bağımsız LLM istemcisi sözleşmesi.

use std::future::Future;

use sellerpilot_domain::DomainError;

/// LLM isteği.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlmRequest {
    /// Kullanılacak model kimliği.
    pub model: String,
    /// Sistem talimatı.
    pub system: String,
    /// Kullanıcı girdisi.
    pub user: String,
    /// Çıktı token üst sınırı.
    pub max_output_tokens: u32,
}

/// Token kullanımı.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenUsage {
    /// Girdi tokenları.
    pub input_tokens: i64,
    /// Çıktı tokenları.
    pub output_tokens: i64,
}

/// LLM yanıtı.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlmResponse {
    /// Üretilen metin.
    pub text: String,
    /// Faturalanacak kullanım.
    pub usage: TokenUsage,
}

/// Sağlayıcıdan bağımsız LLM istemcisi.
///
/// `AGENTS.md` madde 7: implementasyon sert timeout ve sınırlı retry uygulamalıdır.
/// Geçici sağlayıcı arızası [`DomainError::AiTransient`], kalıcı hata
/// [`DomainError::AiPermanent`] ile bildirilir.
pub trait LlmClient: Send + Sync {
    /// İsteği tamamlar.
    fn complete(
        &self,
        request: &LlmRequest,
    ) -> impl Future<Output = Result<LlmResponse, DomainError>> + Send;
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    struct MockLlm {
        response: String,
    }

    impl LlmClient for MockLlm {
        async fn complete(&self, _request: &LlmRequest) -> Result<LlmResponse, DomainError> {
            Ok(LlmResponse {
                text: self.response.clone(),
                usage: TokenUsage {
                    input_tokens: 10,
                    output_tokens: 5,
                },
            })
        }
    }

    #[tokio::test]
    async fn mock_client_satisfies_trait() {
        let client = MockLlm {
            response: "merhaba".to_owned(),
        };
        let request = LlmRequest {
            model: "small".to_owned(),
            system: "s".to_owned(),
            user: "u".to_owned(),
            max_output_tokens: 16,
        };
        let response = client.complete(&request).await.unwrap();
        assert_eq!(response.text, "merhaba");
        assert_eq!(response.usage.input_tokens, 10);
    }
}
