# DEVELOPMENT.md — Java / Spring Boot

How this service was **built and deliberately broken**, layer by layer. Not a
changelog of a real product — a construction narrative for an interview fixture.
Two parts:

1. **Build & plant** — scaffold the API from nothing, and as each layer goes in,
   plant the bugs that live in that layer.
2. **Fix walkthrough** — resolve all 49 bugs in order, with the intended fix.

> The 49 bugs are **intentional**. This document *describes* them; it does not
> fix them in the source. The answer key is [`BUGS.md`](./BUGS.md); the exercise
> framing is [`README.md`](./README.md). Do not sweep-fix the planted bugs.

Bug numbers/titles are identical in all three ports (`../python`, `../rust`);
only files/lines differ.

---

# Part 1 — Build the service, plant the bugs

Stack: Spring Boot 3.2.5, Java 17, in-memory. Run `mvn spring-boot:run` (:8080),
test `mvn test`. Package root `com.practice.orderapi`.

Build order below follows the request path: model → repository → DTO → service →
controller → filter chain → versioning → AI cluster → distributed cluster →
tests. Each step lists what to write, then the bug(s) to plant in it.

## Step 1 — Domain model (`model/`)

Write `Order`, `OrderItem`, `OrderStatus` (enum: PENDING/CONFIRMED/SHIPPED/…).
`Order` carries `id`, `tenantId`, `customerEmail`, `List<OrderItem>`,
`status`, `totalAmount`, `version`, `createdAt`, `updatedAt`.

`version` field exists specifically so the lost-update bug (15) has something to
*not* check. Leave it unused for now.

No bugs planted here — the model is the honest part.

## Step 2 — Repository (`repository/OrderRepository.java`)

In-memory `Map<String, Order>`. Seed on construction:

- `ord-001` alice@example.com, prod-1×2@29.99 + prod-2×3@12.50, CONFIRMED, `acme`
- `ord-002` bob@example.com, prod-3×1@89.99 + prod-4×1@45.00, SHIPPED, `globex`
- `ord-003` carol@example.com, prod-1×1@29.99, PENDING, `acme`

Expose **both** `findAll()` and `findAllByTenantId(tenant)`. The tenant-scoped
finder is written correctly and left here **on purpose** — Bug 14 is that the
service calls the unscoped one anyway. Plant the trap, not the leak, here.

## Step 3 — Request DTO (`dto/CreateOrderRequest.java`) → **Bugs 1, 4**

Fields `customerEmail`, `items`. Now break the contract:

- **Bug 1 (serialization):** annotate the items list `@JsonProperty("order_items")`.
  Clients POST `"items"`, Jackson binds nothing, the list deserializes to `null`.
- **Bug 4 (validation):** add **no** Jakarta constraints (`@NotNull`, `@NotEmpty`,
  `@Email`). The empty DTO is the vehicle; the missing `@Valid` on the controller
  (Step 6) is the other half. Together: `null` items reaches the service → NPE.

## Step 4 — Serialization config (`application.properties` + `config/AppConfig.java`) → **Bug 2**

- **Bug 2 (serialization):** set
  `spring.jackson.serialization.write-dates-as-timestamps=true`. `LocalDateTime`
  now serializes as `[2024,1,15,10,30,0]` instead of an ISO string. This is a
  *planted config bug*, not real config — the `README`/`CLAUDE.md` both call it
  out so nobody "tidies" it away.

## Step 5 — Service layer (`service/OrderService.java` + helpers) → **Bugs 5, 6, 14, 15, 16, 36, 37**

The service is where the most bugs cluster. Build `getAllOrders`,
`createOrder`, `updateOrderStatus`, plus an in-process list cache and an
`enrichOrderData` helper. Plant as you go:

- **Bug 5 (perf, `getAllOrders`):** for each order, stream all orders to count
  same-status peers into `sameStatusCount`; never use the result. O(n²) for
  nothing.
- **Bug 6 (perf, `enrichOrderData`):** `Thread.sleep(50)` per item, per order.
  ~300ms of dead latency on a 3-order list.
- **Bug 14 (multi-tenancy, `getAllOrders`):** call `orderRepository.findAll()` —
  the unscoped finder from Step 2. Tenant A sees tenant B's orders.
- **Bug 15 (concurrency, `updateOrderStatus`):** read order, set status, save —
  no lock, no `version` check. Concurrent updates: last write wins, silently.
