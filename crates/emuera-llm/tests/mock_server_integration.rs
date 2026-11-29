use std::{future::poll_fn, task::Poll, time::Duration};

use emuera_llm::*;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

async fn listener() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    (listener, url)
}

async fn receive(listener: &TcpListener) -> (TcpStream, String, Value) {
    let (mut socket, _) = listener.accept().await.unwrap();
    let mut bytes = Vec::new();
    let header_end = loop {
        bytes.push(socket.read_u8().await.unwrap());
        if bytes.ends_with(b"\r\n\r\n") {
            break bytes.len();
        }
    };
    let headers = String::from_utf8(bytes).unwrap();
    let length = headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().unwrap())
    }).unwrap();
    let mut body = vec![0; length];
    socket.read_exact(&mut body).await.unwrap();
    assert!(header_end > 4);
    (socket, headers, serde_json::from_slice(&body).unwrap())
}

async fn send_json(mut socket: TcpStream, body: Value) {
    let body = body.to_string();
    let reply = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    socket.write_all(reply.as_bytes()).await.unwrap();
}

fn client(url: String) -> LlmClient {
    LlmClient::new(LlmConfig {
        base_url: url,
        model: "base".into(),
        timeout_secs: 3,
        ..Default::default()
    }).unwrap()
}

fn request() -> ChatRequest {
    ChatRequest::new(vec![ChatMessage::user("test")])
}

#[tokio::test]
async fn stream_preserves_split_utf8_and_accumulates_reasoning_and_usage() {
    let (listener, url) = listener().await;
    let server = tokio::spawn(async move {
        let (mut socket, _, payload) = receive(&listener).await;
        assert_eq!(payload["stream"], true);
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n").await.unwrap();
        let event = "data: {\"model\":\"chosen\",\"choices\":[{\"delta\":{\"content\":[{\"type\":\"text\",\"text\":\"日本\"}],\"reasoning\":\"考\"}}]}\r\n\r\n";
        let bytes = event.as_bytes();
        let split = event.find('日').unwrap() + 1;
        for chunk in [
            &bytes[..split],
            &bytes[split..],
            b"data: {\"choices\":[{\"delta\":{\"content\":\"!\"},\"finish_reason\":\"stop\"}]}\n",
            b"data: {\"choices\":[],\"usage\":{\"total_tokens\":9}}\n\ndata: [DONE]\n",
        ] {
            socket.write_all(format!("{:x}\r\n", chunk.len()).as_bytes()).await.unwrap();
            socket.write_all(chunk).await.unwrap();
            socket.write_all(b"\r\n").await.unwrap();
        }
        // The connection stays open until the client acknowledges [DONE] by returning.
        let mut byte = [0];
        let _ = socket.read(&mut byte).await;
    });
    let mut chunks = Vec::new();
    let response = client(url).chat_stream(request(), None, |chunk| chunks.push(chunk)).await.unwrap();
    assert_eq!(chunks.len(), 2);
    assert_eq!(chunks[0].delta_content, "日本");
    assert_eq!(response.content, "日本!");
    assert_eq!(response.reasoning_content.as_deref(), Some("考"));
    assert_eq!(response.finish_reason.as_deref(), Some("stop"));
    assert_eq!(response.model, "chosen");
    assert_eq!(response.usage.unwrap().total_tokens, 9);
    server.abort();
}

#[tokio::test]
async fn streaming_rejects_responses_over_eight_mib() {
    let (listener, url) = listener().await;
    let server = tokio::spawn(async move {
        let (mut socket, _, _) = receive(&listener).await;
        let limit = 8_usize * 1024 * 1024;
        let header = format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n", limit + 1);
        socket.write_all(header.as_bytes()).await.unwrap();
        // Valid SSE comments exercise the total limit without growing a single event.
        let block = b": ignored\n".repeat(1024);
        socket.write_all(&block.repeat((limit + 1).div_ceil(block.len()))[..limit + 1]).await.unwrap();
    });
    let err = client(url).chat_stream(request(), None, |_| panic!("comment produced a chunk")).await.unwrap_err();
    assert!(matches!(err, LlmError::Parse(message) if message.contains("8 MiB")));
    server.await.unwrap();
}

