# Building (and Breaking) an Order API — Java / Spring Boot

A guided walkthrough. We build an in-memory Order Management API from nothing,
and at each layer we plant the bug that layer is famous for — then, later, we go
back through all 49 and fix them one at a time. Read it top to bottom like a
blog: each stop has a short "why this layer" intro, the **buggy** code as it
ships in this repo, and the **fix** you'd write in a code review.

> **These 49 bugs are intentional.** This document *shows* them and *narrates*
> the fix in prose — it does **not** patch the source. The source stays broken so
> you can hunt it yourself. Answer key: [`BUGS.md`](./BUGS.md). Exercise framing:
> [`README.md`](./README.md). Don't sweep-fix the planted bugs in the tree.

Same 49 bug numbers/titles in the [Python](../python/DEVELOPMENT.md) and
[Rust](../rust/DEVELOPMENT.md) ports — only files and idioms differ.

**Stack:** Spring Boot 3.2.5, Java 17, in-memory (no DB). Run
`mvn spring-boot:run` (:8080), test `mvn test`. Root package
`com.practice.orderapi`.

We walk the request path: model → repository → DTO → config → service →
controller → error handler → filter chain → versioning → AI cluster →
distributed cluster → tests. That order matters — each bug tends to depend on the
layer before it.

---

## Part 1 — Build it, break it

### Stop 1 — The domain model (no bugs yet)

Start honest. `model/Order.java`, `OrderItem`, `OrderStatus` (enum
`PENDING/CONFIRMED/SHIPPED/…`). An `Order` carries `id`, `tenantId`,
`customerEmail`, `List<OrderItem>`, `status`, `totalAmount`, `version`,
`createdAt`, `updatedAt`.

One thing to notice: `version`. Nothing reads it yet. It's here so that later,
when we write the lost-update bug, there's a field sitting right there that the
code *should* check and doesn't. Foreshadowing.

No bugs in the model. This is the one place everything is correct.

### Stop 2 — The repository, and a trap

`repository/OrderRepository.java` is a `ConcurrentHashMap<String, Order>` seeded
at `@PostConstruct` with three orders:

- `ord-001` alice@example.com, prod-1×2@29.99 + prod-2×3@12.50, CONFIRMED, `acme`
- `ord-002` bob@example.com, prod-3×1@89.99 + prod-4×1@45.00, SHIPPED, `globex`
- `ord-003` carol@example.com, prod-1×1@29.99, PENDING, `acme`

Here's the subtle part. We expose **two** finders:

```java
public List<Order> findAll() {
    return new ArrayList<>(orders.values());
}

public List<Order> findAllByTenantId(String tenantId) {
    return orders.values().stream()
            .filter(o -> tenantId.equals(o.getTenantId()))
            .collect(Collectors.toList());
}
```

`findAllByTenantId` is *correct* and *unused*. That's the trap for Bug 14 — the
leak isn't in the repository, it's in the service reaching for `findAll()`
instead. We plant the loaded gun here; the trigger comes at Stop 5.

### Stop 3 — The request DTO: two bugs in one small file

`dto/CreateOrderRequest.java`. This is the first thing a client touches, so it's
the first place to break the contract.

**Bug 1 — the field that silently vanishes.** The API doc says POST `items`. The
DTO says otherwise:

```java
public class CreateOrderRequest {

    @JsonProperty("customer_email")
    private String customerEmail;

    @JsonProperty("order_items")          // Bug 1: client sends "items"
    private List<OrderItemRequest> items;
    // ...
}
```

A client POSTs `{"items":[...]}`. Jackson looks for `order_items`, finds nothing,
leaves `items` empty. The order is created with **zero items** and
`total_amount` computes to `-0.0`. No error — the data just evaporates. This is
the repo's signature "looks fine, isn't" bug.

**Fix:**

```java
@JsonProperty("items")
private List<OrderItemRequest> items;
```

**Bug 4 (half of it) — no validation constraints.** The DTO has *no* Jakarta
annotations — no `@NotNull`, `@NotEmpty`, `@Email`, `@Positive`:

