"""AI usage metering + budgets.

BUG 26: plain dicts for token usage and spend, no lock (Java analog: HashMap
shared across request threads).
BUG 27: record_usage does non-atomic get-then-put for both counters (lost
updates under concurrency).
BUG 28: money tracked as float — accumulation drift, wrong budget comparisons.
BUG 29: get_usage_by_tenant returns the live internal dict (caller can mutate
metering state).
BUG 30: can_afford checks budget separately from record_usage (TOCTOU) — two
requests both pass the check before either records spend -> budget overrun.
"""
from __future__ import annotations

from typing import Dict

from ..config import MODEL_COSTS, TENANT_BUDGETS


class AiUsageService:
    def __init__(self) -> None:
        # BUG 26: unsynchronized shared maps.
        self._token_usage: Dict[str, int] = {}
        self._tenant_spend: Dict[str, float] = {}  # BUG 28: float money

    def record_usage(self, tenant_id: str, model: str, tokens: int) -> None:
        cost_per_token = MODEL_COSTS.get(model, 0.00003)
        cost = tokens * cost_per_token  # BUG 28: float arithmetic
        # BUG 27: non-atomic RMW on both counters.
        self._token_usage[tenant_id] = self._token_usage.get(tenant_id, 0) + tokens
        self._tenant_spend[tenant_id] = self._tenant_spend.get(tenant_id, 0.0) + cost

    def can_afford(self, tenant_id: str, model: str, estimated_tokens: int) -> bool:
        budget = TENANT_BUDGETS.get(tenant_id, 10.0)
        spent = self._tenant_spend.get(tenant_id, 0.0)
        cost_per_token = MODEL_COSTS.get(model, 0.00003)
        estimated_cost = estimated_tokens * cost_per_token
        # BUG 30: check is separate from the record below -> TOCTOU.
        return (spent + estimated_cost) <= budget

    def get_usage_by_tenant(self, tenant_id: str) -> Dict[str, object]:
        return {
            "tenantId": tenant_id,
            "tokensUsed": self._token_usage.get(tenant_id, 0),
            "totalSpend": self._tenant_spend.get(tenant_id, 0.0),
            "budget": TENANT_BUDGETS.get(tenant_id, 10.0),
            # BUG 29: exposes the live spend map reference.
            "_rawSpendMap": self._tenant_spend,
        }