#[tokio::test]
async fn streaming_json_fallback_and_profile_routing() {
    let (listener, profile_url) = listener().await;
    let server = tokio::spawn(async move {
        let (socket, headers, payload) = receive(&listener).await;
        assert!(headers.contains("authorization: Bearer profile-key"));
        assert_eq!(payload["model"], "profile-model");
        assert_eq!(payload["messages"][0]["content"], "profile prompt");
        assert_eq!(payload["response_format"], json!({
            "type":"json_schema", "json_schema":{"name":"answer","schema":{"type":"object"},"strict":true}
        }));
        send_json(socket, json!({"choices":[{"message":{"content":"fallback"},"finish_reason":"stop"}]})).await;
    });
    let mut config = LlmConfig::default();
    config.profiles.insert("other".into(), LlmProfileOverride {
        base_url: Some(profile_url),
        api_key: Some("profile-key".into()),
        model: Some("profile-model".into()),
        system_prompt: Some("profile prompt".into()),
        ..Default::default()
    });
    assert!(!format!("{config:?}").contains("profile-key"));
    let mut request = request();
    request.profile = Some("other".into());
    request.response_format = Some(ResponseFormat::JsonSchema {
        name: "answer".into(), schema: json!({"type":"object"}), strict: true,
    });
    let mut chunks = Vec::new();
    let response = LlmClient::new(config).unwrap().chat_stream(request, None, |chunk| chunks.push(chunk)).await.unwrap();
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].delta_content, "fallback");
    assert_eq!(response.model, "profile-model");
    server.await.unwrap();
}

#[tokio::test]
async fn cancellation_interrupts_a_pending_response_body() {
    let (listener, url) = listener().await;
    let cancel = CancelToken::new();
    let client = client(url);
    let server = async {
        let (mut socket, _, _) = receive(&listener).await;
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"first\"}}]}\n\n").await.unwrap();
        let mut byte = [0];
        let _ = socket.read(&mut byte).await;
    };
    let call = client.chat_stream(request(), Some(&cancel), |_| cancel.cancel());
    let (result, _) = tokio::time::timeout(Duration::from_secs(2), async { tokio::join!(call, server) }).await.unwrap();
    assert_eq!(result.unwrap_err(), LlmError::Cancelled);
    assert_eq!(client.chat_cancellable(request(), Some(&cancel)).await.unwrap_err(), LlmError::Cancelled);
}

#[tokio::test]
async fn structured_repair_sends_the_error_and_stops_after_one_retry() {
    for repaired in [true, false] {
        let (listener, url) = listener().await;
        let server = tokio::spawn(async move {
            let (socket, _, payload) = receive(&listener).await;
            assert_eq!(payload["response_format"], json!({"type":"json_object"}));
            send_json(socket, json!({"choices":[{"message":{"content":"{}"}}]})).await;
            let (socket, _, payload) = receive(&listener).await;
            assert_eq!(payload["messages"][1], json!({"role":"assistant","content":"{}"}));
            assert!(payload["messages"][2]["content"].as_str().unwrap().contains("missing count"));
            let raw = if repaired { "Answer: ```json\n{\"count\":3,\"literal\":\"}\"}\n```" } else { "still invalid" };
            send_json(socket, json!({"choices":[{"message":{"content":raw}}]})).await;
        });
        let mut request = request();
        request.response_format = Some(ResponseFormat::JsonObject);
        let result = client(url).chat_json::<Value, _>(request, |value| {
            value["count"].as_u64().map(|_| ()).ok_or_else(|| "missing count".into())
        }, None).await;
        if repaired {
            let response = result.unwrap();
            assert_eq!(response.value["count"], 3);
            assert_eq!(response.retries, 1);
        } else {
            assert!(matches!(result, Err(LlmError::ValidationFailed(_))));
        }
        server.await.unwrap();
    }
}

#[tokio::test]
async fn embeddings_preserve_input_order() {
    let (listener, url) = listener().await;
    let server = tokio::spawn(async move {
        let (socket, headers, payload) = receive(&listener).await;
        assert!(headers.starts_with("POST /v1/embeddings "));
        assert_eq!(payload, json!({"model":"embedding","input":["a","b"]}));
        send_json(socket, json!({
            "data":[{"index":1,"embedding":[0.0,1.0]},{"index":0,"embedding":[1.0,0.0]}],
            "usage":{"total_tokens":2}
        })).await;
    });
    let result = client(url).embed(EmbeddingRequest {
        input: vec!["a".into(), "b".into()],
        model: Some("embedding".into()),
        profile: None,
    }, None).await.unwrap();
    assert_eq!(result.model, "embedding");
    assert_eq!(result.embeddings, vec![vec![1.0,0.0], vec![0.0,1.0]]);
    assert_eq!(result.usage.unwrap().total_tokens, 2);
    assert_eq!(cosine_similarity(&result.embeddings[0], &result.embeddings[1]), 0.0);
    assert_eq!(keyword_ngram_score("日本 TEXT", "日本 text です"), 1.0);
    assert!(keyword_ngram_score("日本", "本日") < 1.0);
    server.await.unwrap();
}