- **Bug 16 (caching, `createOrder`):** populate `ordersCache` in `getAllOrders`
  with a 30s TTL, but never invalidate it in `createOrder`. New orders invisible
  up to 30s.
- **Bug 36 lives in `InventoryService`** (Step 5b) but its *caller* sin is here.
- **Bug 37 (inventory, `createOrder`):** check stock for ALL items in one loop,
  then reserve in a second loop. The gap between check and reserve is the race;
  multi-item orders widen it.

### Step 5b — `service/InventoryService.java` → **Bugs 35, 36**

Stock `Map<String,Integer>`: prod-1=100, prod-2=50, prod-3=10, prod-4=25,
prod-flash-1=5.

- **Bug 35 (thread-safety):** back it with a plain `HashMap`, not
  `ConcurrentHashMap`. Concurrent flash-sale writes corrupt it.
- **Bug 36 (TOCTOU):** expose `hasStock()` and `reserveStock()` as **separate**
  non-atomic calls. 100 requests all see 5 units available, all reserve → oversell.

### Step 5c — `service/DuplicateOrderDetector.java` → **Bugs 38, 39**

- **Bug 38 (thread-safety):** plain `HashMap` for `recentOrders`.
- **Bug 39 (TOCTOU):** `get()` then `put()` in `isDuplicate()`, non-atomic. Two
  identical requests both read `null`, both insert, both return `false`.

## Step 6 — Controller (`controller/OrderController.java`) → **Bug 4 (other half)**

Map the routes (`GET/POST /api/orders`, `GET/PUT /api/orders/{id}[/status]`,
`DELETE`, `/stock/{pid}`, `/count`, `/leader`).

- **Bug 4:** omit `@Valid` on `@RequestBody CreateOrderRequest`. Nothing triggers
  bean validation even if you later add constraints. Chains with Bug 1 → NPE.

## Step 7 — Exception handling (`exception/GlobalExceptionHandler.java`) → **Bug 3**

- **Bug 3 (error handling):** `handleGenericException()` returns
  `ResponseEntity.ok(body)` — HTTP **200** for server errors. Clients see success
  on failure. (Also: no handler for `MethodArgumentNotValidException`, which
  keeps Bug 4 quiet.)

## Step 8 — Filter chain (`filter/`) → **Bugs 9, 10, 11, 12, 13**

Runtime order **RateLimit(1) → Auth(2) → Idempotency(3)** (AiCost(4) added in
Step 10). Build each filter, plant its bug:

- **Bug 9 (idempotency, `IdempotencyFilter`):** `containsKey()` then `put()` —
  not atomic. Two same-key requests both pass. (Key also not tenant-scoped.)
- **Bug 10 (rate limit, `RateLimitFilter`):** one global `AtomicInteger` for all
  tenants. One noisy tenant starves everyone.
- **Bug 11 (rate limit, `RateLimitFilter`):** window reset is `windowStart = now;
  count.set(0)` — two non-atomic lines. Concurrent resets lose counts.
- **Bug 12 (auth, `AuthFilter`):** `VALID_TOKENS.get(token)` → `String.equals`
  short-circuits → timing side channel on token bytes.
- **Bug 13 (auth, `AuthFilter`):** only POST is role-checked. DELETE falls
  through with any valid token — a USER deletes what only ADMIN should.

## Step 9 — API versioning (`versioning/`) → **Bug 17**

`OrderControllerV1` returns the v1 shape. `OrderControllerV2`:

- **Bug 17 (versioning):** rename `customerEmail→email`, `totalAmount→total`,
  drop the `items` list — no migration, no deprecation window. Shared clients
  break silently.

## Step 10 — AI cluster (`ai/`) → **Bugs 18–34**

Exists mainly to host its bug category. Build controller, service, two metering
services, and the AI cost filter (the 4th filter).

### `ai/AiCompletionController.java` → **Bugs 18–22** (SSE streaming)

- **Bug 18:** `new SseEmitter(0L)` — dev assumes "no timeout"; Tomcat reads 0 as
  "server default 30s". Long streams cut off.
- **Bug 19:** no `onTimeout`/`onError`/`onCompletion` callbacks → dead-emitter
  writes, async context never reclaimed, thread leak.
- **Bug 20:** `Executors.newFixedThreadPool(2)` — 3rd concurrent stream queues
  forever; client holds an open, silent connection.
