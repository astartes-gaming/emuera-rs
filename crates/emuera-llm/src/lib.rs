//! OpenAI-compatible HTTP LLM client and configuration store.

mod client;
mod comfyui;
mod config;

pub use client::{
    ChatMessage, ChatRequest, ChatResponse, ChatRole, ChatUsage, ConnectionTestResult, LlmClient,
    LlmError, ModelInfo,
};
pub use comfyui::{
    ComfyConnectionTestResult, ComfyGenerateRequest, ComfyGeneratedImage, ComfyLatentType,
    ComfyLoaderMode, ComfyModelCatalog, ComfyPresetSuggestion, ComfyProgress, ComfyUiClient,
    ComfyUiConfig, MAX_COMFY_IMAGE_BYTES, build_workflow_prompt, compose_prompts,
    evaluate_comfyui_send_policy, needs_external_components, resolve_seed, suggest_comfy_preset,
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
