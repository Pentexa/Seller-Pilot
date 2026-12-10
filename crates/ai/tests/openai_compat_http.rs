//! OpenAI uyumlu istemci sözleşme testleri (`wiremock`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::time::Duration;

use sellerpilot_ai::openai_compat::{OpenAiCompatClient, OpenAiCompatConfig};
use sellerpilot_ai::{LlmClient, LlmRequest};
use sellerpilot_domain::DomainError;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn config(base_url: String) -> OpenAiCompatConfig {
    OpenAiCompatConfig::new(base_url, "test-key", Duration::from_secs(5)).unwrap()
}

fn request() -> LlmRequest {
    LlmRequest {
        model: "small".to_owned(),
        system: "sistem".to_owned(),
        user: "kullanıcı".to_owned(),
        max_output_tokens: 64,
    }
}

#[tokio::test]
async fn parses_completion_and_usage() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(header("authorization", "Bearer test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"{
                "choices": [{"message": {"content": "{\"title\":\"Yeni Baslik\"}"}}],
                "usage": {"prompt_tokens": 120, "completion_tokens": 30}
            }"#,
        ))
        .mount(&server)
        .await;

    let client = OpenAiCompatClient::new(config(server.uri())).unwrap();
    let response = client.complete(&request()).await.unwrap();

    assert!(response.text.contains("Yeni Baslik"));
    assert_eq!(response.usage.input_tokens, 120);
    assert_eq!(response.usage.output_tokens, 30);

    let requests = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(body["model"], "small");
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["max_tokens"], 64);
}

#[tokio::test]
async fn rate_limit_is_transient() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&server)
        .await;
    let client = OpenAiCompatClient::new(config(server.uri())).unwrap();

    let result = client.complete(&request()).await;

    assert!(matches!(result, Err(DomainError::AiTransient(_))));
}

#[tokio::test]
async fn bad_request_is_permanent() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400))
        .mount(&server)
        .await;
    let client = OpenAiCompatClient::new(config(server.uri())).unwrap();

    let result = client.complete(&request()).await;

    assert!(matches!(result, Err(DomainError::AiPermanent(_))));
}

#[tokio::test]
async fn malformed_response_is_permanent() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
        .mount(&server)
        .await;
    let client = OpenAiCompatClient::new(config(server.uri())).unwrap();

    let result = client.complete(&request()).await;

    assert!(matches!(result, Err(DomainError::AiPermanent(_))));
}

#[tokio::test]
async fn null_content_is_permanent_error() {
    // Mercury 3 gibi reasoning modelleri çıktı sınırını düşünmeye harcayıp
    // `content: null` döndürebilir; bu net bir hataya dönüşmeli.
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"{"choices":[{"message":{"content":null}}],"usage":{"prompt_tokens":10,"completion_tokens":10}}"#,
        ))
        .mount(&server)
        .await;
    let client = OpenAiCompatClient::new(config(server.uri())).unwrap();

    let result = client.complete(&request()).await;

    assert!(matches!(result, Err(DomainError::AiPermanent(_))));
}
