# DEVELOPMENT.md — Rust / axum

How this service was **built and deliberately broken**, layer by layer. Not a
changelog of a real product — a construction narrative for an interview fixture.
Two parts:

1. **Build & plant** — scaffold the API from nothing, and as each layer goes in,
   plant the bugs that live in that layer.
2. **Fix walkthrough** — resolve all 49 bugs in order, with the intended fix.

> The 49 bugs are **intentional**. This document *describes* them; it does not
> fix them in the source. The answer key is [`BUGS.md`](./BUGS.md); the exercise
> framing is [`README.md`](./README.md). Do not sweep-fix the planted bugs.

Bug numbers/titles are identical in all three ports (`../java`, `../python`);
only files/lines differ. Rust can't host the literal data races — some bugs shift
form; the shifts are called out inline and summarized in the closing note.

---

# Part 1 — Build the service, plant the bugs

Stack: axum 0.7 + tokio, in-memory, `cargo test`. Run `cargo run` (:8080).
Lib+bin split: `src/lib.rs` builds the router, `src/main.rs` serves it; shared
`AppState` in `src/state.rs`. Build order follows the request path.

## Step 1 — Domain model (`src/models.rs`)

`Order`, `OrderItem`, `OrderStatus`. `Order`: `id`, `tenant_id`,
`customer_email`, `items`, `status`, `total_amount`, `version`, `created_at`,
`updated_at`. `version` exists so the lost-update bug (15) has a field to ignore.
No bugs here.

## Step 2 — Repository + state (`src/repository.rs`, `src/state.rs`)

In-memory `Mutex<HashMap<String, Order>>` in `AppState`, seeded:

- `ord-001` alice@example.com, prod-1×2@29.99 + prod-2×3@12.50, CONFIRMED, `acme`
- `ord-002` bob@example.com, prod-3×1@89.99 + prod-4×1@45.00, SHIPPED, `globex`
- `ord-003` carol@example.com, prod-1×1@29.99, PENDING, `acme`

Expose `find_all()` **and** `find_all_by_tenant_id(tenant)`. The scoped finder is
correct and left unused — Bug 14 is the caller reaching for `find_all()`. Trap
planted, not the leak.

## Step 3 — DTOs (`src/dtos.rs`) → **Bugs 1, 2, 4, 17-half**

serde request/response structs.

- **Bug 1 (contract):** `CreateOrderRequest.items` carries
  `#[serde(rename = "order_items", default)]`. A client POSTing `items` binds
  nothing → `items` defaults to `[]`, `total_amount` computes to `-0.0`.
- **Bug 2 (serialization):** `dt_as_array` custom serializer on
  `created_at`/`updated_at` emits `[y, m, d, h, min, s]` instead of RFC3339.
- **Bug 4 (validation):** DTOs have no validation attributes; the handler
  (Step 6) adds none either.
- **Bug 17 (versioning, struct half):** `OrderResponseV2` renames
  `customer_email→email`, `total_amount→total`, replaces `items` with
  `item_count`, drops `updated_at`. Breaking; the mapping is wired in Step 9.

## Step 4 — Config (`src/config.rs`) → **Bug 2 (helper half)**

Model-cost table + tenant budgets, plus the `dt_as_array` companion used by the
Bug 2 serializer. Planted, README-flagged so it survives "cleanup".

## Step 5 — Service layer (`src/services/`) → **Bugs 5, 6, 14, 15, 16, 37**

`src/services/order.rs` holds the cluster. Build `get_all_orders`,
`create_order`, `update_order_status`, an in-process list cache, and
`enrich_order_data`.

- **Bug 5 (perf, `get_all_orders`):** per order, scan all orders to count
  same-status peers; discard the count. O(n²) for nothing.
- **Bug 6 (perf, `enrich_order_data`):** `tokio::time::sleep(50ms)` per item —
  and it runs on **every** request because Bug 47 makes every node a leader.
- **Bug 14 (multi-tenancy, `get_all_orders`):** call `find_all()` (all tenants);
  `find_all_by_tenant_id` sits unused.
- **Bug 15 (concurrency, `update_order_status`):** read-modify-write, no
  version/CAS check → lost updates.
- **Bug 16 (caching, `create_order`):** in-process list cache (30s TTL); only the
  distributed cache key is invalidated on write, not this one.
- **Bug 37 (inventory, `create_order`):** loop all items to check, second loop to
  reserve; `reserve_stock`'s return value ignored → partial reservation.

### Step 5b — `src/services/inventory.rs` → **Bugs 35, 36** *(form shift)*

Stock: prod-1=100, prod-2=50, prod-3=10, prod-4=25, prod-flash-1=5.

- **Bug 35 (form shift):** Java shared an unsynchronized `HashMap`; Rust can't.
  Reproduced as `Mutex<HashMap>` **locked separately** for check vs reserve — the
  whole operation isn't atomic even though each access is.
- **Bug 36 (TOCTOU):** `has_stock` and `reserve_stock` are separate lock scopes;
  concurrent orders oversell.

### Step 5c — `src/services/duplicate_detector.rs` → **Bugs 38, 39** *(form shift)*

