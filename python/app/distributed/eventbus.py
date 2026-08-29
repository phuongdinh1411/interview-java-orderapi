"""In-process event bus simulation.

BUG 44: publish uses a bounded queue (cap 10) and silently drops the event
when full (offer/try_put returns False, ignored) — lost events under load.
BUG 45: events fan out to a 3-thread consumer pool, so handlers for different
events run concurrently with no ordering guarantee across events.
BUG 46: on handler failure the event is re-enqueued with no dedup / no
idempotency key tracking, so a flaky handler causes duplicate processing.
"""
from __future__ import annotations

import queue
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from typing import Any, Callable, Dict, List

QUEUE_CAPACITY = 10
CONSUMER_THREADS = 3


@dataclass
class OrderEvent:
    event_id: str
    order_id: str
    event_type: str
    payload: Dict[str, Any]
    timestamp: float = field(default_factory=time.time)


class EventBusService:
    def __init__(self) -> None:
        self._queue: "queue.Queue[OrderEvent]" = queue.Queue(maxsize=QUEUE_CAPACITY)
        self._pool = ThreadPoolExecutor(max_workers=CONSUMER_THREADS)
        self._handlers: List[Callable[[OrderEvent], None]] = []
        self._running = True
        self._dispatcher: threading.Thread | None = None

    def start(self) -> None:
        self._dispatcher = threading.Thread(target=self._dispatch_loop, name="event-dispatcher", daemon=True)
        self._dispatcher.start()

    def stop(self) -> None:
        self._running = False
        self._pool.shutdown(wait=False)

    def publish(self, event: OrderEvent) -> None:
        # BUG 44: drop on full queue, silently.
        try:
            self._queue.put_nowait(event)
        except queue.Full:
            pass

    def subscribe(self, handler: Callable[[OrderEvent], None]) -> None:
        self._handlers.append(handler)

    def _dispatch_loop(self) -> None:
        while self._running:
            try:
                event = self._queue.get(timeout=0.5)
            except queue.Empty:
                continue
            for handler in list(self._handlers):
                # BUG 45: concurrent fan-out, no cross-event ordering.
                self._pool.submit(self._run_handler, handler, event)

    def _run_handler(self, handler: Callable[[OrderEvent], None], event: OrderEvent) -> None:
        try:
            handler(event)
        except Exception:
            # BUG 46: re-enqueue with no dedup tracking -> duplicate processing.
            try:
                self._queue.put_nowait(event)
            except queue.Full:
                pass
