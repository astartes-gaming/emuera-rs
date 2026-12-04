use serde::{Deserialize, Serialize};

use crate::{LlmConfig, RemotePolicy};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SendDecision {
    Allowed,
    NeedsConfirmation { endpoint: String, preview: String },
    BlockedRemote { endpoint: String },
}

pub fn evaluate_send_policy(config: &LlmConfig, user_confirmed_remote: bool, preview: &str) -> SendDecision {
    let endpoint = || config.normalized_base_url().unwrap_or_else(|_| config.base_url.clone());
    evaluate_send_policy_for(config.is_loopback(), config.remote_policy, endpoint, user_confirmed_remote, preview)
}

pub(crate) fn evaluate_send_policy_for(
    is_loopback: bool,
    policy: RemotePolicy,
    endpoint: impl FnOnce() -> String,
    user_confirmed_remote: bool,
    preview: &str,
) -> SendDecision {
    if is_loopback {
        return SendDecision::Allowed;
    }
    match policy {
        RemotePolicy::LocalOnly => SendDecision::BlockedRemote { endpoint: endpoint() },
        RemotePolicy::ConfirmRemote if !user_confirmed_remote => SendDecision::NeedsConfirmation {
            endpoint: endpoint(),
            preview: preview.to_owned(),
        },
        _ => SendDecision::Allowed,
    }
}

fn escape_tags(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut escaped = String::with_capacity(text.len());
    let mut start = 0;
    for (index, _) in lower.match_indices('<') {
        if lower[index..].starts_with("<untrusted:") || lower[index..].starts_with("</untrusted:") {
            escaped.push_str(&text[start..index]);
            escaped.push_str("&lt;");
            start = index + 1;
        }
    }
    escaped.push_str(&text[start..]);
    escaped
}

pub fn sanitize_for_prompt(text: &str, extra_redact: &[&str]) -> String {
    let lower = text.to_ascii_lowercase();
    let mut result = String::with_capacity(text.len());
    let mut start = 0;
    for (index, ch) in lower.char_indices() {
        if index < start {
            continue;
        }
        let rest = &lower[index..];
        let prefix = if ch.is_ascii_alphabetic()
            && (rest[1..].starts_with(":\\users\\") || rest[1..].starts_with(":/users/")) {
            9
        } else if rest.starts_with("/home/") {
            6
        } else if rest.starts_with("/users/") {
            7
        } else {
            continue;
        };
        let name = &text[index + prefix..];
        let length = name.find(|c: char| c.is_whitespace() || "/\\\"'<>,;".contains(c)).unwrap_or(name.len());
        if length > 0 {
            result.push_str(&text[start..index]);
            result.push_str("<user_home>");
            start = index + prefix + length;
        }
    }
    result.push_str(&text[start..]);
    let mut names: Vec<_> = extra_redact.iter().copied().filter(|name| name.chars().nth(1).is_some()).collect();
    names.sort_unstable_by_key(|name| std::cmp::Reverse(name.len()));
    for name in names {
        result = result.replace(name, "<redacted_name>");
    }
    escape_tags(&result)
}

pub fn wrap_untrusted(tag: &str, content: &str) -> String {
    let tag = tag.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('\r', "&#13;").replace('\n', "&#10;");
    format!("<untrusted:{tag}>\n{}\n</untrusted:{tag}>", escape_tags(content))
}

/// Chat messages for a conversation history (`(role, text)` oldest first): the newest turns that
/// fit in `max_tokens`, in chronological order. Roles other than `assistant` are sent as `user`.
pub fn bounded_history<'a>(
    turns: impl DoubleEndedIterator<Item = (&'a str, &'a str)>, max_tokens: usize,
) -> Vec<crate::ChatMessage> {
    let mut remaining = max_tokens;
    let mut kept = Vec::new();
    for (role, text) in turns.rev() {
        let cost = estimate_tokens(text).max(1);
        if cost > remaining {
            break;
        }
        remaining -= cost;
        kept.push(if role.eq_ignore_ascii_case("assistant") {
            crate::ChatMessage::assistant(text)
        } else {
            crate::ChatMessage::user(text)
        });
    }
    kept.reverse();
    kept
}

pub fn estimate_tokens(text: &str) -> usize {
    let ascii = text.bytes().filter(u8::is_ascii).count();
    ascii.div_ceil(4) + text.chars().filter(|c| !c.is_ascii()).count()
}

pub fn trim_to_token_budget(text: &str, max_tokens: usize) -> String {
    trim_head_to_token_budget(text, max_tokens)
}

pub fn trim_head_to_token_budget(text: &str, max_tokens: usize) -> String {
    if estimate_tokens(text) <= max_tokens {
        return text.to_owned();
    }
    const MARKER: &str = "\n...(truncated)";
    let marker = if max_tokens >= estimate_tokens(MARKER) { MARKER } else { "" };
    let mut units = max_tokens.saturating_mul(4).saturating_sub(marker.len());
    let mut end = 0;
    for ch in text.chars() {
        let cost = if ch.is_ascii() { 1 } else { 4 };
        if units < cost {
            break;
        }
        units -= cost;
        end += ch.len_utf8();
    }
    format!("{}{marker}", &text[..end])
}
