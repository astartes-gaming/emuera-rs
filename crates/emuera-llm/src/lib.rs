//! OpenAI-compatible HTTP LLM client and configuration store.

mod client;
mod config;

pub use client::{
    ChatMessage, ChatRequest, ChatResponse, ChatRole, ChatUsage, ConnectionTestResult, LlmClient,
    LlmError, ModelInfo,
};
pub use config::{LLM_CONFIG_FILE_NAME, LlmConfig, ReasoningEffort, load_config, save_config};

mod embeddings;
mod policy;
mod scheduler;
mod stream;
mod structured;

pub use config::{LlmProfileOverride, RemotePolicy};
pub use embeddings::{EmbeddingRequest, EmbeddingResponse, cosine_similarity, keyword_ngram_score};
pub use policy::{SendDecision, bounded_history, estimate_tokens, evaluate_send_policy, sanitize_for_prompt, trim_head_to_token_budget, trim_to_token_budget, wrap_untrusted};
pub use scheduler::{CancelToken, LlmPermit, LlmPriority, LlmScheduler, RequestRegistry};
pub use stream::StreamChunk;
pub use structured::{ResponseFormat, StructuredResponse};
