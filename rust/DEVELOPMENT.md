# Building (and Breaking) an Order API — Rust / axum

A guided walkthrough. We build an in-memory Order Management API from nothing,
and at each layer we plant the bug that layer is famous for — then, later, we go
back through all 49 and fix them one at a time. Read it top to bottom like a
blog: each stop has a short "why this layer" intro, the **buggy** code as it
ships in this repo, and the **fix** you'd write in a code review.

> **These 49 bugs are intentional.** This document *shows* them and *narrates*
> the fix in prose — it does **not** patch the source. The tree stays broken so
> you can hunt it yourself. Answer key: [`BUGS.md`](./BUGS.md). Exercise framing:
> [`README.md`](./README.md). Don't sweep-fix the planted bugs in the tree.

Same 49 bug numbers/titles in the [Java](../java/DEVELOPMENT.md) and
[Python](../python/DEVELOPMENT.md) ports — only files and idioms differ. Rust's
ownership + `Send + Sync` rules make the literal Java data races *uncompilable*,
so a handful of bugs shift form: they're preserved as the equivalent logic
defect and called out inline where they appear (search for "form shift").

**Stack:** axum 0.7 + tokio, in-memory (no DB). Run `cargo run` (:8080), test
`cargo test`. Lib+bin split: `src/lib.rs` builds the router, `src/main.rs`
serves it; shared `AppState` lives in `src/state.rs`. axum applies layers
**bottom-up**, so `build_router` registers middleware in *reverse* of runtime
order.

We walk the request path: model → repository → DTO → config → service →
handler → error fallback → middleware chain → versioning → AI cluster →
distributed cluster → tests. That order matters — each bug tends to depend on the
layer before it.

---

## Part 1 — Build it, break it

### Stop 1 — The domain model (no bugs yet)

Start honest. `src/models.rs`: `Order`, `OrderItem`, `OrderStatus` (enum
`Pending/Confirmed/Shipped/Delivered/Cancelled`). An `Order` carries `id`,
`tenant_id`, `customer_email`, `Vec<OrderItem>`, `status`, `total_amount()`,
`version`, `created_at`, `updated_at`.

One thing to notice: `version`. Nothing reads it yet. It's here so that later,
when we write the lost-update bug, there's a field sitting right there that the
code *should* check and doesn't. Foreshadowing.

```rust
pub struct Order {
    pub id: String,
    pub tenant_id: String,
    pub customer_email: String,
    pub items: Vec<OrderItem>,
    pub status: OrderStatus,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub version: i64,          // read by nobody — yet
}
```

No bugs in the model. This is the one place everything is correct.

### Stop 2 — The repository, and a trap

`src/repository.rs` is a `Mutex<HashMap<String, Order>>` seeded in `new()` with
three orders:

- `ord-001` alice@example.com, prod-1×2@29.99 + prod-2×3@12.50, CONFIRMED, `acme`
- `ord-002` bob@example.com, prod-3×1@89.99 + prod-4×1@45.00, SHIPPED, `globex`
- `ord-003` carol@example.com, prod-1×1@29.99, PENDING, `acme`

(`AppState` in `src/state.rs` wires the repo — and every service, middleware
state, and distributed sim — into one `Clone`-able struct behind `Arc`s.)

Here's the subtle part. We expose **two** finders:

```rust
pub fn find_all(&self) -> Vec<Order> {
    self.orders.lock().unwrap().values().cloned().collect()
}

/// Exists but unused — BUG 14 uses find_all instead.
#[allow(dead_code)]
pub fn find_all_by_tenant_id(&self, tenant_id: &str) -> Vec<Order> {
    self.orders
        .lock()
        .unwrap()
        .values()
        .filter(|o| o.tenant_id == tenant_id)
        .cloned()
        .collect()
}
```

`find_all_by_tenant_id` is *correct* and *unused*. That's the trap for Bug 14 —
the leak isn't in the repository, it's in the service reaching for `find_all()`
instead. We plant the loaded gun here; the trigger comes at Stop 5.

### Stop 3 — The request DTO: three bugs in one small file

`src/dtos.rs`. This is the first thing a client touches, so it's the first place
to break the contract.

**Bug 1 — the field that silently vanishes.** The API doc says POST `items`. The
struct says otherwise:

```rust
#[derive(Debug, Deserialize)]
pub struct CreateOrderRequest {
    pub customer_email: String,
    // BUG 1: wrong wire name. serde will only fill this from JSON key
    // "order_items"; a body with "items" leaves it empty (default).
    #[serde(rename = "order_items", default)]
    pub items: Vec<OrderItemRequest>,
}
```

A client POSTs `{"items":[...]}`. serde looks for `order_items`, finds nothing,
and `default` leaves `items` an empty `Vec`. The order is created with **zero
items** and `total_amount()` sums to `0.0`. No error — the data just evaporates.
This is the repo's signature "looks fine, isn't" bug.

**Fix:**

```rust
#[serde(rename = "items")]   // or drop the rename entirely
pub items: Vec<OrderItemRequest>,
```

**Bug 2 — dates as an int array.** A custom serializer replaces RFC3339 with a
6-element array on every timestamp field:

```rust
/// BUG 2: emits [year, month, day, hour, minute, second] instead of ISO string.
fn dt_as_array<S>(dt: &NaiveDateTime, s: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    use serde::ser::SerializeSeq;
    let mut seq = s.serialize_seq(Some(6))?;
    seq.serialize_element(&dt.year())?;
    seq.serialize_element(&dt.month())?;
    seq.serialize_element(&dt.day())?;
    seq.serialize_element(&dt.hour())?;
    seq.serialize_element(&dt.minute())?;
    seq.serialize_element(&dt.second())?;
    seq.end()
}

#[derive(Debug, Serialize)]
pub struct OrderResponse {
    // ...
    #[serde(serialize_with = "dt_as_array")]
    pub created_at: NaiveDateTime,
    #[serde(serialize_with = "dt_as_array")]
    pub updated_at: NaiveDateTime,
}
```

`created_at` ships as `[2024,1,15,10,30,0]` instead of an ISO-8601 string —
every client parsing it as a string breaks. This is the Rust analog of Jackson's
`write-dates-as-timestamps=true`; it's disguised as an ordinary helper, which is
why `README.md` and `CLAUDE.md` both flag it — so nobody "tidies" it away
thinking it's real. (The companion in `src/config.rs`, Stop 4, is the other half
of the same story.)

**Fix:** drop `dt_as_array` and let chrono serialize RFC3339:

```rust
pub created_at: NaiveDateTime,   // serde+chrono emits an ISO-8601 string
```

**Bug 4 (DTO half) — no validation.** The request structs carry no constraints
at all — no non-empty check, no `quantity > 0`, no email shape:

```rust
#[derive(Debug, Deserialize)]
pub struct OrderItemRequest {
    pub product_id: String,
    pub product_name: String,
    pub quantity: i32,     // negative accepted
    pub unit_price: f64,
}
```

Empty items, negative quantity, blank email all deserialize happily. This is
only half the bug — the handler at Stop 6 adds no validation either. **Fix:**
validate before building the order (non-empty items, `quantity > 0`, an email
shape) — e.g. a `validate()` on the DTO or a `validator`-derived guard, wired at
Stop 6.

**Bug 17 (struct half) — the breaking v2 shape.** Also here: `OrderResponseV2`,
which renames and drops fields with no migration path:

```rust
/// BUG 17: v2 breaks the contract — renames customer_email->email,
/// total_amount->total, replaces items with a count, drops updated_at.
#[derive(Debug, Serialize)]
pub struct OrderResponseV2 {
    pub id: String,
    pub email: String,        // was customer_email
    pub status: OrderStatus,
    pub total: f64,           // was total_amount
    pub item_count: usize,    // items list dropped entirely
    #[serde(serialize_with = "dt_as_array")]
    pub created_at: NaiveDateTime,
    // updated_at dropped
}
```

The mapping is wired in Stop 9; **fix** discussed there.

### Stop 4 — Config: the cost table and the serializer's companion

`src/config.rs`. Tokens (`token-<role>-<tenant>`), public paths, the AI
model-cost table, and tenant budgets. It's mostly honest, but it hosts the
money-as-float seeds that Bugs 28/34 lean on:

```rust
/// AI model cost in $/token. BUG 28/34: money as f64.
pub fn model_costs() -> HashMap<String, f64> {
    let mut m = HashMap::new();
    m.insert("gpt-4".to_string(), 0.00003);
    // ...
    m
}
```

No standalone bug number here — it's the substrate the metering bugs corrupt.
Left as-is, README-flagged, so it survives "cleanup".

### Stop 5 — The service layer, where the bugs cluster

`src/services/order.rs` is the heaviest stop. Six bugs. Take them in the order
the code executes.

**Bug 14 — the tenant leak fires.** Remember the unused scoped finder from
Stop 2? Here's the caller picking wrong:

```rust
pub async fn get_all_orders(&self, st: &AppState) -> Vec<OrderResponse> {
    // ... cache check ...
    // BUG 14: all tenants, not scoped.
    let all = st.repository.find_all();
    // ...
}
```

acme calls `GET /api/orders` and sees globex's orders. **Fix:** thread the
authenticated tenant through and call `find_all_by_tenant_id(tenant)`.

**Bug 5 — O(n²) for a number nobody uses.** Right inside that same list build:

```rust
for order in &all {
    // BUG 5: unused O(n) scan per order -> O(n^2), result discarded.
    let _same_status_count = all.iter().filter(|o| o.status == order.status).count();
    // ...
    responses.push(OrderResponse::from_order(order));
}
```

For every order we scan every order — then throw the count away. **Fix:** delete
it, or if it were real, count once into a `status → count` map.

**Bug 6 — 50ms of sleep per item.** The "enrichment" helper:

```rust
/// BUG 6: blocking-style 50ms sleep per item on the request path.
async fn enrich_order_data(order: &Order) {
    for _ in &order.items {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
```

And it's called guarded by leadership:

```rust
// BUG 47 + BUG 6: leader is always true, so enrichment (50ms/item)
// runs on every request path.
if st.leader.is_leader() {
    Self::enrich_order_data(order).await;
}
```

That guard looks like it limits the damage — except Bug 47 makes *every* node a
leader, so it always runs. A 3-order list eats ~300ms for nothing. **Fix:**
remove the sleep; if enrichment is real, batch it off the request path.