- **Bug 38 (form shift):** same as 35 — brief-lock check vs record instead of the
  literal unsynchronized map.
- **Bug 39 (TOCTOU):** `is_duplicate` reads under one lock scope, records under
  another → two identical orders both pass.

## Step 6 — Handlers (`src/handlers/orders.rs`) → **Bug 4 (route half)**

Wire routes. `create_order` performs no validation — empty items, negative qty,
blank email accepted (pairs with Bug 1: `items` arrives empty anyway).

## Step 7 — Error handling (`src/lib.rs` `not_found` fallback) → **Bug 3**

- **Bug 3:** the router fallback returns `StatusCode::OK` with an error body.
  Unmatched routes read as success.

## Step 8 — Middleware layers (`src/middleware/`) → **Bugs 9-13** *(11 form shift)*

axum applies layers **bottom-up**, so `build_router` registers them in reverse
(AiCost first, RateLimit last) to get runtime order RateLimit(1) → Auth(2) →
Idempotency(3) → AiCost(4). See `src/lib.rs`.

- **Bug 9 (idempotency):** `contains_key` and `insert` are separate lock scopes
  (TOCTOU); key has no tenant prefix (cross-tenant replay).
- **Bug 10 (rate limit):** one global `AtomicI64` (100/60s) for all tenants.
- **Bug 11 (form shift):** window reset does `load` then `store` with
  `Ordering::Relaxed`, no CAS → concurrent resets drop counts. (Java: two
  non-atomic lines; same interleave.)
- **Bug 12 (auth):** `HashMap::get` + equality — not constant-time.
- **Bug 13 (auth):** only `POST .../orders` is role-checked; DELETE falls
  through. Verified: `token-user-globex` deleted acme's `ord-003`.

## Step 9 — Versioning (`src/handlers/versioning.rs`) → **Bug 17 (mapping half)**

- **Bug 17:** map `Order` into the breaking `OrderResponseV2` from Step 3 — no
  migration, shared clients break. Also uses `find_all()` (Bug 14 surface).

## Step 10 — AI cluster (`src/ai/`, `src/handlers/ai.rs`, `src/middleware/ai_cost.rs`) → **Bugs 18-34** *(26/32 form shift)*

### `src/handlers/ai.rs completions_stream` → **Bugs 18-22** (SSE)

- **Bug 18:** no timeout on the stream — a stuck generation streams forever.
- **Bug 19:** no disconnect hook; the generator keeps producing after the client
  leaves, and the fixed slot leaks.
- **Bug 20:** `STREAM_SLOTS` = process-wide budget of 2 → throttles everyone; slot
  restored on handler return, not stream drop, so it leaks under disconnect.
- **Bug 21:** per-chunk results forced to `Ok` (`Infallible` error type) → failures
  end the stream silently, no error event.
- **Bug 22:** `record_usage` runs up front, before any chunk → aborted stream
  still bills full tokens.

### `src/ai/completion.rs` → **Bugs 23-25** (tool sessions)

- **Bug 23:** sessions keyed by `conversation_id` only — no tenant (cross-tenant
  resume).
- **Bug 24:** `handle_tool_result` appends tool output to `context_history`
  unbounded.
- **Bug 25:** sessions inserted, never evicted → unbounded map growth.

### `src/ai/usage.rs` → **Bugs 26-30** (metering; 26 form shift)

- **Bug 26 (form shift):** Java shared an unsynchronized `HashMap`. Rust: the lock
  is held only around each single map op, so the two-map record isn't atomic as a
  whole. Fix wants one lock for the whole record.
- **Bug 27:** `get` then `insert` in separate steps on both maps → lost updates.
- **Bug 28:** `tenant_spend: f64` — money as float.
- **Bug 29:** `/api/ai/usage` returns every tenant's counts + spend verbatim.
- **Bug 30:** `can_afford` is separate from `record_usage` — two requests both
  pass before either records (TOCTOU).

### `src/middleware/ai_cost.rs` → **Bugs 31-34** (4th layer; 32 form shift)

- **Bug 31:** `get` remaining, then `insert` remaining-cost in separate lock
  scopes — non-atomic check-and-deduct.
- **Bug 32 (form shift):** reset does `load`/`store` on the window atomic then
  `.clear()`s the map, racing concurrent access. (Java: `clear()` on reset; same
  race.)
- **Bug 33:** cost deducted before the downstream handler; a downstream error
  still burns budget, no rollback.
- **Bug 34:** `ESTIMATED_TOKENS * per_token` as `f64` — cost math drifts.

## Step 11 — Distributed cluster (`src/distributed/`) → **Bugs 40-49** *(44/47 timing shift)*

Single-process simulation.

- **`cache.rs`** — **Bug 40** `put`/`invalidate` apply after a 500ms spawned delay
  → immediate read misses; **Bug 41** independent delayed tasks, no ordering → a
  late put resurrects an invalidated key; **Bug 49** miss has no single-flight →
  stampede.
