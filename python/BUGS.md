# BUGS.md — Python / FastAPI port (answer key)

49 deliberately planted bugs, same numbering/titles as `../java/BUGS.md`,
remapped to the Python files. Categories match the Java answer key. Do not
"fix" them casually — they are the exercise.

## Serialization / API contract

**Bug 1 — Wrong JSON field alias**
`app/dtos.py` — `CreateOrderRequest.items` uses `alias="order_items"` (alias-only,
no `populate_by_name`). A client POSTing `items` is silently ignored → order
created with zero items. Fix: `alias="items"`.

**Bug 2 — Datetimes serialized as arrays, not ISO-8601**
`app/dtos.py` `OrderResponse._ser_dt` + `app/config.py datetime_as_array` emit
`[y, m, d, h, min, s]` (analog of Jackson `write-dates-as-timestamps=true`).
Fix: serialize as ISO string.

**Bug 3 — Generic error handler returns HTTP 200**
`app/main.py generic_handler` returns `JSONResponse(status_code=200, ...)` for
unhandled exceptions. Clients treat failures as success. Fix: 500.

**Bug 4 — No request validation**
`app/dtos.py` DTOs declare no constraints; `app/controllers/orders.py create_order`
does no domain validation. Empty items, negative quantity, blank email accepted.
Fix: add `Field(gt=0)`, `min_length`, email validation.

## Performance

**Bug 5 — O(n²) status count**
`app/services/order.py get_all_orders` computes `_same_status_count` with a nested
scan per order, then discards it. Fix: remove, or count once.

**Bug 6 — Blocking sleep per item on request path**
`app/services/order.py _enrich_order_data` sleeps 50ms per item. Fix: remove /
move off request path.

## Tests

**Bug 7 — Weak assertions**
`tests/test_orders.py` checks only status codes / array-ness, never field shape,
so Bugs 1 & 2 pass green. Fix: assert on values.

**Bug 8 — Missing error-path tests**
No tests for 404, 401/403, rate limit, duplicate, oversell. Fix: add them.

## Idempotency / rate limiting

**Bug 9 — Idempotency TOCTOU + not tenant-scoped**
`app/middleware/idempotency.py` — `key in dict` check then `dict[key]=True` write
in two steps; key ignores tenant. Fix: atomic set-if-absent + tenant prefix.

**Bug 10 — Global rate limit (not per-tenant)**
`app/middleware/rate_limit.py` — one shared counter for all tenants. Fix: key by
tenant.

**Bug 11 — Rate-limit window-reset race**
Same file — read/compare/reset in separate steps. Fix: atomic window handling.

## Auth / multi-tenancy

**Bug 12 — Non-constant-time token compare**
`app/middleware/auth.py` — `VALID_TOKENS.get(token)` + equality leaks timing.
Fix: `hmac.compare_digest` against known tokens.

**Bug 13 — Missing DELETE authorization**
`app/middleware/auth.py` — only `POST` requires the admin role; `DELETE` is
unchecked. Any authenticated user can delete. Fix: check DELETE too.

**Bug 14 — Queries not tenant-scoped**
`app/services/order.py get_all_orders` calls `repository.find_all()` (all
tenants). `find_all_by_tenant_id` exists but is unused. Fix: scope by tenant.

## Consistency / caching / versioning

**Bug 15 — Lost update on status change**
`app/services/order.py update_order_status` reads-modifies-writes with no lock /
no version check. Fix: optimistic version or lock.

**Bug 16 — Stale list cache never invalidated on create**
`app/services/order.py` — in-process `_orders_cache` (30s TTL) not cleared on
`create_order`. Fix: invalidate on write.

**Bug 17 — Breaking v2 response shape**
`app/controllers/versioning.py _to_v2` renames `customer_email→email`,
`total_amount→total`, adds `item_count`, drops `items` and `updated_at`. Fix:
additive, non-breaking v2.

## SSE streaming

**Bug 18 — Stream never times out**
`app/controllers/ai.py completions_stream` — `StreamingResponse` with no timeout
(analog of `SseEmitter(0L)`). Fix: enforce a timeout.

**Bug 19 — No disconnect/error/complete handling**
Same — no client-disconnect detection or cleanup. Fix: watch
`request.is_disconnected()` and clean up.

**Bug 20 — Fixed 2-worker stream pool**
`_stream_executor = ThreadPoolExecutor(max_workers=2)` shared across tenants →
3 concurrent streams starve. Fix: size appropriately / async pacing.

**Bug 21 — Stream errors swallowed**
Generator `except Exception: traceback.print_exc()` — never emits an error
event. Fix: emit `event: error`.

**Bug 22 — Usage billed before stream runs**
`completions_stream` calls `record_usage` before yielding any chunk → aborted
streams still billed. Fix: record after successful completion.

## Tool-calling sessions

**Bug 23 — Sessions keyed by conversation_id only (cross-tenant)**
`app/ai/completion.py` — `_sessions[conversation_id]` has no tenant prefix. Fix:
key `(tenant, conversation_id)`.