**Bug 16 — the cache that never clears.** The service keeps its own list cache
(`Mutex<Option<ListCache>>`, 30s TTL). `create_order` invalidates the
*distributed* cache but never touches the local one:

```rust
st.counter.increment();
// BUG 16: invalidates the distributed cache key, but never clears the
// in-process list cache above, so getAllOrders stays stale up to 30s.
st.cache.invalidate("orders:all".to_string());
```

New orders stay invisible for up to 30s. **Fix:** clear the in-process cache
(`*self.cache.lock().unwrap() = None;`) on every mutation.

**Bug 15 — lost update.** `update_order_status` is read-modify-write with no
guard:

```rust
/// BUG 15: read-modify-write, no lock, no version check -> lost update.
pub fn update_order_status(&self, st: &AppState, id: &str, new_status: OrderStatus)
    -> Result<OrderResponse, OrderError>
{
    let mut order = st.repository.find_by_id(id)
        .ok_or_else(|| OrderError::NotFound(format!("Order not found: {}", id)))?;
    order.status = new_status;                 // version never checked or bumped
    order.updated_at = chrono::Utc::now().naive_utc();
    st.repository.save(order.clone());
    Ok(OrderResponse::from_order(&order))
}
```

Remember `version` from Stop 1? Never read. Two concurrent updates: last write
wins, the other vanishes silently. **Fix:** check-and-bump `version` (optimistic
lock) and reject stale writes, or take a per-order lock spanning read-to-save.

**Bug 37 — check-all-then-reserve.** Ordering does inventory in two passes:

```rust
// BUG 37: check-all-then-reserve-all, reserve return ignored.
for item in &items {
    if !st.inventory.has_stock(&item.product_id, item.quantity) {
        return Err(OrderError::Conflict(format!(
            "Insufficient stock for product: {}", item.product_id)));
    }
}
for item in &items {
    let _ = st.inventory.reserve_stock(&item.product_id, item.quantity);
}
```

The gap between the two loops is the race, and `reserve_stock`'s `bool` return is
thrown away (`let _ =`) — a reservation can go negative mid-way and the order
still commits. **Fix:** reserve one item at a time in a single loop, honor the
return, roll back earlier reservations on failure.

#### Stop 5b — Inventory: the flash-sale oversell *(form shift)*

`src/services/inventory.rs`. Seed: prod-1=100, prod-2=50, prod-3=10, prod-4=25,
prod-flash-1=5.

**Bug 35 (form shift).** In Java this bug was a plain `HashMap` shared across
threads. Rust won't compile that, so it's reproduced as a `Mutex<HashMap>` whose
lock is *released between check and act* — each access is atomic, the operation
as a whole is not:

```rust
pub struct InventoryService {
    stock: Mutex<HashMap<String, i32>>,   // guarded, but see has_stock/reserve_stock
}
```

**Bug 36 — TOCTOU across two lock scopes.** Check and reserve each take the lock
separately:

```rust
/// BUG 36 (part 1): read-only check, releases the lock before reserve runs.
pub fn has_stock(&self, product_id: &str, quantity: i32) -> bool {
    let stock = self.stock.lock().unwrap();
    *stock.get(product_id).unwrap_or(&0) >= quantity
}   // <-- lock dropped here

/// BUG 36 (part 2): decrement in a separate lock scope; no re-check.
pub fn reserve_stock(&self, product_id: &str, quantity: i32) -> bool {
    let mut stock = self.stock.lock().unwrap();
    let current = *stock.get(product_id).unwrap_or(&0);
    stock.insert(product_id.to_string(), current - quantity);
    current >= quantity
}
```

100 concurrent orders each call `has_stock` (all see 5), then all
`reserve_stock` → you sell 100 of 5, stock goes deeply negative. **Fix:** one
lock spanning check-and-decrement (`compute`-style), and drop the separate
`has_stock`.

#### Stop 5c — Duplicate detector: same shape, different map *(form shift)*

`src/services/duplicate_detector.rs`. 5s window.

**Bug 38 (form shift).** Same story as 35 — a `Mutex<HashMap>` locked too briefly
to make the operation atomic, not the literal unsynchronized map.

**Bug 39 — check-then-record, non-atomic:**

```rust
/// BUG 39: check and record are two separate lock scopes (TOCTOU).
pub fn is_duplicate(&self, email: &str, product_id: &str) -> bool {
    let key = format!("{}:{}", email, product_id);

    // --- scope 1: check ---
    let recent = {
        let seen = self.seen.lock().unwrap();
        matches!(seen.get(&key), Some(t) if t.elapsed() < DEDUP_WINDOW)
    };
    if recent {
        return true;
    }

    // gap here: another thread can pass the same check before we record

    // --- scope 2: record ---
    self.seen.lock().unwrap().insert(key, Instant::now());
    false
}
```

Two identical requests both read "not seen", both insert, both return `false` —
the duplicate sails through. **Fix:** one lock scope for check-and-record (hold
the guard across both, or use the entry API atomically).

### Stop 6 — The handler closes the validation gap (by not closing it)

`src/handlers/orders.rs` maps the routes. The bug here is an omission — the
second half of Bug 4:

