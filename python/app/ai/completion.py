"""Simulated AI completion service with tool-calling sessions.

BUG 23: sessions keyed by conversation_id ONLY (no tenant prefix), so a
conversation id collision across tenants reads/writes another tenant's session.
BUG 24: handle_tool_result appends tool output to context history with no size
limit — unbounded context growth (memory + cost blow-up).
BUG 25: sessions are never expired/evicted — the session map grows forever.
"""
from __future__ import annotations

import time
from dataclasses import dataclass, field
from typing import Dict, List, Optional

SIMULATED_RESPONSES = [
    "Let me help you with that. ",
    "Based on the order data, ",
    "I can see the following: ",
    "The order status is currently ",
    "Here are the details you requested. ",
    "Processing your request now. ",
    "I've analyzed the information. ",
    "Is there anything else you need? ",
]


@dataclass
class ToolCallSession:
    tenant_id: str
    context_history: List[str] = field(default_factory=list)
    pending_tool_call_id: Optional[str] = None
    created_at: float = field(default_factory=time.time)


class AiCompletionService:
    def __init__(self) -> None:
        # BUG 25: never expired. BUG 23: keyed by conversation_id only.
        self._sessions: Dict[str, ToolCallSession] = {}

    def process_completion(self, tenant_id: str, request: dict) -> dict:
        messages = request.get("messages", [])
        conversation_id = request.get("conversationId") or request.get("conversation_id")
        tools = request.get("tools", [])

        last_message = ""
        if messages:
            last_message = messages[-1].get("content", "") or ""

        if tools and len(last_message) > 20:
            tool = tools[0]
            tool_call_id = f"call-{int(time.time() * 1000)}"
            if conversation_id:
                # BUG 23: cross-tenant collision possible (no tenant in key).
                self._sessions[conversation_id] = ToolCallSession(
                    tenant_id=tenant_id,
                    context_history=[last_message],
                    pending_tool_call_id=tool_call_id,
                )
            return {
                "status": "tool_call",
                "content": None,
                "toolCall": {
                    "id": tool_call_id,
                    "name": tool.get("name"),
                    "arguments": self._extract_query(last_message, tool.get("name")),
                },
                "tokensUsed": self.estimate_tokens(messages),
            }

        content = "".join(self._generate_chunks(last_message))
        return {
            "status": "complete",
            "content": content,
            "toolCall": None,
            "tokensUsed": self.estimate_tokens(messages),
        }

    def handle_tool_result(self, tenant_id: str, conversation_id: str, tool_call_id: str, output: str) -> dict:
        session = self._sessions.get(conversation_id)
        if session is None:
            return {"status": "error", "content": "No pending tool call for this conversation", "toolCall": None, "tokensUsed": 0}
        # BUG 24: no size limit on appended tool output.
        session.context_history.append(output)
        content = "".join(self._generate_chunks(output))
        # session removed after completing the tool round-trip
        self._sessions.pop(conversation_id, None)
        return {"status": "complete", "content": content, "toolCall": None, "tokensUsed": len(output) // 4 + 50}

    def generate_chunks(self, last_message: str) -> List[str]:
        return self._generate_chunks(last_message)

    def _generate_chunks(self, last_message: str) -> List[str]:
        chunks = list(SIMULATED_RESPONSES)
        if last_message and len(last_message) > 20:
            chunks.append("Additionally, based on your detailed query, ")
            chunks.append("I recommend reviewing the full order history. ")
        return chunks

    def estimate_tokens(self, messages: List[dict]) -> int:
        total = 50
        for m in messages:
            total += len(m.get("content", "") or "") // 4
        return total + 200

    def _extract_query(self, message: str, tool_name: Optional[str]) -> str:
        # unescaped interpolation into a JSON-looking argument string
        return f'{{"query": "{message}", "tool": "{tool_name}"}}'
