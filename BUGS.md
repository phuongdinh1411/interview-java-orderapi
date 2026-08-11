# Bug Answers (Don't peek until after your attempt!)

## Bug 1: Serialization — Wrong @JsonProperty on items field

**File:** `CreateOrderRequest.java`
**Issue:** `@JsonProperty("order_items")` but clients send `"items"` in JSON body. Causes items to deserialize as null.
**Fix:** Change to `@JsonProperty("items")` or remove annotation entirely (field name matches).

## Bug 2: Serialization — DateTime as array

**File:** `application.properties` + `AppConfig.java`
**Issue:** `spring.jackson.serialization.write-dates-as-timestamps=true` causes LocalDateTime to serialize as `[2024,1,15,10,30,0]` instead of ISO string.
**Fix:** Set to `false` in application.properties, or register JavaTimeModule with proper config:
```java
@Bean
public ObjectMapper objectMapper() {
    return new ObjectMapper()
        .registerModule(new JavaTimeModule())
        .disable(SerializationFeature.WRITE_DATES_AS_TIMESTAMPS);
}
```

## Bug 3: Error Handling — Generic handler returns 200

**File:** `GlobalExceptionHandler.java`
**Issue:** `handleGenericException()` returns `ResponseEntity.ok(body)` — HTTP 200 for server errors.
**Fix:** Return `ResponseEntity.status(HttpStatus.INTERNAL_SERVER_ERROR).body(body)`

## Bug 4: Error Handling — Missing input validation

**File:** `OrderController.java`
**Issue:** No `@Valid` on `@RequestBody CreateOrderRequest request`. Combined with Bug 1 (items=null), causes NPE in service.
**Fix:** Add `@Valid`, add Jakarta validation annotations to DTO (`@NotNull`, `@NotEmpty`, `@Email`), and handle `MethodArgumentNotValidException` in GlobalExceptionHandler.

## Bug 5: Performance — O(n²) status counting

**File:** `OrderService.java` → `getAllOrders()`
**Issue:** For each order, streams through ALL orders to count same-status orders. O(n²) for no useful purpose.
**Fix:** Remove the `sameStatusCount` computation entirely (result is unused), or if needed, pre-compute a status→count map before the loop.

## Bug 6: Performance — Thread.sleep in enrichment loop

**File:** `OrderService.java` → `enrichOrderData()`
**Issue:** `Thread.sleep(50)` per item, called per order. 3 orders × ~2 items = 300ms+ added latency.
**Fix:** Remove the sleep. If real enrichment needed, batch it or make it async.

## Bug 7: Tests — Weak assertions

**Files:** `OrderControllerTest.java`, `OrderServiceTest.java`
**Issue:** `getAllOrders` tests only check list size (`.value(1)`), not actual content. Passes even if mapping is broken.
**Fix:** Assert actual field values: `jsonPath("$[0].id").value("ord-001")`, `assertEquals("test@example.com", results.get(0).getCustomerEmail())`

## Bug 8: Tests — Missing error path coverage

**Files:** Both test files
**Issue:** No test for POST with invalid/null body. Would have caught Bug 1 + Bug 4 earlier.
**Fix:** Add tests like:
```java
@Test
void createOrder_nullItems_returns400() throws Exception {
    mockMvc.perform(post("/api/orders")
            .contentType(MediaType.APPLICATION_JSON)
            .content("{\"customer_email\": \"a@b.com\"}"))
            .andExpect(status().isBadRequest());
}
```

---

## Bug 9: Idempotency — TOCTOU race condition

**File:** `IdempotencyFilter.java`
**Issue:** `containsKey()` check and `put()` are not atomic. Two concurrent requests with the same idempotency key can both pass the check and both get processed, defeating the purpose.
**Fix:** Use `putIfAbsent()` or `computeIfAbsent()` to make the check-and-store atomic:
```java
String existingResponse = processedKeys.putIfAbsent(idempotencyKey, PROCESSING_SENTINEL);
if (existingResponse != null) {
    // Already processed or in-flight — return cached response
}
```