```rust
pub async fn create_order(
    State(st): State<AppState>,
    Json(req): Json<CreateOrderRequest>,
) -> Response {
    // BUG 4: no validation performed on req.
    match st.order_service.create_order(&st, req).await {
        Ok(r) => (StatusCode::CREATED, Json(r)).into_response(),
        Err(e) => map_err(e),
    }
}
```

serde deserializes and we go straight to the service — nothing rejects an empty
items list, a negative quantity, or a blank email. Combined with Bug 1, an empty
items list reaches the service every time. **Fix:** validate `req` before
building the order and return 400 on failure.

### Stop 7 — The error fallback that lies about failure

`src/lib.rs` holds the router's `fallback`.

**Bug 3.** An unmatched route returns **200** with an error body:

```rust
/// BUG 3: unmatched routes return 200 with an error body (should be 404). This
/// mirrors the Java global handler that wrapped everything as HTTP 200.
async fn not_found() -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(json!({"error": "Not Found", "message": "No route matched"})),
    )
}
```

A missing route comes back as `200 OK`. Every client's error handling is blind.
**Fix:** return `StatusCode::NOT_FOUND` (and map real errors to 4xx/5xx).

### Stop 8 — The middleware chain

`src/middleware/`. axum applies layers **bottom-up**, so `build_router`
registers them in reverse (AiCost first, RateLimit last) to get runtime order
**RateLimit(1) → Auth(2) → Idempotency(3) → AiCost(4)**:

```rust
// src/lib.rs — registered in reverse of runtime order.
.layer(from_fn_with_state(state.clone(), mw::ai_cost::ai_cost))      // runs 4th
.layer(from_fn_with_state(state.clone(), mw::idempotency::idempotency)) // 3rd
.layer(from_fn_with_state(state.clone(), mw::auth::auth))            // 2nd
.layer(from_fn_with_state(state.clone(), mw::rate_limit::rate_limit)) // 1st
```

**Bug 10 — global rate limit.** `rate_limit` counts everyone in one atomic
bucket (100 / 60s):

```rust
pub struct RateLimitState {
    count: AtomicI64,          // BUG 10: one global counter, no per-tenant key
    window_start: AtomicI64,
}
// ...
let current = rl.count.fetch_add(1, Ordering::Relaxed) + 1;
```

One noisy tenant starves the rest. **Fix:** key the limiter by tenant
(`Mutex<HashMap<tenant, count>>` or a per-tenant atomic).

**Bug 11 — the window reset race *(form shift)*.** Java had two non-atomic reset
lines; Rust reproduces the same interleave with `load` + `store` under
`Ordering::Relaxed` instead of a CAS:

```rust
// BUG 11: non-atomic window reset (load, compare, two separate stores).
if now - rl.window_start.load(Ordering::Relaxed) > WINDOW_MS {
    rl.window_start.store(now, Ordering::Relaxed);
    rl.count.store(0, Ordering::Relaxed);
}
```

Concurrent threads interleave between the load and the stores and lose counts (or
double-reset). **Fix:** `compare_exchange` on `window_start` so exactly one
thread resets, or guard the whole window under a mutex.

**Bug 12 — timing side channel.** `auth` compares tokens with a map lookup:

```rust
// BUG 12: non-constant-time lookup + compare.
let tokens = valid_tokens();
let info = match tokens.get(&token) {
    Some(i) => i.clone(),
    None => return unauthorized("Invalid token"),
};
```

`HashMap::get` + `String` equality short-circuits on the first differing byte —
measurable, so tokens can be probed byte by byte. **Fix:** constant-time
comparison (e.g. `subtle`/`ring::constant_time`) or real JWT verification.

**Bug 13 — DELETE has no authz.** Only POST is role-checked:

```rust
// BUG 13: only POST is authorized; DELETE falls through unchecked.
if method == Method::POST && path.contains("/orders") {
    if info.role != "admin" && info.role != "user" {
        return (StatusCode::FORBIDDEN, /* ... */).into_response();
    }
}
```

A `token-user-globex` can `DELETE` acme's `ord-003`. Verified. **Fix:** require
admin (and tenant scope) for DELETE too.

**Bug 9 — idempotency TOCTOU.** `idempotency` checks then stores in two separate
lock scopes:

```rust
// BUG 9: contains check and insert are separate lock scopes (TOCTOU), and
// `key` has no tenant prefix (cross-tenant replay).
let already = st.idempotency.processed.lock().unwrap().contains_key(&key);
if already {
    return (StatusCode::OK, /* replayed */).into_response();
}
let resp = next.run(req).await;
st.idempotency.processed.lock().unwrap().insert(key, ());
```

Two same-key requests both pass the `contains_key` before either `insert`s. The
key is also not tenant-scoped (cross-tenant replay). **Fix:** a single locked
check-and-insert (hold the guard, or use the entry API); prefix the key with
tenant.

### Stop 9 — Versioning: the breaking v2

`src/handlers/versioning.rs`.

**Bug 17.** v2 maps `Order` into the breaking `OrderResponseV2` from Stop 3 (and,
like v1, uses `find_all()` — a public unauthenticated surface for the Bug 14
leak):

