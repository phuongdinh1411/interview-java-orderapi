"""Order endpoints under /api/orders.

BUG 4: create_order accepts the body with no validation (empty items, negative
quantity, blank email all pass) — FastAPI validates the shape but the DTO
declares no constraints.
"""
from __future__ import annotations

from typing import Any, Dict, List

from fastapi import APIRouter, Request
from fastapi.responses import JSONResponse

from ..config import JSON_ENCODERS
from ..dtos import CreateOrderRequest, OrderResponse, UpdateStatusRequest
from ..services import OrderNotFoundError

router = APIRouter(prefix="/api/orders", tags=["orders"])


def _encode(payload: Any, status_code: int = 200) -> JSONResponse:
    from fastapi.encoders import jsonable_encoder

    return JSONResponse(
        status_code=status_code,
        content=jsonable_encoder(payload, custom_encoder=JSON_ENCODERS),
    )


@router.get("")
def get_all_orders(request: Request) -> JSONResponse:
    orders = request.app.state.order_service.get_all_orders()
    return _encode(orders)


@router.post("")
def create_order(body: CreateOrderRequest, request: Request) -> JSONResponse:
    # BUG 4: no @Valid-equivalent constraints on the DTO.
    created = request.app.state.order_service.create_order(body)
    return _encode(created, status_code=201)


# Static routes registered before /{order_id} so they aren't shadowed.
@router.get("/stock/{product_id}")
def get_stock(product_id: str, request: Request) -> JSONResponse:
    available = request.app.state.inventory_service.get_stock(product_id)
    return _encode({"productId": product_id, "available": available})


@router.get("/count")
def get_order_count(request: Request) -> JSONResponse:
    count = request.app.state.order_counter.get_count()
    return _encode({"count": count, "note": "eventually consistent"})


@router.get("/leader")
def get_leader_info(request: Request) -> JSONResponse:
    le = request.app.state.leader_election
    return _encode(
        {
            "leaderId": le.get_leader_id(),
            "localNodeId": le.get_local_node_id(),
            "isThisNodeLeader": le.is_leader(),
        }
    )


@router.get("/{order_id}")
def get_order_by_id(order_id: str, request: Request) -> JSONResponse:
    order = request.app.state.order_service.get_order_by_id(order_id)
    return _encode(order)


@router.put("/{order_id}/status")
def update_status(order_id: str, body: UpdateStatusRequest, request: Request) -> JSONResponse:
    updated = request.app.state.order_service.update_order_status(order_id, body.status)
    return _encode(updated)


@router.delete("/{order_id}")
def delete_order(order_id: str, request: Request) -> JSONResponse:
    request.app.state.order_service.delete_order(order_id)
    return _encode({"message": "Order deleted", "id": order_id})
