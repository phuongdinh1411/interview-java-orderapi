# BUGS.md — Rust / axum port (answer key)

49 deliberately planted bugs, same numbers and titles as `../java/BUGS.md`,
remapped to the Rust sources. **These are intentional — do not fix them in this
repo.** See the *Language-form notes* at the end for bugs whose shape shifts
because Rust's type system forbids the literal Java form (data races).

---

## Bug 1: Serialization — Wrong field rename on items
**File:** `src/dtos.rs` (`CreateOrderRequest`)
`#[serde(rename = "order_items", default)]` on `items`. A client POSTing `items`
gets an empty order (field defaults to `[]`). Verified: POST with `items` →
`"items":[]`. **Fix:** rename to `items` (or drop the rename).

## Bug 2: Serialization — DateTime as array
**File:** `src/dtos.rs` (`dt_as_array`)
`created_at`/`updated_at` serialize as `[y, m, d, h, min, s]` (e.g.
`[2024,1,15,10,30,0]`) instead of RFC3339. **Fix:** serialize as an ISO string.

## Bug 3: Error Handling — Generic handler returns 200
**File:** `src/lib.rs` (`not_found` fallback)
Unmatched routes return `StatusCode::OK` with an error body. **Fix:** return 404
(and map real errors to 4xx/5xx).

## Bug 4: Error Handling — Missing input validation
**Files:** `src/handlers/orders.rs` (`create_order`), `src/dtos.rs`
No checks: empty items, negative quantity, blank email all accepted. **Fix:**
validate the request before building the order.

## Bug 5: Performance — O(n²) status counting
**File:** `src/services/order.rs` (`get_all_orders`)
Per order, scans all orders to count same-status peers; result discarded.
**Fix:** delete it, or count once into a map.

## Bug 6: Performance — sleep in enrichment loop
**File:** `src/services/order.rs` (`enrich_order_data`)
`tokio::time::sleep(50ms)` per item on the request path (and it runs on every
request because of Bug 47). **Fix:** remove; if enrichment is real, batch/async
it off the request path.

## Bug 7: Tests — Weak assertions
**File:** `tests/api_tests.rs`
Tests assert only status code / list non-emptiness, never field content — pass
even with Bug 1/2/14 active. **Fix:** assert real fields (`$[0].id == ord-001`).

## Bug 8: Tests — Missing error path coverage
**File:** `tests/api_tests.rs`
No test POSTs an invalid/empty body, so Bug 1 + Bug 4 go uncaught. **Fix:** add
negative-path tests.

## Bug 9: Idempotency — TOCTOU + not tenant-scoped
**File:** `src/middleware/idempotency.rs`
`contains_key` and `insert` are separate lock scopes (TOCTOU), and the key has
no tenant prefix (cross-tenant replay). **Fix:** single locked check-and-insert;
scope the key by tenant.

## Bug 10: Rate Limiting — Global counter, not per-tenant
**File:** `src/middleware/rate_limit.rs`
One global `AtomicI64` (100/60s) shared by all tenants. **Fix:** key the limiter
by tenant.

## Bug 11: Rate Limiting — Race in window reset
**File:** `src/middleware/rate_limit.rs`
Window reset does `load` then `store` (no CAS), so concurrent resets drop counts.
**Fix:** `compare_exchange` on the window, or a mutex.

## Bug 12: Auth — Timing attack on token validation
**File:** `src/middleware/auth.rs`
`HashMap::get` + equality is not constant-time. **Fix:** constant-time compare.

## Bug 13: Auth — Missing DELETE authorization
**File:** `src/middleware/auth.rs`
Only `POST .../orders` is role-checked; DELETE falls through. Verified:
`token-user-globex` deleted acme's `ord-003`. **Fix:** authorize DELETE (and
scope by tenant + role).

## Bug 14: Multi-tenancy — Data leak across tenants
**Files:** `src/services/order.rs` (`get_all_orders`), `src/handlers/versioning.rs`
Uses `find_all()` (all tenants). `find_all_by_tenant_id` exists but is unused.
Verified: acme token sees globex `ord-002`. **Fix:** filter by the auth tenant.

## Bug 15: Concurrency — Lost update on status change
**File:** `src/services/order.rs` (`update_order_status`)
Read-modify-write with no lock and no version/CAS check → lost updates. **Fix:**
optimistic locking on `version`, or a per-order lock.

## Bug 16: Caching — Stale reads after create
**File:** `src/services/order.rs`
In-process list cache (30s TTL) is never invalidated on create; only the
distributed cache key is. **Fix:** invalidate the in-process cache on write.

