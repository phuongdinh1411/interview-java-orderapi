"""Endpoint tests.

BUG 7: assertions are weak — they check status codes and array-ness but not the
actual field values / serialization shape, so serialization bugs (e.g. BUG 1's
wrong alias, BUG 2's datetime-as-array) sail through green.
BUG 8: no error-path tests — 404, 401/403 auth, rate limiting, duplicate
detection, oversell are all untested.
"""
from __future__ import annotations

from fastapi.testclient import TestClient

from app.main import create_app

ADMIN = {"Authorization": "Bearer token-admin-acme"}


def _client() -> TestClient:
    return TestClient(create_app())


def test_get_all_orders_returns_list():
    client = _client()
    resp = client.get("/api/orders", headers=ADMIN)
    assert resp.status_code == 200
    # BUG 7: only checks it's a non-empty list, not contents.
    assert isinstance(resp.json(), list)
    assert len(resp.json()) >= 1


def test_get_order_by_id_returns_ok():
    client = _client()
    resp = client.get("/api/orders/ord-001", headers=ADMIN)
    assert resp.status_code == 200
    # BUG 7: doesn't assert email/total/date shape.
    assert resp.json()["id"] == "ord-001"


def test_create_order_returns_created():
    client = _client()
    body = {
        "customer_email": "test@example.com",
        "items": [
            {"product_id": "prod-1", "product_name": "Test", "quantity": 1, "unit_price": 29.99}
        ],
    }
    resp = client.post("/api/orders", json=body, headers=ADMIN)
    # BUG 7: only checks 201, not that items were parsed (BUG 1 hides here).
    assert resp.status_code == 201


def test_health():
    client = _client()
    assert client.get("/api/health").status_code == 200