```java
// buggy: nothing guards these
private String customerEmail;
private List<OrderItemRequest> items;
```

Empty items, negative quantity, blank email all deserialize happily. This is
only half the bug — the missing `@Valid` at the controller (Stop 6) is what lets
it through. **Fix:** add the constraints now, wire `@Valid` at Stop 6.

```java
@NotBlank @Email
private String customerEmail;

@NotEmpty @Valid
private List<OrderItemRequest> items;
```

### Stop 4 — Serialization config: dates as an int array

`src/main/resources/application.properties`. One line breaks every timestamp in
every response:

```properties
server.port=8080
spring.jackson.serialization.write-dates-as-timestamps=true
```

**Bug 2.** With this on, `LocalDateTime` serializes as
`[2024,1,15,10,30,0]` instead of an ISO-8601 string. Every client parsing
`created_at` as a string breaks. It's disguised as ordinary config, which is why
`README.md` and `CLAUDE.md` both flag it — so nobody "tidies" it away thinking
it's real.

(`config/AppConfig.java` is deliberately empty — the bug lives entirely in the
properties file.)

**Fix:**

```properties
spring.jackson.serialization.write-dates-as-timestamps=false
```

or register `JavaTimeModule` and disable `WRITE_DATES_AS_TIMESTAMPS` on the
`ObjectMapper`.

### Stop 5 — The service layer, where the bugs cluster

`service/OrderService.java` is the heaviest stop. Six bugs. Take them in the
order the code executes.

**Bug 14 — the tenant leak fires.** Remember the unused scoped finder from
Stop 2? Here's the caller picking wrong:

```java
public List<OrderResponse> getAllOrders() {
    List<Order> allOrders = orderRepository.findAll();   // Bug 14: every tenant
    // ...
}
```

acme calls `GET /api/orders` and sees globex's orders. **Fix:** thread the
authenticated tenant through and call `findAllByTenantId(tenant)`.

**Bug 5 — O(n²) for a number nobody uses.** Right inside that same list build:

```java
for (Order order : allOrders) {
    long sameStatusCount = allOrders.stream()
            .filter(o -> o.getStatus() == order.getStatus())
            .count();                                     // Bug 5: computed, discarded
    responses.add(OrderResponse.fromOrder(order));
}
```

For every order we scan every order — then throw the count away. **Fix:** delete
it, or if it were real, compute a `status → count` map once.

**Bug 6 — 50ms of sleep per item.** The "enrichment" helper:

```java
private void enrichOrderData(Order order) {
    for (OrderItem item : order.getItems()) {
        try {
            Thread.sleep(50);                             // Bug 6: dead latency
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }
}
```

And it's called guarded by leadership:

```java
if (leaderElection.isLeader()) {
    enrichOrderData(order);
}
```

That guard looks like it limits the damage — except Bug 47 makes *every* node a
leader, so it always runs. A 3-order list eats ~300ms for nothing. **Fix:**
remove the sleep; if enrichment is real, batch it off the request path.

**Bug 16 — the cache that never clears.** The service keeps its own list cache:

```java
private List<OrderResponse> ordersCache = null;
private static final long CACHE_TTL_MS = 30_000;

public OrderResponse createOrder(CreateOrderRequest request) {
    // ... save order ...
    distributedCache.invalidate("orders:all");            // Bug 16: wrong cache
    // ordersCache is never nulled here
}
```

`createOrder` invalidates the *distributed* cache but never touches the local
`ordersCache`. New orders stay invisible for up to 30s. **Fix:** `ordersCache =
null;` on every mutation.

**Bug 15 — lost update.** `updateOrderStatus` is read-modify-write with no guard:

```java
public OrderResponse updateOrderStatus(String id, OrderStatus newStatus) {
    Order order = orderRepository.findById(id)
            .orElseThrow(() -> new OrderNotFoundException(id));
    order.setStatus(newStatus);                           // Bug 15: no version check
    return OrderResponse.fromOrder(orderRepository.save(order));
}
```

Remember `version` from Stop 1? Never read. Two concurrent updates: last write
wins, the other vanishes silently. **Fix:** check-and-bump `version` (optimistic
lock) and reject stale writes.

