//! AI completion sim + tool-calling sessions.
//!
//! BUG 23: sessions keyed by conversation_id only (no tenant prefix) — one
//! tenant can resume another tenant's session.
//! BUG 24: handle_tool_result appends output to context_history unbounded.
//! BUG 25: sessions are never expired/evicted — the map grows forever.
use std::collections::HashMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

pub const SIMULATED_RESPONSES: &[&str] = &[
    "Based on the analysis, ",
    "the data shows ",
    "a clear trend toward ",
    "increased efficiency ",
    "in the target metrics. ",
    "I recommend ",
    "focusing on the top 3 ",
    "contributing factors.",
];

#[derive(Debug, Deserialize)]
pub struct Message {
    pub role: String,
    pub content: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct CompletionRequest {
    pub model: Option<String>,
    #[serde(default)]
    pub messages: Vec<Message>,
    #[serde(default)]
    pub tools: Vec<ToolDefinition>,
    pub conversation_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ToolCallResult {
    pub conversation_id: String,
    pub output: String,
}

#[derive(Debug, Serialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Serialize)]
pub struct CompletionResponse {
    pub status: String,
    pub content: Option<String>,
    pub tool_call: Option<ToolCall>,
    pub tokens: i64,
}

struct ToolCallSession {
    #[allow(dead_code)]
    tenant_id: String,
    context_history: Vec<String>,
    #[allow(dead_code)]
    pending_tool_call_id: String,
}

pub struct AiCompletionService {
    sessions: Mutex<HashMap<String, ToolCallSession>>,
}

impl AiCompletionService {
    pub fn new() -> Self {
        AiCompletionService {
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn process_completion(&self, req: &CompletionRequest, tenant_id: &str) -> CompletionResponse {
        let tokens = Self::estimate_tokens(req);
        if !req.tools.is_empty() {
            return self.handle_tool_call_request(req, tenant_id, tokens);
        }
        let content: String = SIMULATED_RESPONSES.concat();
        CompletionResponse {
            status: "completed".to_string(),
            content: Some(content),
            tool_call: None,
            tokens,
        }
    }

    pub fn generate_chunks(&self, req: &CompletionRequest) -> Vec<String> {
        let mut chunks: Vec<String> = SIMULATED_RESPONSES.iter().map(|s| s.to_string()).collect();
        if let Some(last) = req.messages.last() {
            if let Some(content) = &last.content {
                if content.chars().count() > 20 {
                    let head: String = content.chars().take(20).collect();
                    chunks.push(format!("Regarding your point about {}... ", head));
                    chunks.push("this is particularly relevant.".to_string());
                }
            }
        }
        chunks
    }

    pub fn handle_tool_result(
        &self,
        result: &ToolCallResult,
        _tenant_id: &str,
    ) -> Result<CompletionResponse, String> {
        let mut sessions = self.sessions.lock().unwrap();
        // BUG 23: lookup by conversation_id only, no tenant scoping.
        let session = sessions
            .get_mut(&result.conversation_id)
            .ok_or_else(|| format!("No active session for conversation: {}", result.conversation_id))?;

        // BUG 24: unbounded append of tool output.
        session
            .context_history
            .push(format!("tool_result: {}", result.output));

        let generated = Self::simulate_generation(&session.context_history);
        let tokens = (generated.len() / 4) as i64;
        sessions.remove(&result.conversation_id);

        Ok(CompletionResponse {
            status: "completed".to_string(),
            content: Some(generated),
            tool_call: None,
            tokens,
        })
    }

    pub fn estimate_tokens(req: &CompletionRequest) -> i64 {
        let mut tokens: i64 = 50;
        for msg in &req.messages {
            if let Some(c) = &msg.content {
                tokens += (c.len() / 4) as i64;
            }
        }
        tokens + 200
    }

    fn handle_tool_call_request(
        &self,
        req: &CompletionRequest,
        tenant_id: &str,
        tokens: i64,
    ) -> CompletionResponse {
        let selected = &req.tools[0];
        let conversation_id = req
            .conversation_id
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

        let mut context_history = Vec::new();
        for msg in &req.messages {
            context_history.push(format!(
                "{}: {}",
                msg.role,
                msg.content.clone().unwrap_or_default()
            ));
        }
        let tool_call_id = format!("call_{}", &uuid::Uuid::new_v4().to_string()[..8]);

        // BUG 25: inserted, never expired.
        self.sessions.lock().unwrap().insert(
            conversation_id,
            ToolCallSession {
                tenant_id: tenant_id.to_string(),
                context_history,
                pending_tool_call_id: tool_call_id.clone(),
            },
        );

        let arguments = format!("{{\"query\": \"{}\"}}", Self::extract_query(req));
        CompletionResponse {
            status: "requires_action".to_string(),
            content: None,
            tool_call: Some(ToolCall {
                id: tool_call_id,
                name: selected.name.clone(),
                arguments,
            }),
            tokens,
        }
    }

    fn extract_query(req: &CompletionRequest) -> String {
        if let Some(last) = req.messages.last() {
            if let Some(c) = &last.content {
                if c.chars().count() > 50 {
                    return c.chars().take(50).collect();
                }
                return c.clone();
            }
        }
        "default query".to_string()
    }

    fn simulate_generation(context: &[String]) -> String {
        format!(
            "Based on the tool results and context:\nAnalyzed {} context entries. \
             The tool execution confirms the initial hypothesis. \
             Recommendation: proceed with the outlined approach.",
            context.len()
        )
    }
}
