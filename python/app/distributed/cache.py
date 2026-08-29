"""Distributed cache simulation with async propagation.

BUG 40: put() applies asynchronously after a 500ms propagation delay, so a
read immediately after a write misses (no read-your-writes).
BUG 41: put and invalidate both go through the SAME 2-thread pool with the same
delay, so an invalidate can be reordered ahead of / behind a put and land in
the wrong order (stale value survives, or fresh value wiped).
BUG 49: get() has no single-flight / stampede protection — on a miss every
caller recomputes (thundering herd); modeled by the cache never coalescing
concurrent misses.
"""
from __future__ import annotations

import threading
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from typing import Any, Dict, Optional

PROPAGATION_DELAY_S = 0.5
CACHE_TTL_S = 10.0


@dataclass
class _CacheEntry:
    value: Any
    created_at: float


class DistributedCacheService:
    def __init__(self) -> None:
        self._store: Dict[str, _CacheEntry] = {}
        self._lock = threading.Lock()
        # BUG 41: shared 2-thread pool for both put and invalidate.
        self._pool = ThreadPoolExecutor(max_workers=2)

    def get(self, key: str) -> Optional[Any]:
        with self._lock:
            entry = self._store.get(key)
        if entry is None:
            return None
        if time.monotonic() - entry.created_at > CACHE_TTL_S:
            with self._lock:
                self._store.pop(key, None)
            return None
        return entry.value

    def put(self, key: str, value: Any) -> None:
        entry = _CacheEntry(value, time.monotonic())

        def _apply() -> None:
            time.sleep(PROPAGATION_DELAY_S)  # BUG 40: delayed write
            with self._lock:
                self._store[key] = entry

        self._pool.submit(_apply)

    def invalidate(self, key: str) -> None:
        def _apply() -> None:
            time.sleep(PROPAGATION_DELAY_S)  # BUG 41: same delay/pool as put
            with self._lock:
                self._store.pop(key, None)

        self._pool.submit(_apply)