**Bug 37 — check-all-then-reserve.** Ordering does inventory in two passes:

```java
for (OrderItem item : request.getItems()) {              // pass 1: check
    if (!inventoryService.hasStock(item.getProductId(), item.getQuantity())) {
        throw new InsufficientStockException(item.getProductId());
    }
}
for (OrderItem item : request.getItems()) {              // pass 2: reserve
    inventoryService.reserveStock(item.getProductId(), item.getQuantity());
}                                                         // Bug 37: return ignored
```

The gap between the two loops is the race, and `reserveStock`'s boolean return is
thrown away — a reservation can fail mid-way and the order still commits.
**Fix:** reserve one item at a time in a single loop, honor the return, roll back
earlier reservations on failure.

#### Stop 5b — Inventory: the flash-sale oversell

`service/InventoryService.java`. Seed: prod-1=100, prod-2=50, prod-3=10,
prod-4=25, prod-flash-1=5.

**Bug 35 — plain HashMap.** The stock map isn't concurrent:

```java
private final Map<String, Integer> stock = new HashMap<>(Map.of(
        "prod-1", 100, "prod-2", 50, "prod-3", 10,
        "prod-4", 25, "prod-flash-1", 5));                // Bug 35: not ConcurrentHashMap
```

Concurrent flash-sale writes corrupt it. **Fix:** `ConcurrentHashMap`.

**Bug 36 — TOCTOU across two methods.** Check and reserve are separate,
non-atomic calls:

```java
public boolean hasStock(String productId, int qty) {
    return stock.getOrDefault(productId, 0) >= qty;
}

public boolean reserveStock(String productId, int qty) {
    int available = stock.getOrDefault(productId, 0);     // Bug 36: gap here
    if (available >= qty) {
        stock.put(productId, available - qty);
        return true;
    }
    return false;
}
```

100 concurrent orders each call `hasStock` (all see 5), then all `reserveStock` →
you sell 100 of 5. **Fix:** one `synchronized` check-and-decrement, or
`stock.compute(...)`; drop the separate `hasStock`.

#### Stop 5c — Duplicate detector: same shape, different map

`service/DuplicateOrderDetector.java`.

**Bug 38 — plain HashMap again.**

```java
private final Map<String, Long> recentOrders = new HashMap<>();
private static final long DEDUP_WINDOW_MS = 5_000;
```

**Bug 39 — check-then-record, non-atomic:**

```java
public boolean isDuplicate(String tenantId, String fingerprint) {
    String key = tenantId + ":" + fingerprint;
    Long last = recentOrders.get(key);                    // read
    long now = System.currentTimeMillis();
    if (last != null && now - last < DEDUP_WINDOW_MS) {
        return true;
    }
    recentOrders.put(key, now);                           // Bug 39: write, gap between
    return false;
}
```

Two identical requests both read `null`, both insert, both return `false` — the
duplicate sails through. **Fix:** `ConcurrentHashMap` + `compute`/`putIfAbsent`
so check-and-record is one atomic step.

### Stop 6 — The controller closes the validation gap (by not closing it)

`controller/OrderController.java` maps the routes. The bug here is an omission —
the second half of Bug 4:

```java
@PostMapping
public ResponseEntity<OrderResponse> createOrder(
        @RequestBody CreateOrderRequest request) {        // Bug 4: no @Valid
    return ResponseEntity.status(HttpStatus.CREATED)
            .body(orderService.createOrder(request));
}
```

No `@Valid`, so even if you add the DTO constraints from Stop 3, nothing runs
them. Combined with Bug 1, a null/empty items list reaches the service. **Fix:**
`@Valid @RequestBody CreateOrderRequest request`.

### Stop 7 — The error handler that lies about success

`exception/GlobalExceptionHandler.java`.

**Bug 3.** The not-found path is fine, but the generic catch-all returns **200**:

```java
@ExceptionHandler(Exception.class)
public ResponseEntity<Map<String, Object>> handleGenericException(Exception ex) {
    Map<String, Object> body = new HashMap<>();
    body.put("error", ex.getMessage());
    return ResponseEntity.ok(body);                       // Bug 3: HTTP 200 on failure
}
```