## Bug 10: Rate Limiting — Global counter, not per-tenant

**File:** `RateLimitFilter.java`
**Issue:** Single `AtomicInteger` shared across all tenants. One heavy tenant exhausts the limit for everyone.
**Fix:** Use `ConcurrentHashMap<String, AtomicInteger>` keyed by tenant (extracted from auth token or request attribute). Each tenant gets independent counters.

## Bug 11: Rate Limiting — Race condition in window reset

**File:** `RateLimitFilter.java`
**Issue:** The window reset (`windowStart = now; requestCount.set(0)`) is not atomic. Between the two lines, other threads can increment the old counter, then it gets reset — requests are lost from the count, or a thread reads stale windowStart while another resets it.
**Fix:** Use `synchronized` block for the reset, or redesign with a sliding window (e.g., `ConcurrentHashMap<Long, AtomicInteger>` bucketed by second).

## Bug 12: Auth — Timing attack on token validation

**File:** `AuthFilter.java`
**Issue:** `VALID_TOKENS.get(token)` uses `HashMap.get` which internally calls `token.equals()` — short-circuits on first mismatch. Attacker can infer valid tokens character-by-character by measuring response time.
**Fix:** Use constant-time comparison (`MessageDigest.isEqual()`) or a cryptographic token scheme (JWT with signature verification).

## Bug 13: Auth — Missing DELETE authorization check

**File:** `AuthFilter.java`
**Issue:** Only POST is checked for role permissions. DELETE requests pass through with any valid token — a USER role can delete orders they shouldn't.
**Fix:** Add explicit authorization for DELETE (require ADMIN role):
```java
if ("DELETE".equalsIgnoreCase(httpRequest.getMethod()) && path.contains("/orders")) {
    if (!"ADMIN".equals(tokenInfo.role())) {
        // 403 Forbidden
    }
}
```

## Bug 14: Multi-tenancy — Data leak across tenants

**File:** `OrderService.java` → `getAllOrders()`
**Issue:** Calls `orderRepository.findAll()` which returns ALL orders across all tenants. Tenant A can see Tenant B's orders.
**Fix:** Pass tenant ID through (from request attribute set by AuthFilter) and use `orderRepository.findAllByTenantId(tenantId)`. The repository already has this method.

## Bug 15: Concurrency — Lost update on status change

**File:** `OrderService.java` → `updateOrderStatus()`
**Issue:** Read-then-write without any locking. Two concurrent requests both read PENDING, both write different statuses — last write wins silently.
**Fix:** Implement optimistic locking: check `order.getVersion()` before save, increment on write, throw if version mismatch:
```java
int currentVersion = order.getVersion();
order.setStatus(newStatus);
order.setVersion(currentVersion + 1);
order.setUpdatedAt(LocalDateTime.now());
// In repository.save: CAS on version or reject if stale
```

## Bug 16: Caching — Stale reads after create

**File:** `OrderService.java` → `createOrder()`
**Issue:** `ordersCache` is populated by `getAllOrders()` but never invalidated when `createOrder()` is called. New orders invisible for up to 30 seconds (CACHE_TTL_MS).
**Fix:** Invalidate cache on any mutation:
```java
public OrderResponse createOrder(CreateOrderRequest request) {
    // ... create logic ...
    ordersCache = null;  // invalidate
    return OrderResponse.fromOrder(saved);
}
```

## Bug 17: API Versioning — Breaking field renames without migration

**File:** `OrderControllerV2.java`
**Issue:** V2 renames `customerEmail` → `email` and `totalAmount` → `total`, and removes the `items` list entirely. Clients using shared code or pointed to V2 by mistake break silently.
**Fix:** Either:
- Keep V1 field names and add new ones alongside (non-breaking addition)
- Provide both V1 and V2 fields during deprecation period
- Document migration path and provide a `/api/v2/orders/{id}/items` sub-resource for removed data

---

## Bug 18: Streaming — SseEmitter timeout misconfigured