## Bug 17: API Versioning — Breaking field renames
**File:** `src/dtos.rs` (`OrderResponseV2`), `src/handlers/versioning.rs`
v2 renames `customer_email`→`email`, `total_amount`→`total`, replaces items with
`item_count`, drops `updated_at` — no migration. **Fix:** additive versioning.

## Bug 18: Streaming — No stream timeout
**File:** `src/handlers/ai.rs` (`completions_stream`)
The SSE stream has no timeout; a stuck generation streams forever. **Fix:** wrap
with a timeout.

## Bug 19: Streaming — No client-disconnect handling
**File:** `src/handlers/ai.rs`
No disconnect hook; the generator keeps producing after the client leaves (and
the fixed slot leaks). **Fix:** tie generation lifetime to the connection.

## Bug 20: Streaming — Concurrency budget too small
**File:** `src/handlers/ai.rs` (`STREAM_SLOTS`)
A process-wide budget of 2 concurrent streams throttles everyone; the slot is
restored on handler return, not stream drop, so it leaks under disconnects.
**Fix:** size appropriately and release on stream completion/drop.

## Bug 21: Streaming — Errors not propagated
**File:** `src/handlers/ai.rs`
Per-chunk results are forced to `Ok` (`Infallible` error type); failures end the
stream silently. **Fix:** emit an error event.

## Bug 22: Streaming — Phantom billing (usage before completion)
**File:** `src/handlers/ai.rs`
`record_usage` runs up front, before any chunk streams; aborted streams still
bill full tokens. **Fix:** meter actual streamed tokens on completion.

## Bug 23: Tool Calling — Cross-tenant session leakage
**File:** `src/ai/completion.rs`
Sessions keyed by `conversation_id` only (no tenant). One tenant can resume
another's session. **Fix:** key by `(tenant_id, conversation_id)`.

## Bug 24: Tool Calling — No tool output size validation
**File:** `src/ai/completion.rs` (`handle_tool_result`)
Appends tool output to `context_history` unbounded. **Fix:** cap size.

## Bug 25: Tool Calling — Sessions never expire
**File:** `src/ai/completion.rs`
Inserted, never evicted → unbounded map growth. **Fix:** TTL/LRU eviction.

## Bug 26: Usage Metering — Map access not made atomic
**File:** `src/ai/usage.rs`
(*Form shift.*) Java shared an unsynchronized `HashMap`. Rust form: the lock is
held only around each single map op, so the two-map record is not atomic as a
whole. **Fix:** one lock (or one struct behind one lock) for the whole record.

## Bug 27: Usage Metering — Non-atomic read-modify-write
**File:** `src/ai/usage.rs` (`record_usage`)
`get` then `insert` in separate steps on both maps → lost updates. **Fix:**
atomic accumulation.

## Bug 28: Usage Metering — Floating-point for money
**File:** `src/ai/usage.rs` (`tenant_spend: f64`)
Money as `f64`. **Fix:** integer minor units or a decimal type.

## Bug 29: Usage Metering — Internal state exposed
**Files:** `src/ai/usage.rs` (`usage_by_tenant`/`spend_by_tenant`),
`src/handlers/ai.rs` (`usage`)
`/api/ai/usage` returns every tenant's token counts and spend verbatim. **Fix:**
scope to the caller's tenant and shape the DTO.

## Bug 30: Usage Metering — can_afford() TOCTOU
**File:** `src/ai/usage.rs` (`can_afford`)
Budget check is separate from `record_usage`; two requests both pass before
either records. **Fix:** reserve-and-commit atomically.

## Bug 31: Cost Rate Limiting — Non-atomic check-and-deduct
**File:** `src/middleware/ai_cost.rs`
`get` remaining, then `insert` remaining-cost in separate lock scopes. **Fix:**
single locked check-and-deduct.

## Bug 32: Cost Rate Limiting — Window reset race
**File:** `src/middleware/ai_cost.rs`
Reset does `load`/`store` on the window atomic then `.clear()`s the map, racing
concurrent access. **Fix:** CAS the window; reset atomically.

## Bug 33: Cost Rate Limiting — No rollback on failure
**File:** `src/middleware/ai_cost.rs`
Cost deducted before the downstream handler; a downstream error still burns
budget. **Fix:** deduct on success, or refund on failure.

## Bug 34: Cost Rate Limiting — Floating-point cost math
**File:** `src/middleware/ai_cost.rs`
`ESTIMATED_TOKENS * per_token` as `f64`. **Fix:** decimal/integer money.

## Bug 35: Inventory — Stock map access not made atomic
**File:** `src/services/inventory.rs`
(*Form shift.*) Java: unsynchronized `HashMap`. Rust: `Mutex<HashMap>` but locked
separately for check vs reserve. **Fix:** one lock spanning check-and-reserve.