```rust
pub async fn v2_orders(State(st): State<AppState>) -> Response {
    let all = st.repository.find_all();
    let out: Vec<OrderResponseV2> = all.iter().map(OrderResponseV2::from_order).collect();
    Json(out).into_response()
}
```

Renamed/dropped fields break every shared client with no migration path.
**Fix:** additive versioning — keep the v1 field names, add new ones alongside,
document the migration.

### Stop 10 — The AI cluster (Bugs 18–34)

`src/ai/`, `src/handlers/ai.rs`, `src/middleware/ai_cost.rs`. This whole cluster
exists to host its bug category: SSE streaming, tool sessions, usage metering,
and the 4th middleware.

**SSE streaming — `src/handlers/ai.rs` `completions_stream` (Bugs 18–22).**

```rust
// BUG 20: process-wide fixed budget of 2 concurrent streams.
static STREAM_SLOTS: AtomicI64 = AtomicI64::new(2);

pub async fn completions_stream(/* ... */) -> Response {
    // BUG 20: acquire from a fixed pool of 2; if none free, reject.
    let prev = STREAM_SLOTS.fetch_sub(1, Ordering::Relaxed);
    if prev <= 0 { STREAM_SLOTS.fetch_add(1, Ordering::Relaxed); /* 503 */ }

    let chunks = st.completion.generate_chunks(&cr);
    let total_tokens: i64 = chunks.iter().map(|c| (c.len() / 4) as i64).sum();

    // BUG 22: usage billed up front, before a single chunk is streamed.
    st.usage.record_usage(&tenant_id, &model, total_tokens);

    let events = chunks.into_iter().map(|c| {
        // BUG 21: any per-chunk error is turned into Ok(...); no error channel.
        Ok::<Event, std::convert::Infallible>(Event::default().data(c))
    });

    // BUG 18: no timeout wrapper; BUG 19: no disconnect hook.
    let s = Box::pin(stream::iter(events.collect::<Vec<_>>()).then(|e| async move {
        tokio::time::sleep(Duration::from_millis(40)).await;   // unbounded
        e
    }));

    // Restores on handler return, not stream drop — leaks under disconnect.
    STREAM_SLOTS.fetch_add(1, Ordering::Relaxed);
    Sse::new(s).into_response()
}
```

- **Bug 18** — no timeout on the stream; a stuck generation streams forever.
  **Fix:** wrap the stream in a timeout.
- **Bug 19** — no client-disconnect hook: the generator keeps producing chunks
  after the client leaves, and the slot restore above (fired on handler *return*,
  not stream *drop*) never runs deterministically → slot leak. **Fix:** tie
  generation lifetime to the connection; release the slot on drop (RAII guard).
- **Bug 20** — a process-wide budget of 2 throttles *every* tenant; the 3rd
  concurrent stream gets a 503. **Fix:** size the budget properly and release on
  completion/drop.
- **Bug 21** — the item error type is `Infallible`, so a mid-stream failure just
  ends the stream with no error event; the client can't tell success from
  failure. **Fix:** emit an explicit error event on failure.
- **Bug 22** — `record_usage` runs *before* the first chunk, so an aborted stream
  still bills full tokens. **Fix:** meter actual streamed tokens on completion.

**Tool sessions — `src/ai/completion.rs` (Bugs 23–25).**

```rust
pub struct AiCompletionService {
    sessions: Mutex<HashMap<String, ToolCallSession>>,
}

// on tool-call request:
// BUG 25: inserted, never expired.
self.sessions.lock().unwrap().insert(conversation_id, ToolCallSession { /* ... */ });

pub fn handle_tool_result(&self, result: &ToolCallResult, _tenant_id: &str)
    -> Result<CompletionResponse, String>
{
    let mut sessions = self.sessions.lock().unwrap();
    // BUG 23: lookup by conversation_id only, no tenant scoping.
    let session = sessions.get_mut(&result.conversation_id)
        .ok_or_else(|| format!("No active session for conversation: {}", result.conversation_id))?;
    // BUG 24: unbounded append of tool output.
    session.context_history.push(format!("tool_result: {}", result.output));
    // ...
}
```

- **Bug 23** — keyed by `conversation_id` alone (and `_tenant_id` is ignored), so
  globex can resume acme's session. **Fix:** key by `(tenant_id,
  conversation_id)`, validate on retrieval.
- **Bug 24** — tool output appended with no size cap → unbounded growth + prompt
  injection surface. **Fix:** cap the length, reject oversize.
- **Bug 25** — sessions inserted, never evicted → unbounded map growth. **Fix:**
  TTL/LRU eviction.

**Usage metering — `src/ai/usage.rs` (Bugs 26–30; 26 form shift).**

```rust
pub struct AiUsageService {
    token_usage: Mutex<HashMap<String, i64>>,
    tenant_spend: Mutex<HashMap<String, f64>>,   // BUG 28: money as f64
    // ...
}

/// BUG 27: non-atomic read-modify-write on both maps.
pub fn record_usage(&self, tenant_id: &str, model: &str, tokens: i64) {
    {
        let mut usage = self.token_usage.lock().unwrap();
        let current = *usage.get(tenant_id).unwrap_or(&0);
        usage.insert(tenant_id.to_string(), current + tokens);   // get-then-set
    }
    let cost = tokens as f64 * self.model_cost(model);           // BUG 28
    {
        let mut spend = self.tenant_spend.lock().unwrap();
        let current = *spend.get(tenant_id).unwrap_or(&0.0);
        spend.insert(tenant_id.to_string(), current + cost);
    }
}