**File:** `AiCompletionController.java` → `streamCompletion()`
**Issue:** `new SseEmitter(0L)` — developers assume 0 means "no timeout" but on Tomcat it means "use server default" (30 seconds). Long-running generations get cut off mid-stream.
**Fix:** Use `new SseEmitter(-1L)` or `new SseEmitter(Long.MAX_VALUE)` for no timeout, or set a generous explicit value like `new SseEmitter(300_000L)`.

## Bug 19: Streaming — No emitter callbacks registered

**File:** `AiCompletionController.java` → `streamCompletion()`
**Issue:** No `onTimeout()`, `onError()`, or `onCompletion()` callbacks. When client disconnects, background thread keeps writing to dead emitter, gets IOException, but framework never reclaims the async context. Thread leak.
**Fix:**
```java
emitter.onTimeout(() -> emitter.complete());
emitter.onError(e -> emitter.completeWithError(e));
emitter.onCompletion(() -> { /* cleanup resources */ });
```

## Bug 20: Streaming — Thread pool too small

**File:** `AiCompletionController.java`
**Issue:** `Executors.newFixedThreadPool(2)` — only 2 concurrent streams possible. The 3rd request's task queues indefinitely. The HTTP thread returns the SseEmitter immediately, but nothing ever writes to it. Client sees open connection with no data.
**Fix:** Size the pool appropriately (e.g., `newCachedThreadPool()` with a max, or `newFixedThreadPool(Runtime.getRuntime().availableProcessors())`).

## Bug 21: Streaming — Error not propagated to client

**File:** `AiCompletionController.java` → `streamCompletion()` catch block
**Issue:** Catch block does `e.printStackTrace()` but never calls `emitter.completeWithError(e)`. Client never receives an error event — connection just hangs until timeout.
**Fix:** Call `emitter.completeWithError(e)` in the catch block, and/or send an error SSE event before completing.

## Bug 22: Streaming — Phantom billing (usage before completion)

**File:** `AiCompletionController.java` → `streamCompletion()`
**Issue:** `usageService.recordUsage()` is called BEFORE the streaming starts. If streaming fails (exception, client disconnect, timeout), tokens are still billed.
**Fix:** Record usage AFTER successful completion, inside the streaming thread after `emitter.complete()`:
```java
emitter.complete();
usageService.recordUsage(tenant, request.getModel(), actualTokensGenerated);
```

## Bug 23: Tool Calling — Cross-tenant session leakage

**File:** `AiCompletionService.java`
**Issue:** Sessions keyed by `conversationId` alone — no tenant prefix. If tenant "acme" uses conversationId "chat-1" and tenant "globex" also uses "chat-1", they share session state. Globex can read acme's tool context and inject responses.
**Fix:** Key sessions by `tenantId + ":" + conversationId` or use a composite key object. Also validate `session.tenantId` matches requesting tenant on retrieval.

## Bug 24: Tool Calling — No tool output size validation

**File:** `AiCompletionService.java` → `handleToolResult()`
**Issue:** Tool output directly appended to context without size limit. Client can submit gigabytes as tool output, causing OOM. Also enables prompt injection via tool results.
**Fix:** Validate `result.getOutput().length()` against a maximum (e.g., 100KB), reject oversized responses with 413.

## Bug 25: Tool Calling — Sessions never expire

**File:** `AiCompletionService.java`
**Issue:** `sessions` ConcurrentHashMap never evicts entries. After thousands of conversations, memory grows unbounded until OOM.
**Fix:** Add TTL-based eviction (schedule cleanup task) or use a bounded cache like `LinkedHashMap` with access-order eviction, or use `Caffeine`/`Guava` cache with expiry.

## Bug 26: Usage Metering — HashMap for concurrent access

**File:** `AiUsageService.java`
**Issue:** `tokenUsage` and `tenantSpend` are plain `HashMap` — not thread-safe. Concurrent HTTP requests cause lost updates, corrupted iteration, or `ConcurrentModificationException`.
**Fix:** Use `ConcurrentHashMap` or synchronize access.

