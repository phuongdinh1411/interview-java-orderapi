# DEVELOPMENT.md — Python / FastAPI

How this service was **built and deliberately broken**, layer by layer. Not a
changelog of a real product — a construction narrative for an interview fixture.
Two parts:

1. **Build & plant** — scaffold the API from nothing, and as each layer goes in,
   plant the bugs that live in that layer.
2. **Fix walkthrough** — resolve all 49 bugs in order, with the intended fix.

> The 49 bugs are **intentional**. This document *describes* them; it does not
> fix them in the source. The answer key is [`BUGS.md`](./BUGS.md); the exercise
> framing is [`README.md`](./README.md). Do not sweep-fix the planted bugs.

Bug numbers/titles are identical in all three ports (`../java`, `../rust`);
only files/lines differ.

---

# Part 1 — Build the service, plant the bugs

Stack: FastAPI + uvicorn, in-memory, `pytest`. Run `uvicorn app.main:app --reload`
(:8000). Package `app/`. Build order follows the request path.

## Step 1 — Domain model (`app/models.py`)

`Order`, `OrderItem`, `OrderStatus`. `Order`: `id`, `tenant_id`,
`customer_email`, `items`, `status`, `total_amount`, `version`, `created_at`,
`updated_at`. `version` exists so the lost-update bug (15) has a field to ignore.
No bugs here.

## Step 2 — Repository (`app/repository.py`)

In-memory `dict[str, Order]`, seeded:

- `ord-001` alice@example.com, prod-1×2@29.99 + prod-2×3@12.50, CONFIRMED, `acme`
- `ord-002` bob@example.com, prod-3×1@89.99 + prod-4×1@45.00, SHIPPED, `globex`
- `ord-003` carol@example.com, prod-1×1@29.99, PENDING, `acme`

Expose `find_all()` **and** `find_all_by_tenant_id(tenant)`. The scoped finder is
correct and left unused — Bug 14 is the service calling `find_all()`. Trap
planted, not the leak.

## Step 3 — DTOs (`app/dtos.py`) → **Bugs 1, 2, 4**

pydantic request/response.

- **Bug 1 (contract):** `CreateOrderRequest.items` uses `alias="order_items"`
  with **no** `populate_by_name`. A client sending `items` is silently ignored →
  zero-item order.
- **Bug 2 (serialization):** `OrderResponse._ser_dt` (a `field_serializer`, paired
  with `app/config.py datetime_as_array`) emits `[y, m, d, h, min, s]` instead of
  ISO-8601 — the pydantic analog of Jackson `write-dates-as-timestamps=true`.
- **Bug 4 (validation):** DTOs declare **no** constraints (no `Field(gt=0)`, no
  `min_length`, no email check). Empty items, negative quantity, blank email all
  bind. The controller (Step 6) adds no domain checks either.

## Step 4 — Config (`app/config.py`) → **Bug 2 (encoder half)**

`datetime_as_array` helper — the callable Bug 2's serializer delegates to.
Planted config, called out in README so it survives "cleanup".

## Step 5 — Service layer (`app/services/`) → **Bugs 5, 6, 14, 15, 16, 36, 37**

`app/services/order.py` holds the cluster. Build `get_all_orders`,
`create_order`, `update_order_status`, an in-process `_orders_cache`, and
`_enrich_order_data`.

- **Bug 5 (perf, `get_all_orders`):** compute `_same_status_count` with a nested
  per-order scan, then discard it. O(n²), unused.
- **Bug 6 (perf, `_enrich_order_data`):** `time.sleep(0.05)` per item on the
  request path.
- **Bug 14 (multi-tenancy, `get_all_orders`):** call `repository.find_all()` (all
  tenants); `find_all_by_tenant_id` sits unused.
- **Bug 15 (concurrency, `update_order_status`):** read-modify-write, no lock, no
  `version` check.
- **Bug 16 (caching, `create_order`):** `_orders_cache` (30s TTL) never cleared on
  create.
- **Bug 37 (inventory, `create_order`):** check every item's stock in one loop,
  reserve in a second; `reserve_stock`'s return value ignored.

### Step 5b — `app/services/inventory.py` → **Bugs 35, 36**

Stock `dict`: prod-1=100, prod-2=50, prod-3=10, prod-4=25, prod-flash-1=5.