A NullPointerException comes back as `200 OK`. Every client's error handling is
blind. There's also no `MethodArgumentNotValidException` handler, which keeps
Bug 4 quiet. **Fix:** return `status(INTERNAL_SERVER_ERROR)`; add a 400 handler
for validation failures.

### Stop 8 — The filter chain

`filter/`. Runtime order **RateLimit(1) → Auth(2) → Idempotency(3)** (AiCost(4)
arrives with the AI cluster). Ordered by `@Order(n)`. One bug (often two) per
filter.

**Bug 10 — global rate limit.** `RateLimitFilter` counts everyone in one bucket:

```java
private final AtomicInteger requestCount = new AtomicInteger(0);
private volatile long windowStart = System.currentTimeMillis();
private static final int MAX_REQUESTS = 100;
private static final long WINDOW_SIZE_MS = 60_000;        // Bug 10: no per-tenant key
```

One noisy tenant starves the rest. **Fix:** `ConcurrentHashMap<tenant,
AtomicInteger>`.

**Bug 11 — the window reset race.** Reset is two non-atomic lines:

```java
if (now - windowStart > WINDOW_SIZE_MS) {
    windowStart = now;                                    // Bug 11: line 1
    requestCount.set(0);                                  // line 2 — gap between them
}
```

Concurrent threads interleave between the two writes and lose counts. **Fix:**
`synchronized` reset, or sliding-window buckets.

**Bug 12 — timing side channel.** `AuthFilter` compares tokens with map lookup +
`String.equals`:

```java
TokenInfo info = VALID_TOKENS.get(token);                 // Bug 12: not constant-time
if (info == null) {
    // 401
}
```

`String.equals` short-circuits on the first differing byte — measurable, so
tokens can be guessed byte by byte. **Fix:** `MessageDigest.isEqual` (constant
time) or real JWT verification.

**Bug 13 — DELETE has no authz.** Only POST is role-checked:

```java
if ("POST".equals(method) && path.contains("/orders")) {
    if (!"admin".equals(info.role)) {
        // 403
    }
}                                                         // Bug 13: DELETE falls through
```

A `token-user-globex` can `DELETE` acme's `ord-003`. Verified. **Fix:** require
ADMIN (and tenant scope) for DELETE too.

**Bug 9 — idempotency TOCTOU.** `IdempotencyFilter` checks then stores in two
steps:

```java
if (processedKeys.containsKey(key)) {                     // Bug 9: check
    // return cached
}
// ... process request ...
processedKeys.put(key, body);                             // store — gap between
```

Two same-key requests both pass the `containsKey` before either `put`s. The key
is also not tenant-scoped (cross-tenant replay). **Fix:**
`putIfAbsent`/`computeIfAbsent`; prefix the key with tenant.

### Stop 9 — Versioning: the breaking v2

`versioning/OrderControllerV2.java`.

**Bug 17.** v2 renames and drops fields with no migration path:

```java
public static OrderResponseV2 fromOrder(Order order) {
    OrderResponseV2 r = new OrderResponseV2();
    r.email = order.getCustomerEmail();       // was customer_email
    r.total = order.getTotalAmount();         // was total_amount
    r.itemCount = order.getItems().size();    // items list dropped entirely
    // updatedAt dropped
    return r;                                 // Bug 17: shared clients break silently
}
```

**Fix:** additive versioning — keep the v1 field names, add new ones alongside,
document the migration.

### Stop 10 — The AI cluster (Bugs 18–34)

`ai/`. This whole cluster exists to host its bug category: SSE streaming, tool
sessions, usage metering, and the 4th filter.

**SSE streaming — `ai/AiCompletionController.java` (Bugs 18–22).**