## Bug 27: Usage Metering — Non-atomic read-modify-write

**File:** `AiUsageService.java` → `recordUsage()`
**Issue:** `getOrDefault()` then `put()` is not atomic. Two threads read same value, both add their tokens, last `put()` wins — one write lost. Under 10 concurrent requests, 30-50% of metered usage can be lost.
**Fix:** Use `ConcurrentHashMap.merge()`:
```java
tokenUsage.merge(tenantId, (long) tokens, Long::sum);
```

## Bug 28: Usage Metering — Floating-point for money

**File:** `AiUsageService.java`
**Issue:** `double` for cost tracking. `0.00003 * 750 = 0.022499999...` in IEEE 754. Over 100K requests, rounding errors accumulate to visible billing discrepancies.
**Fix:** Use `BigDecimal` for all monetary calculations, or track in integer micro-cents.

## Bug 29: Usage Metering — Mutable internal state exposed

**File:** `AiUsageService.java` → `getUsageByTenant()`
**Issue:** Returns direct reference to internal `HashMap`. Callers can `clear()`, `put()`, or `remove()` entries, corrupting billing state.
**Fix:** Return `Collections.unmodifiableMap(new HashMap<>(tokenUsage))` or a defensive copy.

## Bug 30: Usage Metering — canAfford() TOCTOU

**File:** `AiUsageService.java`
**Issue:** `canAfford()` checks remaining budget but doesn't reserve it. Between check and `recordUsage()`, another request can slip through. Both pass the check, both bill, overdrafting the budget.
**Fix:** Make check-and-deduct atomic — either synchronized or use `compareAndSet` pattern.

## Bug 31: Cost Rate Limiting — Non-atomic check-and-deduct

**File:** `AiCostRateLimitFilter.java`
**Issue:** `getOrDefault()` + compare + `put()` is three separate operations on ConcurrentHashMap. Ten concurrent requests all read the same `remaining` value, all pass the check, all deduct from stale value — last `put()` wins, losing 9 deductions.
**Fix:** Use `ConcurrentHashMap.compute()` for atomic read-check-update:
```java
AtomicBoolean allowed = new AtomicBoolean(false);
remainingBudgets.compute(tenantId, (key, current) -> {
    double bal = current != null ? current : DEFAULT_HOURLY_BUDGET;
    if (bal >= estimatedCost) {
        allowed.set(true);
        return bal - estimatedCost;
    }
    return bal;
});
```

## Bug 32: Cost Rate Limiting — Window reset race

**File:** `AiCostRateLimitFilter.java`
**Issue:** `clear()` on window reset races with concurrent `getOrDefault`/`put`. Thread A clears, Thread B reads `DEFAULT_BUDGET` (reset), Thread A then processes — free tokens for B because its deduction from the old window is gone.
**Fix:** Use epoch-based bucketing (key includes window ID) instead of clearing, or synchronize the reset.

## Bug 33: Cost Rate Limiting — No rollback on failure

**File:** `AiCostRateLimitFilter.java`
**Issue:** Budget deducted BEFORE `chain.doFilter()`. If downstream throws exception, budget is consumed but no value was delivered.
**Fix:** Wrap in try-catch; on failure, refund the deduction:
```java
try {
    chain.doFilter(request, response);
} catch (Exception e) {
    remainingBudgets.merge(tenantId, estimatedCost, Double::sum);
    throw e;
}
```

## Bug 34: Cost Rate Limiting — Floating-point cost math

**File:** `AiCostRateLimitFilter.java` → `estimateRequestCost()`
**Issue:** `750 * 0.00003` produces imprecise IEEE 754 result. Over thousands of requests, budget tracking diverges from reality. Small but compounds.
**Fix:** Use `BigDecimal` or integer arithmetic in micro-dollars.

---

## Bug 35: Inventory — HashMap not thread-safe