- **Bug 35 (thread-safety):** plain `dict`, no lock.
- **Bug 36 (TOCTOU):** `has_stock` and `reserve_stock` are separate non-atomic
  read-modify-writes → oversell.

### Step 5c — `app/services/duplicate_detector.py` → **Bugs 38, 39**

- **Bug 38 (thread-safety):** plain `dict`, no lock.
- **Bug 39 (TOCTOU):** `is_duplicate` reads then writes with a gap; concurrent
  identical orders both pass.

## Step 6 — Controllers (`app/controllers/orders.py`) → **Bug 4 (route half)**

Wire routes. `create_order` performs **no** domain validation — empty items,
negative qty, blank email accepted (pairs with Bug 1: `items` arrives empty
anyway).

## Step 7 — Error handling (`app/main.py generic_handler`) → **Bug 3**

- **Bug 3:** unhandled exceptions return `JSONResponse(status_code=200, ...)`.
  Failures read as success.

## Step 8 — Middleware chain (`app/middleware/`) → **Bugs 9–13**

Runtime order RateLimit(1) → Auth(2) → Idempotency(3) (AiCost(4) in Step 10).

- **Bug 9 (idempotency):** `key in dict` check then `dict[key]=True` in two steps
  (TOCTOU); key ignores tenant (cross-tenant replay).
- **Bug 10 (rate limit):** one shared counter for all tenants.
- **Bug 11 (rate limit):** window read/compare/reset in separate steps — race.
- **Bug 12 (auth):** `VALID_TOKENS.get(token)` + equality leaks timing.
- **Bug 13 (auth):** only `POST` requires the admin role; `DELETE` unchecked.

## Step 9 — Versioning (`app/controllers/versioning.py`) → **Bug 17**

- **Bug 17:** `_to_v2` renames `customer_email→email`, `total_amount→total`, adds
  `item_count`, drops `items` and `updated_at` — breaking, no migration.

## Step 10 — AI cluster (`app/ai/`, `app/controllers/ai.py`, `app/middleware/ai_cost.py`) → **Bugs 18–34**

### `app/controllers/ai.py completions_stream` → **Bugs 18–22** (SSE via `StreamingResponse`)

- **Bug 18:** no timeout — a stuck generation streams forever (analog of
  `SseEmitter(0L)`).
- **Bug 19:** no `request.is_disconnected()` watch, no cleanup on
  disconnect/error/complete.
- **Bug 20:** `_stream_executor = ThreadPoolExecutor(max_workers=2)` shared across
  tenants → 3rd stream starves.
- **Bug 21:** generator `except Exception: traceback.print_exc()` — never emits an
  `event: error`.
- **Bug 22:** `record_usage` called **before** yielding any chunk → aborted stream
  still billed.

### `app/ai/completion.py` → **Bugs 23–25** (tool sessions)

- **Bug 23:** `_sessions[conversation_id]` — no tenant prefix (cross-tenant).
- **Bug 24:** `handle_tool_result` appends output to `context_history` unbounded.
- **Bug 25:** `_sessions` never expires.

### `app/ai/usage.py` → **Bugs 26–30** (metering)

- **Bug 26:** plain dicts, no lock (Java: HashMap across threads).
- **Bug 27:** `record_usage` `get()+set()` on both counters → lost updates.
- **Bug 28:** `_tenant_spend` + cost math use `float`.
- **Bug 29:** `get_usage_by_tenant` returns `_rawSpendMap` (live reference).
- **Bug 30:** `can_afford` checks budget separately from `record_usage` — TOCTOU.

### `app/middleware/ai_cost.py` → **Bugs 31–34** (4th middleware)

- **Bug 31:** `get()+set()` on `_hourly_spend` — non-atomic deduct.
- **Bug 32:** `_hourly_spend.clear()` races concurrent reads/writes.
- **Bug 33:** cost deducted before `call_next`; downstream 500 still burns budget.
- **Bug 34:** `ESTIMATED_TOKENS * GPT4_COST_PER_TOKEN` in float.

## Step 11 — Distributed cluster (`app/distributed/`) → **Bugs 40–49**

Single-process simulation.

- **`cache.py`** — **Bug 40** `put` applies after 500ms delay → immediate read
  misses; **Bug 41** put/invalidate share one delayed 2-thread pool → reorder;
  **Bug 49** `get` has no coalescing on miss → stampede.
