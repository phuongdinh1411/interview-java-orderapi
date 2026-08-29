"""Idempotency middleware (filter order 3).

BUG 9: the processed-key set is checked then written in two separate steps
(contains-then-put TOCTOU). Two concurrent requests with the same
Idempotency-Key both see "not processed" and both execute -> double side effect.
The key also ignores tenant, so keys collide across tenants.
"""
from __future__ import annotations

from starlette.middleware.base import BaseHTTPMiddleware
from starlette.requests import Request
from starlette.responses import JSONResponse


class IdempotencyMiddleware(BaseHTTPMiddleware):
    def __init__(self, app) -> None:
        super().__init__(app)
        self._processed_keys: dict[str, bool] = {}

    async def dispatch(self, request: Request, call_next):
        if request.method != "POST":
            return await call_next(request)

        key = request.headers.get("idempotency-key")
        if not key:
            return await call_next(request)

        # BUG 9: check-then-act, and key is not tenant-scoped.
        if key in self._processed_keys:
            return JSONResponse(
                status_code=200,
                content={"message": "Duplicate request ignored (idempotent replay)", "idempotencyKey": key},
            )
        # gap here: another request with the same key can slip through
        self._processed_keys[key] = True
        return await call_next(request)