**File:** `InventoryService.java`
**Issue:** `stock` is a plain `HashMap`. Under concurrent flash-sale traffic, concurrent `put()` calls cause lost updates or `ConcurrentModificationException`. Internal resize + concurrent write can corrupt the bucket array.
**Fix:** Use `ConcurrentHashMap` instead of `HashMap`.

## Bug 36: Inventory — Non-atomic check-then-reserve (TOCTOU)

**File:** `OrderService.java` → `createOrder()` + `InventoryService.java`
**Issue:** `hasStock()` and `reserveStock()` are separate calls with no lock. 100 concurrent requests all call `hasStock("prod-flash-1", 1)` for an item with 5 units. All 100 see `available >= 1` as true. Then all 100 call `reserveStock()` — each reads 5, writes 4. Stock goes negative or stays at 4 (last-writer-wins). Massive oversell.
**Fix:** Make check-and-decrement atomic. Either:
```java
public synchronized boolean reserveStock(String productId, int quantity) {
    int available = stock.getOrDefault(productId, 0);
    if (available >= quantity) {
        stock.put(productId, available - quantity);
        return true;
    }
    return false;
}
```
Or use `ConcurrentHashMap.compute()`:
```java
AtomicBoolean success = new AtomicBoolean(false);
stock.compute(productId, (k, v) -> {
    int current = v != null ? v : 0;
    if (current >= quantity) {
        success.set(true);
        return current - quantity;
    }
    return current;
});
return success.get();
```
Remove the separate `hasStock()` call in `OrderService` — use only `reserveStock()` which does both check and deduct atomically.

## Bug 37: Inventory — Check-all-then-reserve-all pattern

**File:** `OrderService.java` → `createOrder()`
**Issue:** First loop checks stock for ALL items, second loop reserves. Between checking item 1 and reserving it, another thread can take that stock. Multi-item orders are especially vulnerable — the window between check and reserve grows with item count.
**Fix:** Reserve items one at a time in a single loop. If a later item fails, rollback earlier reservations:
```java
List<OrderItem> reserved = new ArrayList<>();
try {
    for (OrderItem item : items) {
        if (!inventoryService.reserveStock(item.getProductId(), item.getQuantity())) {
            throw new IllegalStateException("Insufficient stock: " + item.getProductId());
        }
        reserved.add(item);
    }
} catch (IllegalStateException e) {
    // Rollback already-reserved items
    for (OrderItem r : reserved) {
        inventoryService.releaseStock(r.getProductId(), r.getQuantity());
    }
    throw e;
}
```

## Bug 38: Duplicate Detection — HashMap not thread-safe

**File:** `DuplicateOrderDetector.java`
**Issue:** `recentOrders` is a plain `HashMap`. Concurrent flash-sale requests cause race conditions: `get()` and `put()` interleave, causing missed duplicates or `ConcurrentModificationException`.
**Fix:** Use `ConcurrentHashMap`.

## Bug 39: Duplicate Detection — TOCTOU race in check-then-record

**File:** `DuplicateOrderDetector.java` → `isDuplicate()`
**Issue:** `get()` followed by `put()` is not atomic. Two identical requests arrive simultaneously: both call `get(key)`, both get `null`, both call `put(key, now)`, both return `false`. The duplicate gets through.
**Fix:** Use `ConcurrentHashMap.compute()` or `putIfAbsent()` for atomic check-and-insert:
```java
public boolean isDuplicate(String customerEmail, String productId) {
    String key = customerEmail + ":" + productId;
    long now = System.currentTimeMillis();
    AtomicBoolean isDup = new AtomicBoolean(false);
    recentOrders.compute(key, (k, lastTime) -> {
        if (lastTime != null && (now - lastTime) < DEDUP_WINDOW_MS) {
            isDup.set(true);
            return lastTime; // keep original timestamp
        }
        return now;
    });
    return isDup.get();
}
```

---

## Bug 40: Distributed Cache — Stale reads (no read-your-own-writes)