/// BUG 30: check-only; no reservation, races record_usage.
pub fn can_afford(&self, tenant_id: &str, model: &str, estimated_tokens: i64) -> bool {
    let cost = estimated_tokens as f64 * self.model_cost(model);
    self.remaining_budget(tenant_id) >= cost
}

/// BUG 29: returns a live copy of the internal map, unscoped.
pub fn usage_by_tenant(&self) -> HashMap<String, i64> {
    self.token_usage.lock().unwrap().clone()
}
```

- **Bug 26 (form shift)** — Java shared an unsynchronized `HashMap`. Rust holds
  the lock only around each single map op, so the two-map `record_usage` isn't
  atomic *as a whole* (a reader can see tokens updated but spend not yet).
  **Fix:** one lock (one struct behind one lock) for the whole record.
- **Bug 27** — `get` then `insert` in separate steps on both maps → lost updates
  under load. **Fix:** atomic accumulation (hold the lock across
  read-modify-write, or use the entry API).
- **Bug 28** — `f64` money drifts (IEEE-754). **Fix:** integer minor units or a
  decimal type.
- **Bug 29** — `/api/ai/usage` (handler at `src/handlers/ai.rs`) returns every
  tenant's token counts + spend verbatim. **Fix:** scope to the caller's tenant;
  shape the DTO.
- **Bug 30** — `can_afford` checks but doesn't reserve; two requests both pass
  before either records. **Fix:** reserve-and-commit atomically.

**AI cost middleware — `src/middleware/ai_cost.rs` (Bugs 31–34; 32 form shift),
the 4th layer.**

```rust
const DEFAULT_HOURLY_BUDGET: f64 = 10.0;
const ESTIMATED_TOKENS: f64 = 750.0;
const GPT4_COST_PER_TOKEN: f64 = 0.00003;

// BUG 32: window reset clears the whole map, racing concurrent access.
if now - acs.window_start.load(Ordering::Relaxed) > WINDOW_MS {
    acs.window_start.store(now, Ordering::Relaxed);
    acs.remaining.lock().unwrap().clear();
}

// BUG 34: f64 cost math.
let estimated_cost = ESTIMATED_TOKENS * GPT4_COST_PER_TOKEN;

// BUG 31: get-then-put in separate steps (non-atomic).
let remaining = *acs.remaining.lock().unwrap()
    .get(&tenant_id).unwrap_or(&DEFAULT_HOURLY_BUDGET);
if remaining < estimated_cost { /* 429 */ }

// BUG 33: deduct before downstream; no rollback on downstream failure.
acs.remaining.lock().unwrap().insert(tenant_id, remaining - estimated_cost);
next.run(req).await
```

- **Bug 31** — get/check/put across separate lock scopes; concurrent requests
  deduct from the same stale balance. **Fix:** a single locked
  check-and-deduct.
- **Bug 32 (form shift)** — Java `clear()` on reset; Rust does `load`/`store` on
  the window atomic then `.clear()`s the map, racing concurrent readers/writers →
  free tokens. **Fix:** CAS the window and reset atomically (epoch-bucketed keys).
- **Bug 33** — deducted *before* `next.run(req)`; a downstream error still burns
  budget with no refund. **Fix:** deduct on success, or refund on failure.
- **Bug 34** — `750.0 * 0.00003` in `f64` drifts. **Fix:** decimal/integer money.

### Stop 11 — The distributed cluster (Bugs 40–49)

`src/distributed/`. A single-process *simulation* of distributed primitives, each
carrying a textbook consistency/concurrency bug.

**`cache.rs` (Bugs 40, 41, 49).**

```rust
const PROPAGATION_DELAY: Duration = Duration::from_millis(500);

/// BUG 49: on miss, caller recomputes with no coalescing.
pub fn get(&self, key: &str) -> Option<String> {
    let map = self.map.lock().unwrap();
    match map.get(key) {
        Some(e) if e.stored_at.elapsed() < CACHE_TTL => Some(e.value.clone()),
        _ => None,
    }
}

/// BUG 40/41: applied after a delay on a background task.
pub fn put(self: &Arc<Self>, key: String, value: String) {
    let this = Arc::clone(self);
    tokio::spawn(async move {
        tokio::time::sleep(PROPAGATION_DELAY).await;
        this.map.lock().unwrap().insert(key, Entry { value, stored_at: Instant::now() });
    });
}

/// BUG 41: same delayed path as put — no ordering guarantee between them.
pub fn invalidate(self: &Arc<Self>, key: String) {
    let this = Arc::clone(self);
    tokio::spawn(async move {
        tokio::time::sleep(PROPAGATION_DELAY).await;
        this.map.lock().unwrap().remove(&key);
    });
}
```

- **Bug 40** — a `put` applies 500ms late (on a spawned task), so an immediate
  read misses your own write. **Fix:** apply writes synchronously (or read-through
  a local buffer first).
- **Bug 41** — put and invalidate are independent delayed tasks with no ordering,
  so a late `put` can resurrect an invalidated key. **Fix:** order/version the
  writes, or a single-threaded propagation path.
- **Bug 49** — a miss has no single-flight, so N concurrent readers all recompute
  (thundering herd). **Fix:** lock-per-key single-flight / request coalescing.

**`lock.rs` (Bugs 42, 43).**

```rust
const LOCK_TTL: Duration = Duration::from_secs(2);       // BUG 42: shorter than critical section
const SWEEP_INTERVAL: Duration = Duration::from_millis(500);

