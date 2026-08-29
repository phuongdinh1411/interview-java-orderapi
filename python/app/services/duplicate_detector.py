"""Duplicate-order detector (short reorder window).

BUG 38: plain dict, no lock — the Java analog is a non-thread-safe HashMap
shared across request threads.
BUG 39: is_duplicate does a get-then-put with a time check between them
(TOCTOU). Two concurrent identical orders both read "no recent order" before
either writes, so both pass — duplicate detection fails exactly when it matters.
"""
from __future__ import annotations

import time
from typing import Dict

DEDUP_WINDOW_S = 5.0


class DuplicateOrderDetector:
    def __init__(self) -> None:
        # BUG 38: unsynchronized shared map.
        self._recent_orders: Dict[str, float] = {}

    def is_duplicate(self, customer_email: str, product_id: str) -> bool:
        key = f"{customer_email}:{product_id}"
        now = time.monotonic()
        # BUG 39: check...
        last = self._recent_orders.get(key)
        if last is not None and (now - last) < DEDUP_WINDOW_S:
            return True
        # ...then act — gap between read and write is the race window.
        self._recent_orders[key] = now
        return False