**File:** `DistributedCacheService.java`
**Issue:** `put()` schedules a delayed write (500ms propagation via thread pool) but `get()` reads directly from `sharedStore`. A caller that does `put("order:123", data)` then immediately `get("order:123")` gets `Optional.empty()` because propagation hasn't completed. In multi-node deployments, this models write-behind caching where Node A's write hasn't reached the shared store that Node B reads from.
**Fix:** Either write-through (put directly to sharedStore synchronously), or maintain a local write-buffer that get() checks before the shared store:
```java
public void put(String key, Object value) {
    sharedStore.put(key, new CacheEntry(value, System.currentTimeMillis())); // synchronous
}
```

## Bug 41: Distributed Cache — Invalidation reordering

**File:** `DistributedCacheService.java`
**Issue:** Both `put()` and `invalidate()` use a FixedThreadPool(2) for delayed propagation. A sequence of `invalidate("X")` then `put("X", newValue)` can have the put's task complete BEFORE the invalidate's task (thread pool ordering is non-deterministic). Result: new value arrives in sharedStore, then the stale invalidate removes it. Cache is empty when it should contain the new value.
**Fix:** Use a single-threaded executor to preserve operation ordering:
```java
private final ExecutorService propagationExecutor = Executors.newSingleThreadExecutor();
```
Or apply operations synchronously and use versioning to reject stale invalidations.

## Bug 42: Distributed Lock — TTL shorter than critical section

