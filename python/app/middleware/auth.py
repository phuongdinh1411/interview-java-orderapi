"""Auth middleware (filter order 2).

BUG 12: token comparison via dict lookup / equality is not constant-time —
timing side channel leaks whether a token prefix is valid (the Java analog is
HashMap.get + String.equals).
BUG 13: only POST is role-checked. DELETE has NO authorization check, so any
authenticated user (even a read-only 'user' role) can delete orders.
BUG 14 (partner): tenant_id is attached to the request but downstream never
scopes queries by it (see order service find_all).
"""
from __future__ import annotations

from starlette.middleware.base import BaseHTTPMiddleware
from starlette.requests import Request
from starlette.responses import JSONResponse

from ..config import PUBLIC_PATHS, VALID_TOKENS


class AuthMiddleware(BaseHTTPMiddleware):
    async def dispatch(self, request: Request, call_next):
        path = request.url.path
        if path in PUBLIC_PATHS or path == "/api/health":
            return await call_next(request)
        if any(path.startswith(p) for p in ("/api/v1/orders", "/api/v2/orders")):
            return await call_next(request)

        auth = request.headers.get("authorization", "")
        if not auth.startswith("Bearer "):
            return JSONResponse(status_code=401, content={"error": "Missing or invalid Authorization header"})
        token = auth[len("Bearer "):]

        # BUG 12: non-constant-time lookup + equality.
        info = VALID_TOKENS.get(token)
        if info is None:
            return JSONResponse(status_code=401, content={"error": "Invalid token"})

        request.state.tenant_id = info.tenant
        request.state.user_role = info.role

        # BUG 13: only POST requires the admin role; DELETE is unchecked.
        if request.method == "POST" and info.role != "admin":
            return JSONResponse(status_code=403, content={"error": "Insufficient permissions"})

        return await call_next(request)
