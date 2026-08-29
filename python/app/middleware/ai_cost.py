"""AI cost rate-limit middleware (filter order 4).

Applies only to /api/ai/completions. Deducts an estimated cost from an hourly
per-tenant budget before letting the request through.

BUG 31: the deduct is a non-atomic get-then-put on a plain dict (lost updates).
BUG 32: the hourly window is reset with clear() while other threads may be
reading/writing — a window-reset race that can wipe or double-count spend.
BUG 33: cost is deducted BEFORE calling downstream and never rolled back on
failure — a 500 still burns budget.
BUG 34: estimated cost uses float math (750 * 0.00003) — drift + wrong compares.
"""
from __future__ import annotations

import time

from starlette.middleware.base import BaseHTTPMiddleware
from starlette.requests import Request
from starlette.responses import JSONResponse

DEFAULT_HOURLY_BUDGET = 10.0
WINDOW_S = 3600.0
ESTIMATED_TOKENS = 750
GPT4_COST_PER_TOKEN = 0.00003


class AiCostRateLimitMiddleware(BaseHTTPMiddleware):
    def __init__(self, app) -> None:
        super().__init__(app)
        self._hourly_spend: dict[str, float] = {}  # BUG 34: float money
        self._window_start = time.monotonic()

    async def dispatch(self, request: Request, call_next):
        if request.url.path != "/api/ai/completions":
            return await call_next(request)

        tenant_id = getattr(request.state, "tenant_id", None)
        if tenant_id is None:
            return await call_next(request)

        now = time.monotonic()
        if now - self._window_start > WINDOW_S:
            # BUG 32: clear() racing with concurrent reads/writes.
            self._hourly_spend.clear()
            self._window_start = now

        estimated_cost = ESTIMATED_TOKENS * GPT4_COST_PER_TOKEN  # BUG 34
        current = self._hourly_spend.get(tenant_id, 0.0)
        if current + estimated_cost > DEFAULT_HOURLY_BUDGET:
            return JSONResponse(
                status_code=429,
                content={"error": "AI hourly budget exceeded", "tenant": tenant_id},
            )
        # BUG 31: non-atomic RMW. BUG 33: deduct before downstream, no rollback.
        self._hourly_spend[tenant_id] = current + estimated_cost
        return await call_next(request)