```java
private final ExecutorService streamExecutor =
        Executors.newFixedThreadPool(2);                  // Bug 20: only 2 slots

@PostMapping("/completions/stream")
public SseEmitter stream(@RequestBody CompletionRequest req) {
    SseEmitter emitter = new SseEmitter(0L);              // Bug 18: 0 = 30s default, not "none"
    String tenant = /* ... */;
    usageService.recordUsage(tenant, req.getModel(), estimatedTokens); // Bug 22: bills before streaming
    streamExecutor.submit(() -> {
        try {
            for (String frag : SIMULATED_RESPONSES) {
                emitter.send(frag);
            }
            emitter.complete();
        } catch (Exception e) {
            e.printStackTrace();                          // Bug 21: no completeWithError
        }
    });
    return emitter;                                       // Bug 19: no onTimeout/onError/onCompletion
}
```

- **Bug 18** — `new SseEmitter(0L)`: Tomcat reads 0 as its 30s default, not "no
  timeout". Long streams cut off. **Fix:** `SseEmitter(Long.MAX_VALUE)` or an
  explicit generous timeout.
- **Bug 19** — no lifecycle callbacks → dead-emitter writes, async context never
  reclaimed, thread leak. **Fix:** register `onTimeout`/`onError`/`onCompletion`.
- **Bug 20** — a 2-thread pool: the 3rd concurrent stream queues forever on an
  open, silent connection. **Fix:** size the pool properly.
- **Bug 21** — `printStackTrace()` instead of `emitter.completeWithError(e)`; the
  client hangs to timeout. **Fix:** complete with the error.
- **Bug 22** — `recordUsage` runs *before* the stream, so an aborted stream still
  bills full tokens. **Fix:** meter *after* `emitter.complete()`, with actual
  tokens streamed.

**Tool sessions — `ai/AiCompletionService.java` (Bugs 23–25).**

```java
private final Map<String, ToolCallSession> sessions = new ConcurrentHashMap<>();

public void handleToolCallRequest(String conversationId, ...) {
    sessions.put(conversationId, session);                // Bug 23: no tenant in key
}

public void handleToolResult(String conversationId, String output) {
    ToolCallSession session = sessions.get(conversationId);
    session.contextHistory.add("tool_result: " + output); // Bug 24: unbounded
}
// Bug 25: sessions store createdAt but are never swept
```

- **Bug 23** — keyed by `conversationId` alone, so globex can resume acme's
  session. **Fix:** key by `tenantId + ":" + conversationId`, validate on
  retrieval.
- **Bug 24** — tool output appended with no size cap → OOM + prompt injection
  surface. **Fix:** cap length, reject oversize (413).
- **Bug 25** — sessions never evicted → unbounded map growth → OOM. **Fix:**
  TTL/LRU eviction.

**Usage metering — `ai/AiUsageService.java` (Bugs 26–30).**

```java
private final Map<String, Long> tokenUsage = new HashMap<>();     // Bug 26: plain HashMap
private final Map<String, Double> tenantSpend = new HashMap<>();  // Bug 28: money as double

public void recordUsage(String tenant, String model, long tokens) {
    tokenUsage.put(tenant, tokenUsage.getOrDefault(tenant, 0L) + tokens); // Bug 27: non-atomic RMW
    double cost = tokens * MODEL_COSTS.get(model);
    tenantSpend.put(tenant, tenantSpend.getOrDefault(tenant, 0.0) + cost);
}

public Map<String, Long> getUsageByTenant() {
    return tokenUsage;                                    // Bug 29: live internal reference
}

public boolean canAfford(String tenant, double cost) {    // Bug 30: separate from recordUsage
    return tenantSpend.getOrDefault(tenant, 0.0) + cost <= TENANT_BUDGETS.get(tenant);
}
```

- **Bug 26** — plain `HashMap` under concurrency → corruption /
  `ConcurrentModificationException`. **Fix:** `ConcurrentHashMap`.
- **Bug 27** — `getOrDefault` then `put` is non-atomic; 30–50% of updates lost
  under load. **Fix:** `merge(tenant, tokens, Long::sum)`.
- **Bug 28** — `double` money drifts (IEEE-754). **Fix:** `BigDecimal` or integer
  micro-cents.
- **Bug 29** — returns the internal map by reference; a caller can `clear()` it.
  **Fix:** return a defensive `unmodifiableMap(new HashMap<>(...))`.