**File:** `DistributedLockService.java`
**Issue:** `LOCK_TTL_MS = 2000` (2 seconds). The critical section it guards (stock check + reserve in `OrderService`, which under load with `enrichOrderData`'s 50ms/item sleep) can exceed 2 seconds. After TTL expires, the cleanup scheduler removes the lock. A second request acquires the now-free lock. Both requests are in the critical section simultaneously — oversell.
**Fix:** Either:
- Set TTL to well above worst-case operation time (e.g., 30s)
- Implement lock renewal (heartbeat extends TTL while holder is alive)
- Use a watchdog thread that auto-extends until explicitly released

## Bug 43: Distributed Lock — No fencing token

**File:** `DistributedLockService.java`
**Issue:** `acquireLock()` returns `boolean`, not a monotonically-increasing fencing token. When caller A's lock expires (Bug 42) and caller B acquires the lock, caller A has no way to detect its lock was revoked. A's subsequent write to the repository overwrites B's valid write (lost update). This is the exact scenario Martin Kleppmann described in his Redlock criticism.
**Fix:** Return a fencing token (monotonic counter) from `acquireLock()`. The storage layer must reject writes with a token older than the last accepted one:
```java
private final AtomicLong fenceCounter = new AtomicLong(0);

public long acquireLock(String resourceKey) { // returns 0 on failure, token on success
    long token = fenceCounter.incrementAndGet();
    LockEntry entry = new LockEntry(Thread.currentThread().getName(), System.currentTimeMillis(), LOCK_TTL_MS, token);
    if (locks.putIfAbsent(resourceKey, entry) == null) {
        return token;
    }
    return 0;
}
```

## Bug 44: Event Bus — Silent event drop (at-most-once)

**File:** `EventBusService.java` → `publish()`
**Issue:** `eventQueue.offer(event)` returns `false` when the bounded queue (capacity 10) is full. Return value is ignored — no logging, no dead-letter queue, no exception. Under flash-sale burst (20 orders/second), events 11+ are silently lost. Any downstream processing (analytics, notifications, inventory sync) never happens for dropped events.
**Fix:** Either:
- Use `put()` (blocks until space available — backpressure)
- Check `offer()` return and throw/log/dead-letter on failure
- Use unbounded queue with backpressure upstream
```java
public void publish(OrderEvent event) {
    if (!eventQueue.offer(event)) {
        throw new IllegalStateException("Event queue full, rejecting: " + event.getEventId());
    }
}
```

## Bug 45: Event Bus — Ordering violation across consumers

**File:** `EventBusService.java` → `dispatchLoop()`
**Issue:** Dispatcher reads events from queue (FIFO) but submits them to `consumerPool` (3 threads). Two events for the same order — e.g., ORDER_CREATED then ORDER_CANCELLED — can execute in reverse order if thread scheduling puts the second event's task on an idle thread while the first is still waiting for a thread. Net effect: stock released (cancel) then reserved (create) — phantom reservation.
**Fix:** Partition by key — ensure all events for the same orderId go to the same thread:
```java
int partition = Math.abs(event.getOrderId().hashCode()) % consumerPool.size();
// Submit to partition-specific single-threaded executor
```
Or use a per-key sequential executor (like Kafka's partition-by-key guarantee).

## Bug 46: Event Bus — No consumer-side deduplication

**File:** `EventBusService.java` → `dispatchLoop()` catch block
**Issue:** On handler exception, the event is re-queued via `eventQueue.offer(event)`. But handlers have no idempotency check — no "have I already processed eventId X?" set. A transient failure causes retry, handler processes the same inventory adjustment twice (double-deduct or double-credit).
**Fix:** Maintain a processed-event-ID set in consumers:
```java
private final Set<String> processedEvents = ConcurrentHashMap.newKeySet();

void handleEvent(OrderEvent event) {
    if (!processedEvents.add(event.getEventId())) {
        return; // already processed
    }
    // ... process event ...
}
```

## Bug 47: Leader Election — Split-brain dual leader

**File:** `LeaderElectionService.java`
**Issue:** `isLeader()` returns a **local** `volatile boolean`. The heartbeat loop self-elects when it detects timeout (`currentTime - lastHeartbeatMs > ELECTION_TIMEOUT_MS`). But the OLD leader's boolean is never revoked by an external signal — only its own heartbeat loop sets it. If the scheduler thread is delayed (GC pause, thread starvation), the old leader still returns `isLeader() == true` while the new leader has already self-elected. Both nodes execute leader-only operations simultaneously (e.g., enrichment runs twice, or both trigger batch jobs).
**Fix:** Leadership must be verified against shared state on every `isLeader()` call, not cached locally. In real systems: check ZooKeeper ephemeral node ownership, or verify lease hasn't been revoked:
```java
public boolean isLeader() {
    // Must verify against shared state, not local flag
    return localNodeId.equals(sharedLeaderStore.get("leader"));
}
```

## Bug 48: Distributed Counter — Stale snapshot reads

**File:** `DistributedCounterService.java`
**Issue:** `getCount()` returns `localSnapshot` which is refreshed every 5 seconds by summing shards. Between refreshes, the returned value is stale. Under high write throughput (flash sale), the count can be off by hundreds. A caller checking "how many orders have been placed?" gets a significantly outdated answer. This is how real distributed counters (DynamoDB, Cassandra) work, but the staleness is a bug if strong consistency is expected.
**Fix:** For accurate count, sum shards on demand (trades latency for accuracy):
```java
public long getCount() {
    long sum = 0;
    for (AtomicLong shard : shards) {
        sum += shard.get();
    }
    return sum;
}
```
Or document and accept eventual consistency with bounded staleness guarantee.

## Bug 49: Distributed Cache — Thundering herd (cache stampede)

**File:** `DistributedCacheService.java` → `get()`
**Issue:** When a cache entry expires (TTL check returns empty), ALL concurrent callers see the miss simultaneously. Each independently goes to the backend to repopulate. With N nodes and M threads per node, a popular key's expiry causes N×M simultaneous backend hits. No singleflight/mutex to ensure only one thread repopulates.
**Fix:** Use a lock-per-key to ensure single repopulation (singleflight pattern):
```java
private final ConcurrentHashMap<String, Object> repopLocks = new ConcurrentHashMap<>();

public Optional<Object> getOrCompute(String key, Supplier<Object> loader) {
    Optional<Object> cached = get(key);
    if (cached.isPresent()) return cached;
    
    Object lock = repopLocks.computeIfAbsent(key, k -> new Object());
    synchronized (lock) {
        cached = get(key); // double-check after acquiring lock
        if (cached.isPresent()) return cached;
        Object value = loader.get();
        put(key, value);
        return Optional.of(value);
    }
}
```
