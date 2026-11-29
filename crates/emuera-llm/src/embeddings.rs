use std::{collections::HashSet, time::Instant};

use serde::{Deserialize, Serialize};

use crate::{CancelToken, ChatUsage, LlmClient, LlmError, scheduler::cancellable};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmbeddingRequest {
    pub input: Vec<String>,
    pub model: Option<String>,
    pub profile: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddingResponse {
    pub model: String,
    pub embeddings: Vec<Vec<f32>>,
    pub usage: Option<ChatUsage>,
    pub elapsed_ms: u64,
}

#[derive(Serialize)]
struct Payload<'a> {
    input: &'a [String],
    model: &'a str,
}

#[derive(Deserialize)]
struct ApiResponse {
    model: Option<String>,
    data: Vec<Embedding>,
    usage: Option<ChatUsage>,
}

#[derive(Deserialize)]
struct Embedding {
    index: usize,
    embedding: Vec<f32>,
}

impl LlmClient {
    pub async fn embed(&self, request: EmbeddingRequest, cancel: Option<&CancelToken>) -> Result<EmbeddingResponse, LlmError> {
        cancellable(cancel, async {
            let client = self.resolve_client(request.profile.as_deref())?;
            let model = request.model.as_deref().map(str::trim).filter(|model| !model.is_empty())
                .unwrap_or_else(|| client.config().model.trim());
            if model.is_empty() || request.input.is_empty() {
                return Err(LlmError::InvalidConfig("埋め込みにはモデルと入力が必要です".into()));
            }
            let started = Instant::now();
            let payload = Payload { model, input: &request.input };
            let body = client.post_json("/embeddings", &payload).await?.bytes().await
                .map_err(|e| client.http_error(e))?;
            let mut parsed: ApiResponse = serde_json::from_slice(&body)
                .map_err(|e| LlmError::Parse(e.to_string()))?;
            parsed.data.sort_by_key(|item| item.index);
            if parsed.data.len() != request.input.len()
                || parsed.data.iter().enumerate().any(|(i, item)| i != item.index) {
                return Err(LlmError::Parse("埋め込みのインデックスが入力と一致しません".into()));
            }
            Ok(EmbeddingResponse {
                model: parsed.model.filter(|model| !model.trim().is_empty()).unwrap_or_else(|| model.to_owned()),
                embeddings: parsed.data.into_iter().map(|item| item.embedding).collect(),
                usage: parsed.usage,
                elapsed_ms: started.elapsed().as_millis() as u64,
            })
        }).await
    }
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() {
        return 0.0;
    }
    let (mut dot, mut norm_a, mut norm_b) = (0.0, 0.0, 0.0);
    for (&x, &y) in a.iter().zip(b) {
        let (x, y) = (f64::from(x), f64::from(y));
        dot += x * y;
        norm_a += x * x;
        norm_b += y * y;
    }
    let score = dot / (norm_a * norm_b).sqrt();
    if score.is_finite() { score.clamp(-1.0, 1.0) as f32 } else { 0.0 }
}

fn keywords(text: &str) -> HashSet<String> {
    let mut tokens = HashSet::new();
    let mut word = String::new();
    let mut previous = None;
    for ch in text.to_lowercase().chars().chain([' ']) {
        if matches!(ch, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ac00}'..='\u{d7af}' | '\u{20000}'..='\u{323af}') {
            if !word.is_empty() {
                tokens.insert(std::mem::take(&mut word));
            }
            tokens.insert(ch.to_string());
            if let Some(first) = previous {
                tokens.insert([first, ch].into_iter().collect());
            }
            previous = Some(ch);
        } else {
            previous = None;
            if ch.is_alphanumeric() {
                word.push(ch);
            } else if !word.is_empty() {
                tokens.insert(std::mem::take(&mut word));
            }
        }
    }
    tokens
}

pub fn keyword_ngram_score(query: &str, document: &str) -> f32 {
    let query = keywords(query);
    if query.is_empty() {
        return 0.0;
    }
    query.intersection(&keywords(document)).count() as f32 / query.len() as f32
}