- **Bug 30** — `canAfford` checks but doesn't reserve; two requests both pass and
  overdraft. **Fix:** atomic check-and-deduct.

**AI cost filter — `ai/AiCostRateLimitFilter.java` (Bugs 31–34), the 4th
filter.**

```java
private final Map<String, Double> remainingBudgets = new ConcurrentHashMap<>();
private static final double DEFAULT_HOURLY_BUDGET = 10.0;
private static final int ESTIMATED_TOKENS_PER_REQUEST = 750;

double remaining = remainingBudgets.getOrDefault(tenant, DEFAULT_HOURLY_BUDGET);
double estimatedCost = ESTIMATED_TOKENS_PER_REQUEST * 0.00003;  // Bug 34: double math
if (remaining < estimatedCost) { /* 429 */ }
remainingBudgets.put(tenant, remaining - estimatedCost);       // Bug 31: get+check+put not atomic
chain.doFilter(req, res);                                      // Bug 33: deducted before, no rollback
// on window reset elsewhere: remainingBudgets.clear();        // Bug 32: races readers
```

- **Bug 31** — get/check/put is three ops, not atomic; concurrent requests deduct
  from the same stale balance. **Fix:** `remainingBudgets.compute(...)`.
- **Bug 32** — `clear()` on reset races concurrent read/write → free tokens.
  **Fix:** epoch-bucketed keys, or synchronize the reset.
- **Bug 33** — deducted *before* `chain.doFilter`; a downstream throw burns budget
  with nothing delivered and no refund. **Fix:** deduct on success, or refund on
  throw.
- **Bug 34** — `750 * 0.00003` in `double` drifts. **Fix:** `BigDecimal`/integer
  micro-dollars.

### Stop 11 — The distributed cluster (Bugs 40–49)

`distributed/`. A single-process *simulation* of distributed primitives, each
carrying a textbook consistency/concurrency bug.

**`DistributedCacheService` (Bugs 40, 41, 49).**

```java
private static final long PROPAGATION_DELAY_MS = 500;
private final ExecutorService propagationExecutor = Executors.newFixedThreadPool(2);

public void put(String key, Object value) {
    propagationExecutor.submit(() -> {
        Thread.sleep(PROPAGATION_DELAY_MS);               // Bug 40: write-behind
        sharedStore.put(key, entry);
    });
}

public void invalidate(String key) {
    propagationExecutor.submit(() -> {
        Thread.sleep(PROPAGATION_DELAY_MS);               // Bug 41: reorders vs put on 2-thread pool
        sharedStore.remove(key);
    });
}
```

- **Bug 40** — a `put` applies 500ms late, so an immediate read misses your own
  write. **Fix:** write-through, or a local buffer `get()` checks first.
- **Bug 41** — put and invalidate race on the 2-thread pool; a late invalidate
  wipes a fresh put. **Fix:** single-threaded propagation, or version the writes.
- **Bug 49** — an on-expiry miss has no single-flight, so N readers all recompute
  (thundering herd). **Fix:** lock-per-key single-flight.

**`DistributedLockService` (Bugs 42, 43).**

```java
private static final long LOCK_TTL_MS = 2000;             // Bug 42: shorter than critical section

public boolean acquireLock(String resourceKey) {
    String ownerId = Thread.currentThread().getName();
    LockEntry entry = new LockEntry(ownerId, now, LOCK_TTL_MS);
    return locks.putIfAbsent(resourceKey, entry) == null; // Bug 43: returns boolean, no fencing token
}

public void releaseLock(String resourceKey) {
    locks.remove(resourceKey);                            // release ignores owner
}
```

- **Bug 42** — 2s TTL + 500ms sweeper expires a still-held lock → two holders.
  **Fix:** TTL ≫ worst-case critical section, or lease renewal.
- **Bug 43** — no fencing token; a revoked holder's write clobbers the new
  holder's (Kleppmann's Redlock critique), and `releaseLock` removes the entry
  without checking `owner`. **Fix:** return a monotonic fencing token; release
  only if owner matches.

**`EventBusService` (Bugs 44, 45, 46).**

