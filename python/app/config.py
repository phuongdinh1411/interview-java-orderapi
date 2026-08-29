"""App-wide config: tokens, tenant budgets, model costs, and the buggy
datetime serializer.

BUG 2: datetimes serialized as a numeric array [year, month, day, hour, minute,
second] instead of ISO-8601 — the analog of Spring's
``write-dates-as-timestamps=true`` (Jackson emits jsr310 dates as arrays).
Clients expecting an ISO string break.
"""
from __future__ import annotations

from datetime import datetime
from decimal import Decimal
from typing import Any, Dict, NamedTuple


class TokenInfo(NamedTuple):
    tenant: str
    role: str


# token -> (tenant, role)
VALID_TOKENS: Dict[str, TokenInfo] = {
    "token-admin-acme": TokenInfo("acme", "admin"),
    "token-user-acme": TokenInfo("acme", "user"),
    "token-admin-globex": TokenInfo("globex", "admin"),
    "token-user-globex": TokenInfo("globex", "user"),
}

PUBLIC_PATHS = ["/api/health", "/api/v1/orders", "/api/v2/orders"]

# $ per token
MODEL_COSTS: Dict[str, float] = {
    "gpt-4": 0.00003,
    "gpt-3.5-turbo": 0.000002,
    "claude-3-opus": 0.000015,
    "claude-3-sonnet": 0.000003,
}

TENANT_BUDGETS: Dict[str, float] = {
    "acme": 100.0,
    "globex": 50.0,
}


def datetime_as_array(dt: datetime) -> Any:
    """BUG 2: emit datetimes as [y, m, d, h, min, s] arrays, not ISO strings."""
    return [dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second]


# JSON encoder overrides passed to FastAPI/Starlette responses.
JSON_ENCODERS = {
    datetime: datetime_as_array,
    Decimal: float,  # keep numeric shape for money fields
}