**Bug 24 — No tool-output size limit**
`handle_tool_result` appends output to `context_history` unbounded. Fix: cap size.

**Bug 25 — Sessions never expire**
`_sessions` grows forever (no TTL/eviction). Fix: expire idle sessions.

## Usage metering

**Bug 26 — Unsynchronized shared maps**
`app/ai/usage.py` — plain dicts, no lock (Java: HashMap across threads). Fix:
lock or atomic structures.

**Bug 27 — Non-atomic record RMW**
`record_usage` — `get()+set()` on both counters → lost updates. Fix: atomic.

**Bug 28 — Money as float**
`_tenant_spend` and cost math use `float`. Fix: `Decimal`.

**Bug 29 — Exposes live metering map**
`get_usage_by_tenant` returns `_rawSpendMap` (live dict reference). Fix: return a
copy / omit.

**Bug 30 — can_afford TOCTOU**
`can_afford` checks budget separately from `record_usage`; two requests both pass
before either records. Fix: check-and-reserve atomically.

## AI cost rate-limit filter

**Bug 31 — Non-atomic deduct**
`app/middleware/ai_cost.py` — `get()+set()` on `_hourly_spend`. Fix: atomic.

**Bug 32 — Window clear() race**
`_hourly_spend.clear()` racing with concurrent reads/writes. Fix: atomic swap.

**Bug 33 — Deduct before downstream, no rollback**
Cost deducted before `call_next`; a downstream 500 still burns budget. Fix:
reserve, then settle/rollback on outcome.

**Bug 34 — Float cost math**
`ESTIMATED_TOKENS * GPT4_COST_PER_TOKEN` in float. Fix: `Decimal`.

## Inventory / flash-sale

**Bug 35 — Unsynchronized stock map**
`app/services/inventory.py` — plain dict, no lock. Fix: lock.

**Bug 36 — TOCTOU reserve**
`has_stock` and `reserve_stock` are separate non-atomic RMW → oversell. Fix:
single atomic check-and-decrement.

**Bug 37 — Check-all-then-reserve-all**
`app/services/order.py create_order` checks every item's stock in one loop, then
reserves in a second loop; reserve return ignored. Fix: atomic multi-item
reservation with rollback.

## Duplicate detection

**Bug 38 — Unsynchronized dedup map**
`app/services/duplicate_detector.py` — plain dict, no lock. Fix: lock.

**Bug 39 — Dedup TOCTOU**
`is_duplicate` reads-then-writes with a gap; concurrent identical orders both
pass. Fix: atomic put-if-absent within window.

## Distributed cache / lock / eventbus / leader / counter

**Bug 40 — No read-your-writes**
`app/distributed/cache.py put` applies after a 500ms delay → immediate read
misses. Fix: write-through or await propagation.

**Bug 41 — put/invalidate reorder**
Same file — put and invalidate share one delayed 2-thread pool; an invalidate
can land before/after the wrong put. Fix: ordered/versioned writes.

**Bug 42 — Lock TTL shorter than critical section**
`app/distributed/lock.py` — `LOCK_TTL_S=2.0` sweeper can expire a still-held
lock → two holders. Fix: renew / size TTL correctly.

**Bug 43 — No fencing token on release**
`release_lock` removes the key regardless of owner → a stale holder releases the
new owner's lock. Fix: owner/fencing check.

**Bug 44 — Silent event drop**
`app/distributed/eventbus.py publish` uses `put_nowait` and swallows `queue.Full`
→ lost events. Fix: block/backpressure or dead-letter.

**Bug 45 — No cross-event ordering**
Fan-out to a 3-thread pool with no ordering guarantee. Fix: per-key ordering.

**Bug 46 — Re-enqueue without dedup**
`_run_handler` re-enqueues on failure with no idempotency key → duplicate
processing. Fix: track processed event ids / bounded retries.

**Bug 47 — Leader split-brain**
`app/distributed/leader.py` — every node self-elects on timeout with no quorum;
all believe they are leader → leader-only work (enrich, Bug 6) runs everywhere.
Fix: real consensus / lease.

**Bug 48 — Counter stale snapshot**
`app/distributed/counter.py get_count` returns a 5s-refreshed snapshot, not the
live sum. Fix: sum shards on read (or accept + document staleness).

**Bug 49 — Cache stampede (no single-flight)**
`app/distributed/cache.py get` has no coalescing on miss; concurrent misses all
recompute (thundering herd). Fix: single-flight / request coalescing.

## Language-form notes

Python reproduces the "non-thread-safe map" bugs (26, 35, 38) literally with a
plain `dict` and non-atomic read-modify-write. Under CPython's GIL a single
bytecode is atomic, but the multi-step `get(...)`-then-`set(...)` sequences here
are **not** atomic across the yield points / thread switches, so the TOCTOU
races are real under `threading` and under `async` interleaving.
