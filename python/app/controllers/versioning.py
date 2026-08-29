"""Versioned order endpoints.

/api/v1/orders — delegates to the order service (same shape as /api/orders).
/api/v2/orders — BUG 17: a breaking "v2" that renames customer_email -> email,
total_amount -> total, adds item_count, and DROPS the items array and
updated_at. Presented as a compatible version but silently breaks clients.
"""
from __future__ import annotations

from typing import Any, List

from fastapi import APIRouter, Request
from fastapi.encoders import jsonable_encoder
from fastapi.responses import JSONResponse

from ..config import JSON_ENCODERS

router_v1 = APIRouter(prefix="/api/v1/orders", tags=["v1"])
router_v2 = APIRouter(prefix="/api/v2/orders", tags=["v2"])


def _encode(payload: Any) -> JSONResponse:
    return JSONResponse(content=jsonable_encoder(payload, custom_encoder=JSON_ENCODERS))


@router_v1.get("")
def v1_all(request: Request) -> JSONResponse:
    return _encode(request.app.state.order_service.get_all_orders())


@router_v1.get("/{order_id}")
def v1_by_id(order_id: str, request: Request) -> JSONResponse:
    return _encode(request.app.state.order_service.get_order_by_id(order_id))


def _to_v2(order) -> dict:
    # BUG 17: breaking rename + dropped fields.
    return {
        "id": order.id,
        "email": order.customer_email,          # renamed from customer_email
        "total": order.total_amount,            # renamed from total_amount
        "item_count": len(order.items),         # replaces items array
        "status": order.status,
        "created_at": order.created_at,         # updated_at dropped
    }


@router_v2.get("")
def v2_all(request: Request) -> JSONResponse:
    repo = request.app.state.repository
    return _encode([_to_v2(o) for o in repo.find_all()])


@router_v2.get("/{order_id}")
def v2_by_id(order_id: str, request: Request) -> JSONResponse:
    repo = request.app.state.repository
    order = repo.find_by_id(order_id)
    if order is None:
        return JSONResponse(status_code=404, content={"message": f"Order not found: {order_id}"})
    return _encode(_to_v2(order))
