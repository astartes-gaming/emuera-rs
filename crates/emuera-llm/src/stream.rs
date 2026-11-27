use std::time::Instant;

use serde::Deserialize;
use serde_json::Value;

use crate::{CancelToken, ChatResponse, ChatUsage, LlmClient, LlmError, client::extract_content};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamChunk {
    pub delta_content: String,
    pub delta_reasoning: Option<String>,
    pub finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct Event {
    model: Option<String>,
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<ChatUsage>,
}

#[derive(Deserialize)]
struct Choice {
    index: Option<usize>,
    delta: Option<Delta>,
    finish_reason: Option<String>,
}

#[derive(Default, Deserialize)]
struct Delta {
    #[serde(default)]
    content: Value,
    reasoning_content: Option<String>,
    reasoning: Option<String>,
}

fn apply_event(
    line: &[u8],
    response: &mut ChatResponse,
    on_chunk: &mut impl FnMut(StreamChunk),
) -> Result<bool, LlmError> {
    let line = std::str::from_utf8(line).map_err(|e| LlmError::Parse(e.to_string()))?;
    let Some(data) = line.strip_prefix("data:").map(str::trim).filter(|data| !data.is_empty()) else {
        return Ok(false);
    };
    if data == "[DONE]" {
        return Ok(true);
    }
    let event: Event = serde_json::from_str(data).map_err(|e| LlmError::Parse(e.to_string()))?;
    if let Some(model) = event.model.filter(|model| !model.trim().is_empty()) {
        response.model = model;
    }
    if let Some(usage) = event.usage {
        response.usage = Some(usage);
    }
    if let Some(choice) = event.choices.into_iter().find(|choice| choice.index.unwrap_or(0) == 0) {
        let delta = choice.delta.unwrap_or_default();
        let chunk = StreamChunk {
            delta_content: extract_content(&delta.content),
            delta_reasoning: delta.reasoning_content.or(delta.reasoning),
            finish_reason: choice.finish_reason,
        };
        response.content.push_str(&chunk.delta_content);
        if let Some(reasoning) = &chunk.delta_reasoning {
            response.reasoning_content.get_or_insert_with(String::new).push_str(reasoning);
        }
        if let Some(reason) = &chunk.finish_reason {
            response.finish_reason = Some(reason.clone());
        }
        on_chunk(chunk);
    }
    Ok(false)
}

pub(crate) async fn read_stream(
    client: &LlmClient,
    mut stream: reqwest::Response,
    model: String,
    started: Instant,
    cancel: Option<&CancelToken>,
    on_chunk: &mut impl FnMut(StreamChunk),
) -> Result<ChatResponse, LlmError> {
    let mut response = ChatResponse {
        model,
        content: String::new(),
        reasoning_content: None,
        finish_reason: None,
        usage: None,
        elapsed_ms: 0,
    };
    let mut pending = Vec::new();
    let mut done = false;
    let mut total_bytes = 0;
    while !done {
        let Some(bytes) = stream.chunk().await.map_err(|e| client.http_error(e))? else {
            apply_event(&pending, &mut response, on_chunk)?;
            break;
        };
        total_bytes += bytes.len();
        if total_bytes > 8 * 1024 * 1024 {
            return Err(LlmError::Parse("ストリーミング応答が 8 MiB を超えました".into()));
        }
        let mut lines = bytes.split(|byte| *byte == b'\n').peekable();
        while let Some(line) = lines.next() {
            pending.extend_from_slice(line);
            if lines.peek().is_none() {
                break;
            }
            done = apply_event(&pending, &mut response, on_chunk)?;
            pending.clear();
            if let Some(error) = cancel.and_then(CancelToken::error) {
                return Err(error);
            }
            if done {
                break;
            }
        }
    }
    response.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(response)
}
