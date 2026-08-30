# Interview Order API — Python / FastAPI port

In-memory Order Management REST API with **49 deliberately planted bugs**.
Same exercise as the Java project (`../java`), reimplemented on FastAPI. Answer
key: [`BUGS.md`](./BUGS.md). Find and fix the bugs — they are the point.
Build/plant/fix narrative: [`DEVELOPMENT.md`](./DEVELOPMENT.md).

## Stack

- Python ≥ 3.10
- FastAPI + uvicorn
- pydantic v2
- pytest (tests)

## Setup

```bash
cd python
python -m venv .venv && source .venv/bin/activate
pip install --upgrade pip setuptools
pip install fastapi uvicorn 'pydantic>=2.6' pytest httpx
# or: pip install -e '.[test]'
```

## Run

```bash
uvicorn app.main:app --reload
# http://127.0.0.1:8000
```

## Test

```bash
pytest
# runs a single test:
pytest tests/test_orders.py::test_health
```

The bundled tests pass green **on purpose** — Bugs 7 & 8 are that the tests are
weak and the error paths are untested.

## Auth

All non-public routes need `Authorization: Bearer <token>`:

| Token | Tenant | Role |
|-------|--------|------|
| `token-admin-acme`  | acme   | admin |
| `token-user-acme`   | acme   | user  |
| `token-admin-globex`| globex | admin |
| `token-user-globex` | globex | user  |

Public (no token): `/api/health`, `/api/v1/orders`, `/api/v2/orders`.

```bash
curl -H 'Authorization: Bearer token-admin-acme' http://127.0.0.1:8000/api/orders
```

## Endpoints

| Method | Path | Notes |
|--------|------|-------|
| GET  | `/api/health` | `{"status":"UP"}`, public |
| GET  | `/api/orders` | list (Bug 14: not tenant-scoped) |
| POST | `/api/orders` | create; admin only |
| GET  | `/api/orders/{id}` | one order |
| PUT  | `/api/orders/{id}/status` | change status |
| DELETE | `/api/orders/{id}` | delete (Bug 13: no authz) |
| GET  | `/api/orders/stock/{product_id}` | live stock |
| GET  | `/api/orders/count` | distributed counter (Bug 48 stale) |
| GET  | `/api/orders/leader` | leader node id (Bug 47 split-brain) |
| GET  | `/api/v1/orders` | public, v1 shape |
| GET  | `/api/v2/orders` | public, v2 shape (Bug 17 breaking) |
| POST | `/api/ai/completions` | AI completion |
| POST | `/api/ai/completions/stream` | SSE stream (Bugs 18–22) |
| POST | `/api/ai/completions/tool-result` | tool-call turn |
| GET  | `/api/ai/usage` | per-tenant usage |

Middleware chain: RateLimit(1) → Auth(2) → Idempotency(3) → AiCost(4).

## Seed data

Orders:

| id | tenant | customer | items | status |
|----|--------|----------|-------|--------|
| ord-001 | acme   | alice@example.com | prod-1×2@29.99, prod-2×3@12.50 | CONFIRMED |
| ord-002 | globex | bob@example.com   | prod-3×1@89.99, prod-4×1@45.00 | SHIPPED |
| ord-003 | acme   | carol@example.com | prod-1×1@29.99 | PENDING |

Stock: prod-1=100, prod-2=50, prod-3=10, prod-4=25, **prod-flash-1=5** (flash-sale).

AI model cost ($/token): gpt-4 0.00003, gpt-3.5-turbo 0.000002, claude-3-opus
0.000015, claude-3-sonnet 0.000003. Tenant budgets: acme 100.0, globex 50.0.

## Bug 1 & Bug 2 quick repro

```bash
# Bug 1: send "items" — silently dropped (alias is "order_items"), 0 items back.
curl -s -XPOST -H 'Authorization: Bearer token-admin-acme' \
  -H 'Content-Type: application/json' \
  -d '{"customer_email":"x@y.com","items":[{"product_id":"prod-1","product_name":"M","quantity":1,"unit_price":29.99}]}' \
  http://127.0.0.1:8000/api/orders
# Bug 2: created_at comes back as [2024,1,15,10,30,0], not ISO-8601.
curl -s -H 'Authorization: Bearer token-admin-acme' http://127.0.0.1:8000/api/orders/ord-001
```