- **Bug 21:** catch block does `printStackTrace()`, never
  `emitter.completeWithError(e)`. Client hangs to timeout.
- **Bug 22:** `recordUsage()` runs **before** streaming. Aborted stream still
  bills tokens (phantom billing).

### `ai/AiCompletionService.java` → **Bugs 23–25** (tool-call sessions)

- **Bug 23:** sessions keyed by `conversationId` alone — no tenant prefix.
  globex can read/inject acme's session.
- **Bug 24:** tool output appended to context with no size cap → OOM + injection.
- **Bug 25:** `sessions` map never evicts → unbounded growth → OOM.

### `ai/AiUsageService.java` → **Bugs 26–30** (usage metering)

- **Bug 26:** `tokenUsage`/`tenantSpend` are plain `HashMap` — concurrent access
  corrupts / `ConcurrentModificationException`.
- **Bug 27:** `recordUsage` does `getOrDefault()` then `put()` — non-atomic RMW,
  lost updates (30–50% under load).
- **Bug 28:** `double` for money — IEEE-754 drift accumulates into billing error.
- **Bug 29:** `getUsageByTenant()` returns the internal map by reference —
  callers can `clear()`/`put()` and corrupt billing.
- **Bug 30:** `canAfford()` checks budget but doesn't reserve it — TOCTOU vs
  `recordUsage`, both requests overdraft.

### `ai/AiCostRateLimitFilter.java` → **Bugs 31–34** (4th filter)

- **Bug 31:** `getOrDefault()` + compare + `put()` — three ops, not atomic; ten
  requests all deduct from the same stale balance.
- **Bug 32:** `clear()` on window reset races concurrent read/write → free tokens.
- **Bug 33:** budget deducted **before** `chain.doFilter()`; downstream throw →
  budget burned, no value delivered, no rollback.
- **Bug 34:** `750 * 0.00003` in `double` — cost math drifts.

## Step 11 — Distributed cluster (`distributed/`) → **Bugs 40–49**

Single-process **simulation** of distributed primitives, each carrying a classic
consistency/concurrency bug.

- **`DistributedCacheService`** — **Bug 40** write-behind (500ms delayed `put`,
  `get` reads shared store → no read-your-writes); **Bug 41** put/invalidate on a
  2-thread pool reorder (late invalidate wipes a fresh put); **Bug 49** on-expiry
  miss has no single-flight → thundering herd.
- **`DistributedLockService`** — **Bug 42** `LOCK_TTL_MS=2000` shorter than the
  critical section; sweeper frees a still-held lock → two holders. **Bug 43**
  `acquireLock` returns `boolean`, not a fencing token; a revoked holder's write
  overwrites the new holder's (Kleppmann's Redlock critique).
- **`EventBusService`** — **Bug 44** `queue.offer()` return ignored on a cap-10
  queue → silent drop under burst. **Bug 45** FIFO read but 3-thread dispatch →
  CREATED/CANCELLED reorder → phantom reservation. **Bug 46** re-enqueue on
  handler exception with no dedup set → double-processing.
- **`LeaderElectionService`** — **Bug 47** `isLeader()` reads a **local** volatile
  boolean, self-elected on timeout, never externally revoked → split-brain dual
  leader; leader-only work (Bug 6 enrichment) runs twice.
- **`DistributedCounterService`** — **Bug 48** `getCount()` returns a 5s snapshot
  of summed shards, stale between refreshes; under flash-sale it's off by hundreds.

## Step 12 — Tests (`src/test/`) → **Bugs 7, 8**

Write tests that **pass** — and are weak on purpose.

- **Bug 7:** `getAllOrders` tests assert list size only (`.value(1)`), never field
  content. Passes even with Bug 1/2/14 active.
- **Bug 8:** no test POSTs an invalid/null body, so Bugs 1 + 4 go uncaught. No
  error-path coverage at all.

The green suite is the trap: it *looks* like the API works.

---

# Part 2 — Fix walkthrough (all 49, in order)

The intended fix for each planted bug. This is the worklist to *undo* Part 1.
Do not apply these to the practice copy — they are the answer key restated as a
sequence.

### Serialization / contract
1. `CreateOrderRequest.items`: `@JsonProperty("items")` (or drop the annotation).
2. `application.properties`: `write-dates-as-timestamps=false`, or register
   `JavaTimeModule` + disable `WRITE_DATES_AS_TIMESTAMPS`.
