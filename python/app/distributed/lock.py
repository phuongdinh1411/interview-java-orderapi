"""Distributed lock simulation.

BUG 42: LOCK_TTL is 2000ms, shorter than the critical section it guards
(stock reservation can exceed it), so the sweeper can expire a lock that's
still held — two holders at once.
BUG 43: no fencing token. release_lock removes the key regardless of owner, so
a stale holder whose lock already expired can release the NEW owner's lock.
"""
from __future__ import annotations

import threading
import time
from dataclasses import dataclass
from typing import Dict

LOCK_TTL_S = 2.0
SWEEP_INTERVAL_S = 0.5


@dataclass
class _LockEntry:
    owner_id: str
    acquired_at: float
    ttl_s: float


class DistributedLockService:
    def __init__(self) -> None:
        self._locks: Dict[str, _LockEntry] = {}
        self._lock = threading.Lock()
        self._timer: threading.Timer | None = None

    def start(self) -> None:
        self._schedule()

    def stop(self) -> None:
        if self._timer is not None:
            self._timer.cancel()

    def _schedule(self) -> None:
        self._timer = threading.Timer(SWEEP_INTERVAL_S, self._expire_locks)
        self._timer.daemon = True
        self._timer.start()

    def acquire_lock(self, resource_key: str) -> bool:
        owner_id = threading.current_thread().name
        with self._lock:
            if resource_key in self._locks:
                return False
            self._locks[resource_key] = _LockEntry(owner_id, time.monotonic(), LOCK_TTL_S)
            return True

    def release_lock(self, resource_key: str) -> None:
        # BUG 43: no owner check — releases whoever holds it.
        with self._lock:
            self._locks.pop(resource_key, None)

    def is_locked(self, resource_key: str) -> bool:
        with self._lock:
            return resource_key in self._locks

    def _expire_locks(self) -> None:
        now = time.monotonic()
        with self._lock:
            # BUG 42: TTL shorter than critical section -> premature expiry.
            expired = [k for k, v in self._locks.items() if (now - v.acquired_at) > v.ttl_s]
            for k in expired:
                self._locks.pop(k, None)
        self._schedule()