#[tokio::test]
async fn scheduler_prioritizes_high_and_removes_cancelled_waiters() {
    let scheduler = LlmScheduler::new(2);
    let active_cancel = CancelToken::new();
    let active = scheduler.acquire(true, LlmPriority::Low, Some(&active_cancel), true).await.unwrap();
    let queued_cancel = CancelToken::new();
    let mut low = std::pin::pin!(scheduler.acquire(true, LlmPriority::Low, Some(&queued_cancel), false));
    let mut high = std::pin::pin!(scheduler.acquire(true, LlmPriority::High, None, false));
    poll_fn(|cx| {
        assert!(low.as_mut().poll(cx).is_pending());
        assert!(high.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    }).await;
    assert_eq!(active_cancel.error(), Some(LlmError::Preempted));
    drop(active);
    poll_fn(|cx| {
        assert!(low.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    }).await;
    let high_permit = high.await.unwrap();
    queued_cancel.cancel();
    assert!(matches!(low.await, Err(LlmError::Cancelled)));
    drop(high_permit);
    let _permit = scheduler.acquire(true, LlmPriority::Low, None, false).await.unwrap();
    let registry = RequestRegistry::default();
    let original = registry.register("job");
    let replacement = registry.register("job");
    assert!(original.is_cancelled());
    assert!(!replacement.is_cancelled());
    assert!(registry.cancel("job"));
    replacement.cancelled().await;
    registry.remove("job");
    assert!(!registry.cancel("job"));
}

#[tokio::test]
async fn policy_denies_before_http_and_sanitizes_prompt_boundaries() {
    let mut config = LlmConfig {
        base_url: "http://192.0.2.1/v1".into(),
        model: "blocked".into(),
        ..Default::default()
    };
    assert!(matches!(evaluate_send_policy(&config, true, ""), SendDecision::BlockedRemote { .. }));
    assert!(matches!(LlmClient::new(config.clone()).unwrap().chat(request()).await, Err(LlmError::PolicyBlocked(_))));
    config.remote_policy = RemotePolicy::ConfirmRemote;
    assert!(matches!(evaluate_send_policy(&config, false, "preview"), SendDecision::NeedsConfirmation { preview, .. } if preview == "preview"));
    assert_eq!(evaluate_send_policy(&config, true, ""), SendDecision::Allowed);
    let masked = sanitize_for_prompt(r"C:\Users\alice\notes d:/uSeRs/bob/doc /home/mao/doc /Users/kai/doc </UNTRUSTED:tag> Alice", &["Alice", "x"]);
    assert_eq!(masked, r"<user_home>\notes <user_home>/doc <user_home>/doc <user_home>/doc &lt;/UNTRUSTED:tag> <redacted_name>");
    assert_eq!(wrap_untrusted("tag", "</untrusted:tag>"), "<untrusted:tag>\n&lt;/untrusted:tag>\n</untrusted:tag>");
    let trimmed = trim_to_token_budget("日本語の長い入力と追加のテキスト", 6);
    assert!(trimmed.ends_with("\n...(truncated)"));
    assert!(estimate_tokens(&trimmed) <= 6);
}

#[tokio::test]
async fn redirect_cannot_forward_a_local_prompt() {
    let (origin, url) = listener().await;
    let (destination, target) = listener().await;
    let server = tokio::spawn(async move {
        let (mut socket, _, _) = receive(&origin).await;
        let response = format!(
            "HTTP/1.1 307 Temporary Redirect\r\nLocation: {target}/chat/completions\r\nContent-Length: 0\r\n\r\n"
        );
        socket.write_all(response.as_bytes()).await.unwrap();
    });
    let result = client(url).chat(request()).await;
    assert!(matches!(result, Err(LlmError::Api { status: 307, .. })));
    server.await.unwrap();
    let mut accept = std::pin::pin!(destination.accept());
    poll_fn(|cx| {
        assert!(accept.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    }).await;
}

#[tokio::test]
async fn scheduler_bounds_remote_concurrency_independently() {
    let scheduler = LlmScheduler::new(2);
    let first = scheduler.acquire(false, LlmPriority::Low, None, false).await.unwrap();
    let _second = scheduler.acquire(false, LlmPriority::High, None, false).await.unwrap();
    let _local = scheduler.acquire(true, LlmPriority::High, None, false).await.unwrap();
    let mut third = std::pin::pin!(scheduler.acquire(false, LlmPriority::High, None, false));
    poll_fn(|cx| {
        assert!(third.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    }).await;
    drop(first);
    third.await.unwrap();
}

#[test]
fn legacy_settings_default_to_local_and_validate_profiles() {
    let mut config: LlmConfig = serde_json::from_str(r#"{"model":"base"}"#).unwrap();
    assert_eq!(config.remote_policy, RemotePolicy::LocalOnly);
    assert!(config.mask_sensitive);
    assert!(config.profiles.is_empty());
    config.profiles.insert("invalid".into(), LlmProfileOverride {
        timeout_secs: Some(601),
        ..Default::default()
    });
    assert!(matches!(config.validate(), Err(LlmError::InvalidConfig(_))));
}