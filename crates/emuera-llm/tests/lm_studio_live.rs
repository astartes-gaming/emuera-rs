//! Manual live LM Studio verification test (run explicitly with `--ignored`).

use emuera_llm::{LlmClient, LlmConfig, ReasoningEffort};

#[tokio::test]
#[ignore = "requires local LM Studio with a loaded model"]
async fn lm_studio_live_connection_test() {
    let base_url = std::env::var("EMUERA_LLM_TEST_URL")
        .unwrap_or_else(|_| "http://localhost:1234/v1".to_owned());
    let model = std::env::var("EMUERA_LLM_TEST_MODEL")
        .unwrap_or_else(|_| "gemma4-12b-qat-uncensored-hauhaucs-balanced".to_owned());

    let cfg = LlmConfig {
        enabled: true,
        base_url,
        model: model.clone(),
        reasoning_effort: Some(ReasoningEffort::None),
        temperature: Some(0.2),
        max_tokens: Some(64),
        timeout_secs: 60,
        ..LlmConfig::default()
    };

    let client = LlmClient::new(cfg).expect("valid LM Studio config");
    let models = client.list_models().await.expect("/v1/models should respond");
    assert!(
        models.iter().any(|m| m.id == model),
        "expected model `{model}` in /v1/models, got: {:?}",
        models.iter().map(|m| &m.id).collect::<Vec<_>>()
    );

    let result = client.test_connection(None).await;
    println!(
        "LM Studio live test => ok={}, model={}, elapsed_ms={}, models_count={:?}, reply={:?}, error={:?}",
        result.ok, result.model, result.elapsed_ms, result.models_count, result.reply, result.error
    );
    assert!(result.ok, "connection test failed: {:?}", result.error);
    assert!(!result.reply.trim().is_empty(), "reply was empty");
}
