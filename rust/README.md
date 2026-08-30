# Interview Order API — Rust / axum port

In-memory Order Management REST API with **49 deliberately planted bugs**.
Same exercise as the Java project (`../java`) and the Python port (`../python`),
reimplemented on axum. Answer key: [`BUGS.md`](./BUGS.md). Find and fix the bugs
— they are the point. Build/plant/fix narrative:
[`DEVELOPMENT.md`](./DEVELOPMENT.md).

## Stack

- Rust (edition 2021)
- axum 0.7 + tokio
- serde / serde_json, chrono, uuid
- `cargo test` (integration tests)

## Setup & Run

```bash
cd rust
cargo run
# listening on http://0.0.0.0:8080
```

## Test

```bash
cargo test
# a single test:
cargo test --test api_tests health_is_up
```

The bundled tests pass green **on purpose** — Bugs 7 & 8 are that the tests are
weak (status/length only) and the error paths are untested.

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
curl -H 'Authorization: Bearer token-admin-acme' http://localhost:8080/api/orders
```

## Endpoints

| Method | Path | Notes |
|--------|------|-------|
| GET  | `/api/health` | `{"status":"UP"}`, public |
| GET  | `/api/orders` | list (Bug 14: not tenant-scoped) |
| POST | `/api/orders` | create; role-checked (Bug 4: no body validation) |
| GET  | `/api/orders/:id` | one order |
| PUT  | `/api/orders/:id/status` | change status (Bug 15 lost update) |
| DELETE | `/api/orders/:id` | delete (Bug 13: no authz) |
| GET  | `/api/orders/stock/:product_id` | live stock |
| GET  | `/api/orders/count` | distributed counter (Bug 48 stale) |
| GET  | `/api/orders/leader` | leader node id (Bug 47 split-brain) |
| GET  | `/api/v1/orders` | public, v1 shape |
| GET  | `/api/v2/orders` | public, v2 shape (Bug 17 breaking) |
| POST | `/api/ai/completions` | AI completion |
| POST | `/api/ai/completions/stream` | SSE stream (Bugs 18–22) |
| POST | `/api/ai/completions/tool-result` | tool-call turn |
| GET  | `/api/ai/usage` | per-tenant usage (Bug 29 leaks all tenants) |

Middleware chain (runtime order): RateLimit(1) → Auth(2) → Idempotency(3) →
AiCost(4). axum applies layers bottom-up, so `build_router` registers them in
reverse (AiCost first, RateLimit last) — see `src/lib.rs`.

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
# Bug 1: send "items" — silently dropped (serde rename is "order_items"), 0 items back.
curl -s -XPOST -H 'Authorization: Bearer token-admin-acme' \
  -H 'Content-Type: application/json' \
  -d '{"customer_email":"x@y.com","items":[{"product_id":"prod-1","product_name":"M","quantity":1,"unit_price":29.99}]}' \
  http://localhost:8080/api/orders
# -> "items":[], "total_amount":-0.0

# Bug 2: created_at comes back as [2024,1,15,10,30,0], not RFC3339.
curl -s -H 'Authorization: Bearer token-admin-acme' http://localhost:8080/api/orders/ord-001

# Bug 3: unknown route returns HTTP 200 (should be 404).
curl -s -o /dev/null -w '%{http_code}\n' http://localhost:8080/api/nope \
  -H 'Authorization: Bearer token-admin-acme'

# Bug 13: a user from globex can delete acme's order.
curl -s -XDELETE http://localhost:8080/api/orders/ord-003 \
  -H 'Authorization: Bearer token-user-globex'
```

## Language-form notes

Rust's `Send + Sync` rules forbid the literal Java data races, so the
"HashMap not thread-safe" bugs (26/35/38) are reproduced as the same *logic*
defect: a `Mutex` released between check and act (TOCTOU), and `Relaxed`
`load`/`store` instead of CAS for the window-reset races (11/32). Full list in
[`BUGS.md`](./BUGS.md#language-form-notes).
