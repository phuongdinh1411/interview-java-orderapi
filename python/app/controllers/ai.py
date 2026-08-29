"""AI completion endpoints under /api/ai.

BUG 18: the SSE stream sets no timeout / no keepalive — a stalled generator
holds the connection open indefinitely (Java analog: new SseEmitter(0L) = never
times out).
BUG 19: no on-disconnect / on-error / on-complete callbacks — client
disconnects aren't detected, resources leak.
BUG 20: streaming work runs on a fixed 2-worker pool shared across all tenants
— 3 concurrent streams starve.
BUG 21: exceptions inside the generator are swallowed (logged only, like
printStackTrace) instead of being surfaced to the client as an error event.
BUG 22: usage is recorded BEFORE the stream runs, so a failed/aborted stream is
still billed.
"""
from __future__ import annotations

import asyncio
import time
from concurrent.futures import ThreadPoolExecutor
from typing import Any

from fastapi import APIRouter, Request
from fastapi.responses import JSONResponse, StreamingResponse

router = APIRouter(prefix="/api/ai", tags=["ai"])

# BUG 20: fixed 2-worker pool shared by every streaming request.
_stream_executor = ThreadPoolExecutor(max_workers=2)


def _tenant(request: Request) -> str:
    return getattr(request.state, "tenant_id", "acme")


@router.post("/completions")
async def completions(request: Request) -> JSONResponse:
    body = await request.json()
    tenant = _tenant(request)
    svc = request.app.state.ai_completion_service
    usage = request.app.state.ai_usage_service

    model = body.get("model", "gpt-4")
    messages = body.get("messages", [])
    estimated = svc.estimate_tokens(messages)

    # canAfford check is separate from record (see usage BUG 30)
    if not usage.can_afford(tenant, model, estimated):
        return JSONResponse(status_code=402, content={"error": "Budget exceeded for tenant", "tenant": tenant})

    result = svc.process_completion(tenant, body)
    usage.record_usage(tenant, model, result.get("tokensUsed", 0))
    return JSONResponse(content=result)


@router.post("/completions/stream")
async def completions_stream(request: Request) -> StreamingResponse:
    body = await request.json()
    tenant = _tenant(request)
    svc = request.app.state.ai_completion_service
    usage = request.app.state.ai_usage_service

    model = body.get("model", "gpt-4")
    messages = body.get("messages", [])
    last_message = messages[-1].get("content", "") if messages else ""
    tokens = svc.estimate_tokens(messages)

    # BUG 22: bill up-front, before a single chunk is produced.
    usage.record_usage(tenant, model, tokens)

    chunks = svc.generate_chunks(last_message)

    async def event_generator():
        try:
            for chunk in chunks:
                # BUG 20: block the shared 2-worker pool for pacing.
                await asyncio.get_event_loop().run_in_executor(_stream_executor, time.sleep, 0.1)
                yield f"data: {chunk}\n\n"
            yield "data: [DONE]\n\n"
        except Exception:  # BUG 21: swallow — never emit an error event
            import traceback

            traceback.print_exc()

    # BUG 18/19: no timeout, no disconnect/complete handling.
    return StreamingResponse(event_generator(), media_type="text/event-stream")


@router.post("/completions/tool-result")
async def tool_result(request: Request) -> JSONResponse:
    body = await request.json()
    tenant = _tenant(request)
    svc = request.app.state.ai_completion_service
    result = svc.handle_tool_result(
        tenant,
        body.get("conversationId") or body.get("conversation_id"),
        body.get("toolCallId") or body.get("tool_call_id"),
        body.get("output", ""),
    )
    return JSONResponse(content=result)


@router.get("/usage")
async def usage(request: Request) -> JSONResponse:
    tenant = _tenant(request)
    data = request.app.state.ai_usage_service.get_usage_by_tenant(tenant)
    # drop the raw-map reference from the wire payload (still exposed in-process)
    data = {k: v for k, v in data.items() if k != "_rawSpendMap"}
    return JSONResponse(content=data)
