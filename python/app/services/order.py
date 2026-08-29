"""Order service — orchestrates repository, inventory, dedup, and the
distributed sims.

BUG 5: getAllOrders computes an O(n^2) sameStatusCount (nested scan per order)
that is never used.
BUG 6: enrichOrderData sleeps 50ms PER ITEM on the request path (only when
leader — but every node thinks it's leader, BUG 47).
BUG 14: getAllOrders calls find_all() (all tenants) instead of the tenant-
scoped query — cross-tenant data leak.
BUG 15: updateOrderStatus reads then writes with no lock / no version check —
lost update under concurrent status changes.
BUG 16: the in-process ordersCache (30s TTL) is never invalidated on create, so
newly created orders don't appear for up to 30s.
BUG 37: createOrder checks all items' stock in one loop, then reserves all in a
second loop (check-all-then-reserve-all) — non-atomic across items, and the
reserve return value is ignored.
"""
from __future__ import annotations

import time
import uuid
from datetime import datetime
from typing import List, Optional

from ..distributed import (
    DistributedCacheService,
    DistributedCounterService,
    DistributedLockService,
    EventBusService,
    LeaderElectionService,
    OrderEvent,
)
from ..dtos import CreateOrderRequest, OrderResponse
from ..models import Order, OrderItem, OrderStatus
from ..repository import OrderRepository
from .duplicate_detector import DuplicateOrderDetector
from .inventory import InventoryService

CACHE_TTL_S = 30.0


class OrderNotFoundError(Exception):
    pass


class OrderService:
    def __init__(
        self,
        repository: OrderRepository,
        inventory: InventoryService,
        duplicate_detector: DuplicateOrderDetector,
        cache: DistributedCacheService,
        lock_service: DistributedLockService,
        event_bus: EventBusService,
        leader_election: LeaderElectionService,
        order_counter: DistributedCounterService,
    ) -> None:
        self.repository = repository
        self.inventory = inventory
        self.duplicate_detector = duplicate_detector
        self.cache = cache
        self.lock_service = lock_service
        self.event_bus = event_bus
        self.leader_election = leader_election
        self.order_counter = order_counter

        self._orders_cache: Optional[List[OrderResponse]] = None
        self._cache_timestamp = 0.0

    def get_all_orders(self) -> List[OrderResponse]:
        now = time.monotonic()
        if self._orders_cache is not None and (now - self._cache_timestamp) < CACHE_TTL_S:
            return self._orders_cache

        all_orders = self.repository.find_all()  # BUG 14: not tenant-scoped
        responses: List[OrderResponse] = []
        for order in all_orders:
            # BUG 5: O(n^2), computed then discarded
            _same_status_count = sum(1 for o in all_orders if o.status == order.status)
            if self.leader_election.is_leader():
                self._enrich_order_data(order)  # BUG 6
            responses.append(OrderResponse.from_order(order))

        # BUG 16: cache populated but never invalidated on create
        self._orders_cache = responses
        self._cache_timestamp = now
        return responses

    def get_order_by_id(self, order_id: str) -> OrderResponse:
        cached = self.cache.get(f"order:{order_id}")
        if cached is not None:
            return cached
        order = self.repository.find_by_id(order_id)
        if order is None:
            raise OrderNotFoundError(f"Order not found: {order_id}")
        response = OrderResponse.from_order(order)
        self.cache.put(f"order:{order_id}", response)
        return response

    def create_order(self, request: CreateOrderRequest) -> OrderResponse:
        if request.items:
            first_product_id = request.items[0].product_id
            if self.duplicate_detector.is_duplicate(request.customer_email, first_product_id):
                raise ValueError("Duplicate order detected. Please wait before reordering.")

        items = [
            OrderItem(i.product_id, i.product_name, i.quantity, i.unit_price)
            for i in request.items
        ]

        lock_key = "stock-reservation"
        if not self.lock_service.acquire_lock(lock_key):
            raise ValueError("Could not acquire lock for stock reservation. Try again.")

        try:
            # BUG 37: check all...
            for item in items:
                if not self.inventory.has_stock(item.product_id, item.quantity):
                    raise ValueError(f"Insufficient stock for product: {item.product_id}")
            # ...then reserve all (non-atomic across items; return ignored)
            for item in items:
                self.inventory.reserve_stock(item.product_id, item.quantity)

            order = Order(
                id=str(uuid.uuid4()),
                tenant_id="",
                customer_email=request.customer_email,
                items=items,
                status=OrderStatus.PENDING,
                created_at=datetime.now(),
                updated_at=datetime.now(),
            )
            saved = self.repository.save(order)

            self.event_bus.publish(
                OrderEvent(
                    event_id=str(uuid.uuid4()),
                    order_id=saved.id,
                    event_type="ORDER_CREATED",
                    payload={"customerEmail": request.customer_email, "itemCount": len(items)},
                )
            )
            self.order_counter.increment()
            self.cache.invalidate("orders:all")
            return OrderResponse.from_order(saved)
        finally:
            self.lock_service.release_lock(lock_key)

    def update_order_status(self, order_id: str, new_status: OrderStatus) -> OrderResponse:
        # BUG 15: read-modify-write, no lock, no version check -> lost update
        order = self.repository.find_by_id(order_id)
        if order is None:
            raise OrderNotFoundError(f"Order not found: {order_id}")
        order.status = new_status
        order.updated_at = datetime.now()
        saved = self.repository.save(order)
        return OrderResponse.from_order(saved)

    def delete_order(self, order_id: str) -> None:
        order = self.repository.find_by_id(order_id)
        if order is None:
            raise OrderNotFoundError(f"Order not found: {order_id}")
        self.repository.delete_by_id(order_id)

    def _enrich_order_data(self, order: Order) -> None:
        # BUG 6: blocking sleep per item on the request path
        for _ in order.items:
            time.sleep(0.05)