- **`lock.py`** — **Bug 42** `LOCK_TTL_S=2.0` sweeper expires a still-held lock;
  **Bug 43** `release_lock` removes the key regardless of owner (no fencing).
- **`eventbus.py`** — **Bug 44** `publish` uses `put_nowait` and swallows
  `queue.Full`; **Bug 45** fan-out to a 3-thread pool with no ordering; **Bug 46**
  `_run_handler` re-enqueues on failure with no idempotency key.
- **`leader.py`** — **Bug 47** every node self-elects on timeout, no quorum → all
  believe they lead → leader-only work (enrich, Bug 6) runs everywhere.
- **`counter.py`** — **Bug 48** `get_count` returns a 5s-refreshed snapshot, not
  the live shard sum.

## Step 12 — Tests (`tests/`) → **Bugs 7, 8**

- **Bug 7:** `tests/test_orders.py` checks status codes / array-ness only, never
  field shape — Bugs 1 & 2 pass green.
- **Bug 8:** no tests for 404, 401/403, rate limit, duplicate, oversell.

---

# Part 2 — Fix walkthrough (all 49, in order)

Intended fix per bug. The worklist that undoes Part 1. Do not apply to the
practice copy.

### Serialization / contract
1. `alias="items"` (or add `populate_by_name=True`).
2. Serialize datetimes as ISO strings (drop `datetime_as_array`).
3. `generic_handler`: `status_code=500`.
4. Add `Field(gt=0)`, `min_length`, email validation; validate in `create_order`.

### Performance
5. Remove `_same_status_count` (or count once).
6. Remove the per-item `time.sleep`; move enrichment off the request path.

### Tests
7. Assert on values, not just shape.
8. Add error-path tests (404, 401/403, rate limit, duplicate, oversell).

### Idempotency / rate limiting
9. Atomic set-if-absent; prefix key by tenant.
10. Key the rate counter by tenant.
11. Atomic window handling (lock or CAS-equivalent).

### Auth / multi-tenancy
12. `hmac.compare_digest` against known tokens.
13. Check the admin role on `DELETE` too.
14. `get_all_orders`: use `find_all_by_tenant_id(tenant)`.

### Consistency / caching / versioning
15. Optimistic `version` check or a lock on status update.
16. Invalidate `_orders_cache` on `create_order`.
17. Additive, non-breaking v2 (keep old fields, add new).

### SSE streaming
18. Enforce a stream timeout.
19. Watch `request.is_disconnected()`; clean up on disconnect/error/complete.
20. Size the pool appropriately / async pacing.
21. Emit `event: error` on failure.
22. `record_usage` after successful completion, actual tokens.

### Tool sessions
23. Key by `(tenant, conversation_id)`.
24. Cap tool-output size.
25. Expire idle sessions (TTL/LRU).

### Usage metering
26. Lock or atomic structures around the maps.
27. Atomic accumulation in `record_usage`.
28. `Decimal` for money.
29. Return a copy (or omit) from `get_usage_by_tenant`.
30. Check-and-reserve atomically.

### AI cost filter
31. Atomic deduct.
32. Atomic swap instead of `clear()`.
33. Reserve then settle/rollback on outcome.
34. `Decimal` cost math.

### Inventory
35. Lock the stock map.
36. Single atomic check-and-decrement.
37. Atomic multi-item reservation with rollback; honor return value.

### Duplicate detection
38. Lock the dedup map.
39. Atomic put-if-absent within the window.

### Distributed sims
40. Write-through, or await propagation before read.
41. Ordered/versioned writes.
42. Renew the lease / size TTL above worst-case.
43. Owner/fencing check on release.
44. Block/backpressure or dead-letter instead of dropping.
45. Per-key ordering.
46. Track processed event ids / bound retries.
47. Real consensus / lease — single leader.
48. Sum shards on read (or document bounded staleness).
49. Single-flight / request coalescing on miss.

---

**Language-form note.** Python reproduces the "non-thread-safe map" bugs (26, 35,
38) **literally** — plain `dict` + non-atomic read-modify-write. Under CPython's
GIL a single bytecode is atomic, but the multi-step `get(...)`-then-`set(...)`
sequences here span thread-switch / `await` yield points, so the TOCTOU races are
real under `threading` and async interleaving. Rust can't host the literal races
and shifts their form — see `../rust/DEVELOPMENT.md`.