```java
private final ArrayBlockingQueue<OrderEvent> eventQueue = new ArrayBlockingQueue<>(10);
private final ExecutorService consumerPool = Executors.newFixedThreadPool(3);

public void publish(OrderEvent event) {
    eventQueue.offer(event);                              // Bug 44: boolean return ignored → silent drop
}

private void dispatchLoop() {
    OrderEvent event = eventQueue.take();
    for (Consumer<OrderEvent> handler : handlers) {
        consumerPool.submit(() -> {                       // Bug 45: 3-thread fan-out reorders
            try {
                handler.accept(event);
            } catch (Exception e) {
                eventQueue.offer(event);                  // Bug 46: re-enqueue, no dedup → double-process
            }
        });
    }
}
```

- **Bug 44** — `offer` returns `false` when the cap-10 queue is full; ignored →
  silent drop under burst. **Fix:** blocking `put` (backpressure), or handle the
  boolean / dead-letter.
- **Bug 45** — FIFO read but 3-thread dispatch → CREATED/CANCELLED reorder →
  phantom reservation. **Fix:** partition by `orderId` to per-key single-threaded
  executors.
- **Bug 46** — re-enqueue on handler exception with no dedup → the same event
  processed twice. **Fix:** consumer-side `processedEvents` set.

**`LeaderElectionService` (Bug 47).**

```java
private volatile boolean isCurrentNodeLeader = false;

public boolean isLeader() {
    return isCurrentNodeLeader;                           // Bug 47: local flag, never revoked
}

private void heartbeatCheck() {
    if (isCurrentNodeLeader) { lastHeartbeatMs = now; return; }
    if (currentLeaderId == null || (now - lastHeartbeatMs) > ELECTION_TIMEOUT_MS) {
        currentLeaderId = localNodeId;
        isCurrentNodeLeader = true;                       // self-elects, never steps down
    }
}
```

**Bug 47** — every node self-elects on timeout and reads a *local* boolean that's
never externally revoked → split-brain dual leader. That's why Bug 6's
leader-only enrichment runs everywhere. **Fix:** verify leadership against shared
state each call (quorum + lease), never a cached local flag.

**`DistributedCounterService` (Bug 48).**

```java
private final AtomicLong[] shards = new AtomicLong[SHARD_COUNT];
private volatile long localSnapshot = 0;

public void increment() {
    shards[ThreadLocalRandom.current().nextInt(SHARD_COUNT)].incrementAndGet();
}

public long getCount() {
    return localSnapshot;                                 // Bug 48: 5s-stale snapshot
}

private void refreshSnapshot() {                          // runs every 5s
    long sum = 0;
    for (AtomicLong shard : shards) sum += shard.get();
    localSnapshot = sum;
}
```

**Bug 48** — `getCount()` returns a snapshot refreshed every 5s, not the live
shard sum; under a flash sale it's off by hundreds. **Fix:** sum shards on demand
in `getCount()`, or document bounded staleness.

### Stop 12 — The tests that pass on purpose

`src/test/`. The suite is green — and that green is the trap.

**Bug 7 — assertions that check nothing real.** `OrderControllerTest`:

```java
mockMvc.perform(get("/api/orders"))
        .andExpect(status().isOk())
        .andExpect(jsonPath("$").isArray())
        .andExpect(jsonPath("$.length()").value(1));      // Bug 7: size only, never field content
```

Passes with Bug 1, 2, and 14 all active — it never asserts `$[0].id ==
"ord-001"` or checks the date shape or the tenant. **Fix:** assert real fields.

**Bug 8 — no negative paths.** Every test posts a *valid* body. Nothing sends a
null/empty/invalid body, nothing checks a 401/403/404 or a rate-limit 429 — so
Bugs 1 + 4 go completely uncaught:

```java
// buggy: the whole suite is happy-path. There is no test like:
//   post invalid body   → expect 400
//   unauth request       → expect 401
//   cross-tenant delete  → expect 403
```

**Fix:** add negative-path coverage (invalid body → 400, unauth → 401/403, 404,
oversell, rate limit).

---

## Part 2 — The fix worklist (all 49, in order)

The condensed answer key — the sequence that undoes Part 1. Don't apply it to the
practice copy.