## Bug 36: Inventory — Non-atomic check-then-reserve (TOCTOU)
**File:** `src/services/inventory.rs`
`has_stock` and `reserve_stock` are separate lock scopes; concurrent orders
oversell. **Fix:** check-and-decrement under one lock.

## Bug 37: Inventory — Check-all-then-reserve-all
**File:** `src/services/order.rs` (`create_order`)
Loops all items to check, then a second loop reserves; `reserve_stock`'s return
is ignored. Partial reservation possible. **Fix:** reserve atomically, all-or-
nothing, honoring the return value.

## Bug 38: Duplicate Detection — Map access not made atomic
**File:** `src/services/duplicate_detector.rs`
(*Form shift.*) Java: unsynchronized `HashMap`. Rust: brief-lock check vs record.
**Fix:** one lock for check-and-record.

## Bug 39: Duplicate Detection — TOCTOU in check-then-record
**File:** `src/services/duplicate_detector.rs`
`is_duplicate` reads under one lock scope, records under another → two identical
orders both pass. **Fix:** atomic check-and-record.

## Bug 40: Distributed Cache — Stale reads (no read-your-own-writes)
**File:** `src/distributed/cache.rs`
`put`/`invalidate` apply after a 500ms spawned delay; an immediate read sees the
old value. **Fix:** apply writes synchronously (or read-through).

## Bug 41: Distributed Cache — Invalidation reordering
**File:** `src/distributed/cache.rs`
put and invalidate both go through independent delayed tasks with no ordering; a
late put can resurrect an invalidated key. **Fix:** order/version writes.

## Bug 42: Distributed Lock — TTL shorter than critical section
**File:** `src/distributed/lock.rs`
2s TTL with a 500ms sweeper expiring holders; a longer critical section loses the
lock mid-work. **Fix:** TTL > worst-case critical section, or renew (lease).

## Bug 43: Distributed Lock — No fencing token
**File:** `src/distributed/lock.rs`
`release` removes the entry regardless of owner (the `owner` field is never
checked). A stale holder can release another's lock. **Fix:** fencing token;
release only if owner matches.

## Bug 44: Event Bus — Silent event drop (at-most-once)
**File:** `src/distributed/eventbus.rs`
`mpsc::channel(10)` with `try_send`; the `Err` (queue full) is discarded. **Fix:**
bounded backpressure or a durable queue; handle the send result.

## Bug 45: Event Bus — Ordering violation across consumers
**File:** `src/distributed/eventbus.rs`
Fan-out spawns a task per handler with no ordering guarantee. **Fix:** per-key
ordering (partitioned consumers).

## Bug 46: Event Bus — No consumer-side deduplication
**File:** `src/distributed/eventbus.rs`
Re-enqueue on handler error with no dedup → duplicate processing. **Fix:**
idempotent consumers / dedup by event id.

## Bug 47: Leader Election — Split-brain dual leader
**File:** `src/distributed/leader.rs`
Every node unconditionally sets `is_leader = true` on heartbeat; never steps
down. Leader-only work (Bug 6 enrichment) runs everywhere. **Fix:** quorum +
lease; single leader.

## Bug 48: Distributed Counter — Stale snapshot reads
**File:** `src/distributed/counter.rs`
`get_count()` returns a snapshot refreshed every 5s, not the live shard sum.
**Fix:** sum shards on read, or refresh far more often.

## Bug 49: Distributed Cache — Thundering herd (cache stampede)
**File:** `src/distributed/cache.rs`
On a miss there is no single-flight; every concurrent caller recomputes. **Fix:**
single-flight / request coalescing.

---

## Language-form notes

Rust's ownership/`Send + Sync` rules make the literal Java data races
(unsynchronized `HashMap` shared across threads) **uncompilable**. Those bugs are
preserved as the underlying *logic* defect instead:

- **Bugs 26, 35, 38** ("HashMap not thread-safe"): reproduced as a `Mutex<HashMap>`
  whose lock is released between the check and the act, so the *operation* is not
  atomic even though each individual map access is. The exploitable window (lost
  update / oversell / duplicate) is identical.
- **Bugs 11, 32** (window-reset race): reproduced with `Ordering::Relaxed`
  `load` + `store` on an atomic instead of `fetch_*`/`compare_exchange`, so
  concurrent resets still interleave.
- **Bug 44** (silent drop): `try_send` on a bounded `tokio::mpsc` with the
  `Result` discarded — same at-most-once drop as the Java `ArrayBlockingQueue`
  `offer` whose boolean was ignored.
- **Bug 47** timing: the Rust leader starts `false` and flips `true` on the first
  3s heartbeat (Java elected immediately). Same end state: every node believes it
  leads. Bug 6 enrichment therefore begins after the first heartbeat.

Everything else maps one-to-one to the Java bug.
