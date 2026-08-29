"""Leader election simulation.

BUG 47: split-brain. Each node tracks leadership in a local boolean and, on
election timeout, unconditionally elects ITSELF leader (currentLeaderId =
localNodeId) without any quorum/consensus. Every node believes it is leader —
multiple leaders run leader-only work (see enrich in the order service).
"""
from __future__ import annotations

import threading
import time
import uuid

HEARTBEAT_INTERVAL_S = 3.0
ELECTION_TIMEOUT_S = 5.0


class LeaderElectionService:
    def __init__(self) -> None:
        self._local_node_id = uuid.uuid4().hex[:8]
        self._current_leader_id: str | None = None
        self._last_heartbeat = time.monotonic()
        self._is_leader = False
        self._timer: threading.Timer | None = None

    def start(self) -> None:
        self._schedule(1.0)

    def stop(self) -> None:
        if self._timer is not None:
            self._timer.cancel()

    def _schedule(self, delay: float) -> None:
        self._timer = threading.Timer(delay, self._heartbeat_check)
        self._timer.daemon = True
        self._timer.start()

    def is_leader(self) -> bool:
        return self._is_leader

    def get_leader_id(self) -> str:
        return self._current_leader_id if self._current_leader_id is not None else "none"

    def get_local_node_id(self) -> str:
        return self._local_node_id

    def _heartbeat_check(self) -> None:
        now = time.monotonic()
        if self._is_leader:
            self._last_heartbeat = now
        elif self._current_leader_id is None or (now - self._last_heartbeat) > ELECTION_TIMEOUT_S:
            # BUG 47: self-elect with no consensus -> split-brain.
            self._current_leader_id = self._local_node_id
            self._is_leader = True
            self._last_heartbeat = now
        self._schedule(HEARTBEAT_INTERVAL_S)