**Serialization / contract**
1. `CreateOrderRequest.items`: `@JsonProperty("items")` (or drop the rename).
2. `application.properties`: `write-dates-as-timestamps=false` (or `JavaTimeModule`).
3. `GlobalExceptionHandler`: `status(INTERNAL_SERVER_ERROR)`, not `ok()`.
4. `OrderController`: add `@Valid`; add DTO constraints; handle `MethodArgumentNotValidException` → 400.

**Performance**
5. `getAllOrders`: delete the discarded `sameStatusCount` (or precompute a map).
6. `enrichOrderData`: remove the `Thread.sleep`; batch/async if real.

**Tests**
7. Assert real fields (`$[0].id == "ord-001"`).
8. Add negative-path tests (null/empty → 400, unauth → 401/403, 404).

**Idempotency / rate limiting**
9. `IdempotencyFilter`: `putIfAbsent`/`computeIfAbsent`; tenant-prefix the key.
10. `RateLimitFilter`: `ConcurrentHashMap<tenant, AtomicInteger>`.
11. `RateLimitFilter`: `synchronized` reset, or sliding-window buckets.

**Auth / multi-tenancy**
12. `AuthFilter`: `MessageDigest.isEqual` (constant-time) or JWT.
13. `AuthFilter`: require ADMIN for DELETE `.../orders`.
14. `getAllOrders`: `findAllByTenantId(tenant)`.

**Consistency / caching / versioning**
15. `updateOrderStatus`: optimistic lock on `version`; reject stale.
16. `createOrder`: `ordersCache = null` on mutation.
17. v2: additive fields; document migration.

**SSE streaming**
18. `SseEmitter(Long.MAX_VALUE)` or explicit generous timeout.
19. Register `onTimeout`/`onError`/`onCompletion`.
20. Size the stream pool.
21. `emitter.completeWithError(e)` in catch.
22. `recordUsage` after `complete()`, actual tokens.

**Tool sessions**
23. Key by `tenantId + ":" + conversationId`; validate on retrieval.
24. Cap tool-output length → 413 on oversize.
25. TTL/LRU eviction.

**Usage metering**
26. `ConcurrentHashMap` (or synchronize).
27. `tokenUsage.merge(tenant, tokens, Long::sum)`.
28. `BigDecimal` / integer micro-cents.
29. Return a defensive `unmodifiableMap` copy.
30. Atomic check-and-deduct.

**AI cost filter**
31. `remainingBudgets.compute(...)` atomic.
32. Epoch-bucketed keys, or synchronized reset.
33. Deduct on success / refund on throw.
34. `BigDecimal` / integer micro-dollars.

**Inventory**
35. `ConcurrentHashMap` for stock.
36. `synchronized` check-and-decrement (or `compute`); drop separate `hasStock`.
37. Reserve one-at-a-time, all-or-nothing, honor the return.

**Duplicate detection**
38. `ConcurrentHashMap` for `recentOrders`.
39. `compute`/`putIfAbsent` for atomic check-and-record.

**Distributed sims**
40. Write-through `put`, or local buffer checked first.
41. Single-threaded propagation, or version writes.
42. TTL ≫ critical section, or lease renewal.
43. Fencing token; release only if owner matches.
44. Blocking `put`, or handle `offer`/dead-letter.
45. Partition by `orderId` → per-key single-threaded executor.
46. Consumer-side dedup set.
47. Verify leadership against shared state each call.
48. Sum shards on demand, or document bounded staleness.
49. Lock-per-key single-flight.

---

**Parity note.** The same 49 live in [`../python/DEVELOPMENT.md`](../python/DEVELOPMENT.md)
and [`../rust/DEVELOPMENT.md`](../rust/DEVELOPMENT.md). Rust can't host the literal
data races (26/35/38 non-threadsafe map, 11/32 window-reset) — it reproduces them
as the equivalent logic defect (a `Mutex` released between check and act; `Relaxed`
load/store instead of CAS). Python reproduces them literally (plain `dict` +
non-atomic read-modify-write, GIL caveat noted in its `BUGS.md`).