// sweeper:
// BUG 42: expire by TTL even if the holder is still working.
locks.retain(|_, h| h.acquired_at.elapsed() < LOCK_TTL);

/// BUG 43: removes regardless of owner — no fencing check.
pub async fn release(&self, key: &str, _owner: &str) {
    self.locks.lock().await.remove(key);
}
```

- **Bug 42** — 2s TTL + 500ms sweeper expires a still-held lock → two holders.
  **Fix:** TTL ≫ worst-case critical section, or lease renewal.
- **Bug 43** — `release` removes the entry regardless of `owner` (the `owner`
  field is stored but never checked), and there's no fencing token — a revoked
  holder clobbers the new one. **Fix:** a monotonic fencing token; release only if
  owner matches.

**`eventbus.rs` (Bugs 44, 45, 46; 44 form shift).**

```rust
const QUEUE_CAP: usize = 10;
// EventBus wraps an mpsc::channel::<OrderEvent>(QUEUE_CAP)

/// BUG 44: try_send result discarded — full queue = silent drop.
pub fn publish(&self, ev: OrderEvent) {
    self.published.fetch_add(1, Ordering::Relaxed);
    if self.tx.try_send(ev).is_err() {
        self.dropped.fetch_add(1, Ordering::Relaxed);   // counted, but the event is gone
    }
}

// dispatch loop:
tokio::spawn(async move {                          // BUG 45: per-handler task, no ordering
    if let Err(_e) = Self::run_handler(&ev).await {
        // BUG 46: blind re-enqueue, no dedup, no bound.
        let _ = tx.try_send(ev);
    }
});
```

- **Bug 44 (form shift)** — Java ignored `ArrayBlockingQueue.offer`'s boolean;
  Rust `try_send`s on a bounded `tokio::mpsc(10)` and discards the `Err` (a full
  queue just bumps a counter and drops the event) — same at-most-once drop under
  burst. **Fix:** bounded backpressure (`send().await`) or a durable queue; handle
  the send result.
- **Bug 45** — a task is spawned per handler with no cross-event ordering →
  CREATED/CANCELLED can reorder → phantom reservation. **Fix:** per-key ordering
  (partition by `order_id` to single-threaded consumers).
- **Bug 46** — re-enqueue on handler error with no dedup/bound → the same event
  processed twice. **Fix:** idempotent consumers / dedup by event id.

**`leader.rs` (Bug 47; timing shift).**

```rust
pub fn start(self: &Arc<Self>) {
    let this = Arc::clone(self);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(HEARTBEAT).await;       // 3s
            // BUG 47: unconditional self-election.
            this.is_leader.store(true, Ordering::Relaxed);
        }
    });
}

pub fn is_leader(&self) -> bool {
    self.is_leader.load(Ordering::Relaxed)             // local flag, never revoked
}
```

**Bug 47 (timing shift)** — the flag starts `false`, flips `true` on the first 3s
heartbeat, and never steps down; `is_leader()` reads a *local* boolean that's
never externally revoked → split-brain dual leader. That's why Bug 6's
leader-only enrichment runs everywhere. (Java elected immediately; same end
state, it just begins after the first heartbeat.) **Fix:** verify leadership
against shared state each call (quorum + lease), never a cached local flag.

**`counter.rs` (Bug 48).**

```rust
const REFRESH_INTERVAL: Duration = Duration::from_secs(5);

pub fn increment(&self) {
    let idx = self.next_shard.fetch_add(1, Ordering::Relaxed) as usize % SHARD_COUNT;
    self.shards[idx].fetch_add(1, Ordering::Relaxed);
}

/// BUG 48: returns the stale snapshot, never the live shard sum.
pub fn get_count(&self) -> i64 {
    self.snapshot.load(Ordering::Relaxed)
}
```

**Bug 48** — `get_count()` returns a snapshot refreshed every 5s (by a background
task), not the live shard sum; under a flash sale it's off by hundreds. **Fix:**
sum the shards on read, or refresh far more often / document bounded staleness.

### Stop 12 — The tests that pass on purpose

`tests/api_tests.rs`. The suite is green — and that green is the trap.

**Bug 7 — assertions that check nothing real.**

```rust
#[tokio::test]
async fn list_orders_returns_ok() {
    let (status, body) = get("/api/orders", Some("token-admin-acme")).await;
    // BUG 7: asserts success + non-empty, never the actual order fields. This
    // passes even though the list leaks all tenants (Bug 14) and serializes
    // dates as arrays (Bug 2).
    assert_eq!(status, StatusCode::OK);
    assert!(!body.is_empty());
}
```

It never asserts `$[0].id == "ord-001"`, the date shape, or the tenant — so it
passes with Bugs 1, 2, and 14 all active. **Fix:** assert real fields.

**Bug 8 — no negative paths.** Every test does a `GET` with a valid (or absent)
token. Nothing POSTs a null/empty/invalid body; nothing checks a 401/403/404 or a
rate-limit 429 — so Bugs 1 + 4 go completely uncaught:

```rust
// buggy: the whole suite is happy-path. There is no test like:
//   post invalid body   -> expect 400
//   unauth request       -> expect 401
//   cross-tenant delete  -> expect 403
```

**Fix:** add negative-path coverage (invalid body → 400, unauth → 401/403, 404,
oversell, rate limit).

---

## Part 2 — The fix worklist (all 49, in order)

The condensed answer key — the sequence that undoes Part 1. Don't apply it to the
practice copy.

**Serialization / contract**
1. `CreateOrderRequest.items`: `#[serde(rename = "items")]` (or drop the rename).
2. `dtos.rs`: drop `dt_as_array`; let chrono serialize RFC3339.
3. `lib.rs` `not_found`: return `StatusCode::NOT_FOUND`; map real errors to 4xx/5xx.
4. `dtos.rs` + `handlers/orders.rs`: validate the request (non-empty items, qty > 0, email) → 400.

