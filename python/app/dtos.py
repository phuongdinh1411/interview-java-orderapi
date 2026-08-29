"""Request/response DTOs (pydantic).

BUG 1: CreateOrderRequest aliases the items field as ``order_items`` instead of
``items``. Clients that POST ``items`` get an empty/missing list.
BUG 4: no validation constraints anywhere (no min_length, no gt=0, no email
validation). Empty items, negative quantities, blank emails all accepted.
"""
from __future__ import annotations

from datetime import datetime
from decimal import Decimal
from typing import List, Optional

from pydantic import BaseModel, ConfigDict, Field, field_serializer

from .models import Order, OrderStatus


class OrderItemRequest(BaseModel):
    product_id: str = Field(alias="product_id")
    product_name: str = Field(alias="product_name")
    quantity: int = Field(alias="quantity")
    unit_price: Decimal = Field(alias="unit_price")


class CreateOrderRequest(BaseModel):
    # Alias-only (no populate_by_name): the field is populated ONLY from the
    # JSON key "order_items". A client that sends "items" is silently ignored.
    customer_email: str = Field(alias="customer_email")
    # BUG 1: wrong alias — should be "items" but declared as "order_items".
    items: List[OrderItemRequest] = Field(default_factory=list, alias="order_items")


class UpdateStatusRequest(BaseModel):
    status: OrderStatus


class ItemResponse(BaseModel):
    product_id: str
    product_name: str
    quantity: int
    unit_price: Decimal
    subtotal: Decimal


class OrderResponse(BaseModel):
    id: str
    customer_email: str
    items: List[ItemResponse]
    status: OrderStatus
    total_amount: Decimal
    created_at: datetime
    updated_at: datetime

    # BUG 2: datetimes go out as [y, m, d, h, min, s] arrays, not ISO strings.
    @field_serializer("created_at", "updated_at")
    def _ser_dt(self, dt: datetime, _info):
        return [dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second]

    @staticmethod
    def from_order(order: Order) -> "OrderResponse":
        return OrderResponse(
            id=order.id,
            customer_email=order.customer_email,
            items=[
                ItemResponse(
                    product_id=i.product_id,
                    product_name=i.product_name,
                    quantity=i.quantity,
                    unit_price=i.unit_price,
                    subtotal=i.subtotal,
                )
                for i in order.items
            ],
            status=order.status,
            total_amount=order.total_amount,
            created_at=order.created_at,
            updated_at=order.updated_at,
        )