- **`lock.rs`** — **Bug 42** 2s TTL + 500ms sweeper expires a still-held lock;
  **Bug 43** `release` removes the entry regardless of owner (the `owner` field is
  never checked) → no fencing.
- **`eventbus.rs`** — **Bug 44 (form shift)** `mpsc::channel(10)` with `try_send`;
  the `Err(queue full)` is discarded → silent at-most-once drop (Java:
  `ArrayBlockingQueue.offer` boolean ignored). **Bug 45** fan-out spawns a task per
  handler, no ordering. **Bug 46** re-enqueue on handler error, no dedup → double
  processing.
- **`leader.rs`** — **Bug 47 (timing shift)** leader starts `false`, flips `true`
  on the first 3s heartbeat and never steps down; every node believes it leads →
  Bug 6 enrichment runs everywhere (Java elected immediately; same end state,
  begins after first heartbeat).
- **`counter.rs`** — **Bug 48** `get_count()` returns a 5s-refreshed snapshot, not
  the live shard sum.

## Step 12 — Tests (`tests/api_tests.rs`) → **Bugs 7, 8**

- **Bug 7:** tests assert status code / list non-emptiness only, never field
  content — pass with Bugs 1/2/14 active.
- **Bug 8:** no test POSTs an invalid/empty body; no error-path coverage.

---

# Part 2 — Fix walkthrough (all 49, in order)

Intended fix per bug. The worklist that undoes Part 1. Do not apply to the
practice copy.

### Serialization / contract
1. `#[serde(rename = "items")]` (or drop the rename).
2. Serialize datetimes as RFC3339 (drop `dt_as_array`).
3. `not_found`: return `StatusCode::NOT_FOUND`; map real errors to 4xx/5xx.
4. Validate the request before building the order (empty items, qty > 0, email).

### Performance
5. Delete the discarded same-status count, or count once into a map.
6. Remove the per-item sleep; batch/async enrichment off the request path.

### Tests
7. Assert real fields (`$[0].id == ord-001`).
8. Add negative-path tests (invalid body, 404, 401/403, rate limit, oversell).

### Idempotency / rate limiting
9. Single locked check-and-insert; scope the key by tenant.
10. Key the limiter by tenant.
11. `compare_exchange` on the window (or a mutex) instead of `load`/`store`.

### Auth / multi-tenancy
12. Constant-time compare.
13. Authorize DELETE (scope by tenant + role).
14. Filter by the auth tenant (`find_all_by_tenant_id`).

### Consistency / caching / versioning
15. Optimistic locking on `version`, or a per-order lock.
16. Invalidate the in-process cache on write.
17. Additive versioning (keep v1 fields, add new).

### SSE streaming
18. Wrap the stream with a timeout.
19. Tie generation lifetime to the connection.
20. Size the slot budget; release on stream completion/drop.
21. Emit an error event on failure.
22. Meter actual streamed tokens on completion.

### Tool sessions
23. Key by `(tenant_id, conversation_id)`.
24. Cap tool-output size.
25. TTL/LRU eviction.

### Usage metering
26. One lock (one struct behind one lock) for the whole record.
27. Atomic accumulation.
28. Integer minor units or a decimal type.
29. Scope `/api/ai/usage` to the caller's tenant; shape the DTO.
30. Reserve-and-commit atomically.

### AI cost filter
31. Single locked check-and-deduct.
32. CAS the window; reset atomically.
33. Deduct on success, or refund on failure.
34. Decimal/integer money.

### Inventory
35. One lock spanning check-and-reserve.
36. Check-and-decrement under one lock.
37. Reserve atomically, all-or-nothing, honoring the return value.

### Duplicate detection
38. One lock for check-and-record.
39. Atomic check-and-record.

### Distributed sims
40. Apply writes synchronously (or read-through).
41. Order/version writes.
42. TTL > worst-case critical section, or renew (lease).
43. Fencing token; release only if owner matches.
44. Bounded backpressure or a durable queue; handle the send result.
45. Per-key ordering (partitioned consumers).
46. Idempotent consumers / dedup by event id.
47. Quorum + lease; single leader.
48. Sum shards on read, or refresh far more often.
49. Single-flight / request coalescing.

---

**Language-form note.** Rust's ownership + `Send + Sync` rules make the literal
Java data races **uncompilable**, so those bugs are preserved as the underlying
logic defect:

- **Bugs 26, 35, 38** — a `Mutex<HashMap>` whose lock is released between the
  check and the act, so the *operation* isn't atomic even though each map access
  is. Same exploitable window (lost update / oversell / duplicate).
- **Bugs 11, 32** — `Ordering::Relaxed` `load` + `store` instead of
  `fetch_*`/`compare_exchange`, so concurrent window resets still interleave.
- **Bug 44** — `try_send` on a bounded `tokio::mpsc` with the `Result` discarded —
  same at-most-once drop as the Java `offer` boolean ignored.
- **Bug 47** — leader starts `false`, flips `true` on the first 3s heartbeat
  (Java elected immediately). Same end state: every node believes it leads.

Everything else maps one-to-one. See `../python/DEVELOPMENT.md` for the literal
(GIL-caveated) reproduction of the same races.
