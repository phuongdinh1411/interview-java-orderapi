"""In-memory inventory.

BUG 35: plain dict for stock with no lock — concurrent reserve calls race
(the Java analog is a non-thread-safe HashMap shared across request threads).
BUG 36: has_stock and reserve_stock are separate non-atomic read-modify-write
operations (get then put), so two callers can both pass has_stock and both
reserve -> oversell.
"""
from __future__ import annotations

from typing import Dict


class InventoryService:
    def __init__(self) -> None:
        # BUG 35: no synchronization guarding this shared map.
        self._stock: Dict[str, int] = {
            "prod-1": 100,
            "prod-2": 50,
            "prod-3": 10,
            "prod-4": 25,
            "prod-flash-1": 5,
        }

    def get_stock(self, product_id: str) -> int:
        return self._stock.get(product_id, 0)

    def has_stock(self, product_id: str, quantity: int) -> bool:
        # BUG 36: read-only check, separate from the reserve write below.
        return self._stock.get(product_id, 0) >= quantity

    def reserve_stock(self, product_id: str, quantity: int) -> bool:
        current = self._stock.get(product_id, 0)
        if current < quantity:
            return False
        # BUG 36: non-atomic RMW — the value read above may be stale by now.
        self._stock[product_id] = current - quantity
        return True

    def get_all_stock(self) -> Dict[str, int]:
        # returns the live map (mutable, shared)
        return self._stock