3. `GlobalExceptionHandler`: return `status(INTERNAL_SERVER_ERROR)`, not `ok()`.
4. `OrderController`: add `@Valid`; add DTO constraints; handle
   `MethodArgumentNotValidException` → 400.

### Performance
5. `OrderService.getAllOrders`: delete the unused `sameStatusCount`, or precompute
   a status→count map once.
6. `enrichOrderData`: remove the `Thread.sleep`; if enrichment is real, batch/async.

### Tests
7. Assert real fields: `jsonPath("$[0].id").value("ord-001")`.
8. Add negative-path tests (null/empty body → 400; unauth → 401/403; 404).

### Idempotency / rate limiting
9. `IdempotencyFilter`: `putIfAbsent()`/`computeIfAbsent()`; prefix key by tenant.
10. `RateLimitFilter`: `ConcurrentHashMap<tenant, AtomicInteger>`.
11. `RateLimitFilter`: `synchronized` reset, or sliding-window buckets.

### Auth / multi-tenancy
12. `AuthFilter`: `MessageDigest.isEqual` (constant-time) or JWT verification.
13. `AuthFilter`: require ADMIN for DELETE `.../orders`.
14. `OrderService.getAllOrders`: use `findAllByTenantId(tenant)` (from request attr).

### Consistency / caching / versioning
15. `updateOrderStatus`: check+bump `version` (optimistic lock); reject stale.
16. `createOrder`: `ordersCache = null` on mutation.
17. V2: keep v1 field names, add new ones additively; document migration.

### SSE streaming
18. `SseEmitter(-1L)`/`Long.MAX_VALUE`, or an explicit generous timeout.
19. Register `onTimeout`/`onError`/`onCompletion` for cleanup.
20. Size the pool (`newCachedThreadPool` bounded, or by CPU count).
21. `emitter.completeWithError(e)` in the catch block.
22. `recordUsage` **after** `emitter.complete()`, with actual tokens.

### Tool sessions
23. Key sessions by `tenantId + ":" + conversationId`; validate on retrieval.
24. Cap tool-output length (e.g. 100KB) → 413 on oversize.
25. TTL/LRU eviction (scheduled cleanup, Caffeine/Guava).

### Usage metering
26. `ConcurrentHashMap` (or synchronize).
27. `tokenUsage.merge(tenant, tokens, Long::sum)`.
28. `BigDecimal` or integer micro-cents.
29. Return `unmodifiableMap(new HashMap<>(...))` — defensive copy.
30. Atomic check-and-deduct (synchronized or `compareAndSet`).

### AI cost filter
31. `remainingBudgets.compute(...)` atomic read-check-update.
32. Epoch-bucketed keys instead of `clear()`, or synchronize reset.
33. `try/catch` around `doFilter`; `merge(tenant, cost, Double::sum)` refund on throw.
34. `BigDecimal`/integer micro-dollars.

### Inventory
35. `ConcurrentHashMap` for stock.
36. `synchronized reserveStock` (check+decrement atomic), or
    `stock.compute(...)`; drop the separate `hasStock` call.
37. Reserve one-at-a-time in a single loop; roll back earlier reservations on
    failure.

### Duplicate detection
38. `ConcurrentHashMap` for `recentOrders`.
39. `recentOrders.compute(...)`/`putIfAbsent` for atomic check-and-insert.

### Distributed sims
40. Write-through `put` (synchronous to `sharedStore`), or a local write buffer
    `get()` checks first.
41. Single-threaded propagation executor, or version writes to reject stale
    invalidations.
42. TTL ≫ worst-case critical section, or lease renewal / watchdog.
43. Return a monotonic fencing token; storage rejects writes with an older token.
44. `put()` (blocking backpressure), or check `offer()` and dead-letter/throw.
45. Partition by `orderId` → per-key single-threaded executor (Kafka-style).
46. Consumer-side `processedEvents` set (`ConcurrentHashMap.newKeySet()`).
47. Verify leadership against shared state each call, not a cached local flag.
48. Sum shards on demand in `getCount()`, or document bounded staleness.
49. Lock-per-key single-flight (`computeIfAbsent` + double-checked `get`).

---

**Parity note.** Same 49 in `../python/DEVELOPMENT.md` and
`../rust/DEVELOPMENT.md`. Rust can't host the literal data races (26/35/38,
11/32) — it reproduces them as the equivalent logic defect; see that doc's
language-form notes.