**Performance**
5. `get_all_orders`: delete the discarded `_same_status_count` (or count once into a map).
6. `enrich_order_data`: remove the per-item `sleep`; batch/async off the request path.

**Tests**
7. Assert real fields (`$[0].id == "ord-001"`, date shape, tenant).
8. Add negative-path tests (invalid body → 400, unauth → 401/403, 404, rate limit, oversell).

**Idempotency / rate limiting**
9. `idempotency.rs`: single locked check-and-insert; tenant-prefix the key.
10. `rate_limit.rs`: key the limiter by tenant.
11. `rate_limit.rs`: `compare_exchange` on the window (or a mutex) instead of `load`/`store`.

**Auth / multi-tenancy**
12. `auth.rs`: constant-time compare (or JWT).
13. `auth.rs`: authorize DELETE `.../orders` (admin + tenant scope).
14. `get_all_orders`: `find_all_by_tenant_id(tenant)`.

**Consistency / caching / versioning**
15. `update_order_status`: optimistic lock on `version` (or a per-order lock); reject stale.
16. `create_order`: clear the in-process list cache on mutation.
17. v2: additive fields; document the migration.

**SSE streaming**
18. Wrap the stream with a timeout.
19. Tie generation lifetime to the connection; release the slot on drop.
20. Size the slot budget; release on stream completion/drop.
21. Emit an error event on failure (real error type, not `Infallible`).
22. Meter actual streamed tokens on completion.

**Tool sessions**
23. Key by `(tenant_id, conversation_id)`; validate on retrieval.
24. Cap tool-output size.
25. TTL/LRU eviction.

**Usage metering**
26. One struct behind one lock for the whole record.
27. Atomic accumulation (hold the lock across read-modify-write, or entry API).
28. Integer minor units or a decimal type.
29. Scope `/api/ai/usage` to the caller's tenant; shape the DTO.
30. Reserve-and-commit atomically.

**AI cost middleware**
31. Single locked check-and-deduct.
32. CAS the window; reset atomically (epoch-bucketed keys).
33. Deduct on success, or refund on failure.
34. Decimal/integer money.

**Inventory**
35. One lock spanning check-and-reserve.
36. Check-and-decrement under one lock; drop the separate `has_stock`.
37. Reserve one-at-a-time, all-or-nothing, honoring the return value.

**Duplicate detection**
38. One lock for check-and-record.
39. Atomic check-and-record.

**Distributed sims**
40. Apply writes synchronously (or read-through a local buffer).
41. Order/version writes, or single-threaded propagation.
42. TTL > worst-case critical section, or lease renewal.
43. Fencing token; release only if owner matches.
44. Bounded backpressure or a durable queue; handle the send result.
45. Per-key ordering (partitioned consumers).
46. Idempotent consumers / dedup by event id.
47. Verify leadership against shared state each call (quorum + lease).
48. Sum shards on read, or refresh far more often.
49. Lock-per-key single-flight / request coalescing.

---

**Parity note.** The same 49 live in [`../java/DEVELOPMENT.md`](../java/DEVELOPMENT.md)
and [`../python/DEVELOPMENT.md`](../python/DEVELOPMENT.md). Rust can't host the
literal Java data races, so those shift form:

- **Bugs 26, 35, 38** — a `Mutex<HashMap>` whose lock is released between the
  check and the act, so the *operation* isn't atomic even though each map access
  is. Same exploitable window (lost update / oversell / duplicate).
- **Bugs 11, 32** — `Ordering::Relaxed` `load` + `store` instead of
  `fetch_*`/`compare_exchange`, so concurrent window resets still interleave.
- **Bug 44** — `try_send` on a bounded `tokio::mpsc(10)` with the `Err` discarded
  — same at-most-once drop as the Java `offer` boolean ignored.
- **Bug 47** — leader starts `false`, flips `true` on the first 3s heartbeat
  (Java elected immediately). Same end state: every node believes it leads.

Everything else maps one-to-one. Python reproduces the maps/counters literally
(plain `dict` + non-atomic read-modify-write), with the GIL caveat noted in its
`BUGS.md`.
