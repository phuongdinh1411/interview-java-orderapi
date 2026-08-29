"""Sharded distributed counter simulation.

BUG 48: getCount returns a snapshot refreshed only every 5s by a background
thread. Reads are stale — a just-incremented count won't show until the next
refresh tick.
"""
from __future__ import annotations

import random
import threading
from typing import List

SHARD_COUNT = 4
REFRESH_INTERVAL_S = 5.0


class DistributedCounterService:
    def __init__(self) -> None:
        self._shards: List[int] = [0] * SHARD_COUNT
        self._local_snapshot = 0
        self._lock = threading.Lock()
        self._timer: threading.Timer | None = None

    def start(self) -> None:
        self._schedule()

    def stop(self) -> None:
        if self._timer is not None:
            self._timer.cancel()

    def _schedule(self) -> None:
        self._timer = threading.Timer(REFRESH_INTERVAL_S, self._refresh_snapshot)
        self._timer.daemon = True
        self._timer.start()

    def increment(self) -> None:
        shard = random.randrange(SHARD_COUNT)
        # per-shard atomic in Java; here a lock guards the RMW
        with self._lock:
            self._shards[shard] += 1

    def get_count(self) -> int:
        # BUG 48: returns the stale snapshot, not the live sum.
        return self._local_snapshot

    def _refresh_snapshot(self) -> None:
        with self._lock:
            self._local_snapshot = sum(self._shards)
        self._schedule()
