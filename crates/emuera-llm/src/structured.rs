use std::time::Instant;

use serde::{Serialize, Serializer, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{CancelToken, ChatMessage, ChatRequest, ChatUsage, LlmClient, LlmError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResponseFormat {
    JsonObject,
    JsonSchema { name: String, schema: Value, strict: bool },
}

impl Serialize for ResponseFormat {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::JsonObject => json!({"type": "json_object"}),
            Self::JsonSchema { name, schema, strict } => json!({
                "type": "json_schema",
                "json_schema": {"name": name, "schema": schema, "strict": strict},
            }),
        }.serialize(serializer)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructuredResponse<T> {
    pub value: T,
    pub raw: String,
    pub validated_json: Value,
    pub retries: u8,
    pub model: String,
    pub usage: Option<ChatUsage>,
    pub elapsed_ms: u64,
}

fn parse_json(text: &str) -> Result<Value, serde_json::Error> {
    let error = match serde_json::from_str(text) {
        Ok(value) => return Ok(value),
        Err(error) => error,
    };
    for fenced in text.split("```").skip(1).step_by(2) {
        let json = fenced.strip_prefix("json").unwrap_or(fenced);
        if let Ok(value) = serde_json::from_str(json) {
            return Ok(value);
        }
    }
    if let Some(start) = text.find('{') {
        // The JSON parser handles balanced braces and escapes inside strings.
        return serde_json::Deserializer::from_str(&text[start..])
            .into_iter().next().unwrap_or(Err(error));
    }
    Err(error)
}

impl LlmClient {
    pub async fn chat_json<T, V>(
        &self,
        mut request: ChatRequest,
        validator: V,
        cancel: Option<&CancelToken>,
    ) -> Result<StructuredResponse<T>, LlmError>
    where
        T: DeserializeOwned,
        V: Fn(&Value) -> Result<(), String>,
    {
        let started = Instant::now();
        let mut response = self.chat_cancellable(request.clone(), cancel).await?;
        let validate = |raw: &str| {
            let json = parse_json(raw).map_err(|e| e.to_string())?;
            validator(&json)?;
            let value = serde_json::from_value(json.clone()).map_err(|e| e.to_string())?;
            Ok((value, json))
        };
        let (value, validated_json, retries) = match validate(&response.content) {
            Ok((value, json)) => (value, json, 0),
            Err(error) => {
                request.messages.push(ChatMessage::assistant(response.content));
                request.messages.push(ChatMessage::user(format!(
                    "Return only valid JSON matching the requested schema. Correct this error: {error}"
                )));
                response = self.chat_cancellable(request, cancel).await?;
                let (value, json) = validate(&response.content).map_err(LlmError::ValidationFailed)?;
                (value, json, 1)
            }
        };
        Ok(StructuredResponse {
            value,
            raw: response.content,
            validated_json,
            retries,
            model: response.model,
            usage: response.usage,
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    }
}
