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
