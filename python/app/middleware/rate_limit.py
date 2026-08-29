"""Rate-limit middleware (filter order 1).

BUG 10: the limit is GLOBAL (one shared counter) rather than per-tenant, so one
noisy tenant throttles everyone.
BUG 11: the window reset is a non-atomic check-then-reset (read window_start,
compare, then reset count + window_start) — under concurrency the window can
reset twice or the count can be lost, letting bursts through.
"""
from __future__ import annotations

import time

from starlette.middleware.base import BaseHTTPMiddleware
from starlette.requests import Request
from starlette.responses import JSONResponse

MAX_REQUESTS = 100
WINDOW_S = 60.0


class RateLimitMiddleware(BaseHTTPMiddleware):
    def __init__(self, app) -> None:
        super().__init__(app)
        # BUG 10: single global counter, not keyed by tenant.
        self._request_count = 0
        self._window_start = time.monotonic()

    async def dispatch(self, request: Request, call_next):
        now = time.monotonic()
        # BUG 11: non-atomic window reset (read, compare, reset in separate steps).
        if now - self._window_start > WINDOW_S:
            self._request_count = 0
            self._window_start = now

        self._request_count += 1
        if self._request_count > MAX_REQUESTS:
            return JSONResponse(
                status_code=429,
                content={"error": "Rate limit exceeded", "message": "Too many requests"},
            )
        return await call_next(request)
