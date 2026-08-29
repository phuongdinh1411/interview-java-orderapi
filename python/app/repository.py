"""In-memory order repository. Seeds three orders at construction (analog of
Spring's @PostConstruct init).

Has ``find_all`` and an unused ``find_all_by_tenant_id`` — the tenant-scoping
method exists but the service uses ``find_all`` (see BUG 14 in the order
service).
"""
from __future__ import annotations

from datetime import datetime
from decimal import Decimal
from typing import Dict, List, Optional

from .models import Order, OrderItem, OrderStatus


class OrderRepository:
    def __init__(self) -> None:
        self._store: Dict[str, Order] = {}
        self._seed()

    def _seed(self) -> None:
        self._store["ord-001"] = Order(
            id="ord-001",
            tenant_id="acme",
            customer_email="alice@example.com",
            items=[
                OrderItem("prod-1", "Wireless Mouse", 2, Decimal("29.99")),
                OrderItem("prod-2", "USB-C Cable", 3, Decimal("12.50")),
            ],
            status=OrderStatus.CONFIRMED,
            created_at=datetime(2024, 1, 15, 10, 30, 0),
            updated_at=datetime(2024, 1, 15, 11, 0, 0),
        )
        self._store["ord-002"] = Order(
            id="ord-002",
            tenant_id="globex",
            customer_email="bob@example.com",
            items=[
                OrderItem("prod-3", "Mechanical Keyboard", 1, Decimal("89.99")),
                OrderItem("prod-4", "Monitor Stand", 1, Decimal("45.00")),
            ],
            status=OrderStatus.SHIPPED,
            created_at=datetime(2024, 1, 16, 9, 0, 0),
            updated_at=datetime(2024, 1, 16, 9, 0, 0),
        )
        self._store["ord-003"] = Order(
            id="ord-003",
            tenant_id="acme",
            customer_email="carol@example.com",
            items=[OrderItem("prod-1", "Wireless Mouse", 1, Decimal("29.99"))],
            status=OrderStatus.PENDING,
            created_at=datetime(2024, 1, 17, 14, 20, 0),
            updated_at=datetime(2024, 1, 17, 14, 20, 0),
        )

    def find_all(self) -> List[Order]:
        return list(self._store.values())

    def find_all_by_tenant_id(self, tenant_id: str) -> List[Order]:
        return [o for o in self._store.values() if o.tenant_id == tenant_id]

    def find_by_id(self, order_id: str) -> Optional[Order]:
        return self._store.get(order_id)

    def save(self, order: Order) -> Order:
        self._store[order.id] = order
        return order

    def delete_by_id(self, order_id: str) -> None:
        self._store.pop(order_id, None)

    def count(self) -> int:
        return len(self._store)
