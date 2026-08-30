# Building (and Breaking) an Order API — Python / FastAPI

A guided walkthrough. We build an in-memory Order Management API from nothing,
and at each layer we plant the bug that layer is famous for — then, later, we go
back through all 49 and fix them one at a time. Read it top to bottom like a
blog: each stop has a short "why this layer" intro, the **buggy** code as it
ships in this repo, and the **fix** you'd write in a code review.

> **These 49 bugs are intentional.** This document *shows* them and *narrates*
> the fix in prose — it does **not** patch the source. The source stays broken so
> you can hunt it yourself. Answer key: [`BUGS.md`](./BUGS.md). Exercise framing:
> [`README.md`](./README.md). Don't sweep-fix the planted bugs in the tree.

Same 49 bug numbers/titles in the [Java](../java/DEVELOPMENT.md) and
[Rust](../rust/DEVELOPMENT.md) ports — only files and idioms differ.

**Stack:** FastAPI + uvicorn, in-memory (no DB). Run
`uvicorn app.main:app --reload` (:8000), test `pytest`. Package `app/`.

We walk the request path: model → repository → DTO → config → service →
controller → error handler → middleware chain → versioning → AI cluster →
distributed cluster → tests. That order matters — each bug tends to depend on the
layer before it.

---

## Part 1 — Build it, break it

### Stop 1 — The domain model (no bugs yet)

Start honest. `app/models.py`: `Order`, `OrderItem`, `OrderStatus` (enum
`PENDING/CONFIRMED/SHIPPED/…`). An `Order` carries `id`, `tenant_id`,
`customer_email`, `items`, `status`, `total_amount` (a computed property),
`version`, `created_at`, `updated_at`.

One thing to notice: `version`. Nothing reads it yet. It's here so that later,
when we write the lost-update bug, there's a field sitting right there that the
code *should* check and doesn't. Foreshadowing.

```python
@dataclass
class Order:
    id: str
    tenant_id: str
    customer_email: str
    items: List[OrderItem]
    status: OrderStatus
    created_at: datetime
    updated_at: datetime
    version: int = 1
```

No bugs in the model. This is the one place everything is correct.

### Stop 2 — The repository, and a trap

`app/repository.py` is a plain `dict[str, Order]` seeded in `_seed()` (the analog
of Spring's `@PostConstruct`) with three orders:

- `ord-001` alice@example.com, prod-1×2@29.99 + prod-2×3@12.50, CONFIRMED, `acme`
- `ord-002` bob@example.com, prod-3×1@89.99 + prod-4×1@45.00, SHIPPED, `globex`
- `ord-003` carol@example.com, prod-1×1@29.99, PENDING, `acme`

Here's the subtle part. We expose **two** finders:

```python
def find_all(self) -> List[Order]:
    return list(self._store.values())

def find_all_by_tenant_id(self, tenant_id: str) -> List[Order]:
    return [o for o in self._store.values() if o.tenant_id == tenant_id]
```

`find_all_by_tenant_id` is *correct* and *unused*. That's the trap for Bug 14 —
the leak isn't in the repository, it's in the service reaching for `find_all()`
instead. We plant the loaded gun here; the trigger comes at Stop 5.

### Stop 3 — The request DTO: two bugs in one small file

`app/dtos.py`. This is the first thing a client touches, so it's the first place
to break the contract.

**Bug 1 — the field that silently vanishes.** The API doc says POST `items`. The
DTO aliases it to `order_items` with no `populate_by_name`:

```python
class CreateOrderRequest(BaseModel):
    customer_email: str = Field(alias="customer_email")
    # BUG 1: wrong alias — should be "items" but declared as "order_items".
    items: List[OrderItemRequest] = Field(default_factory=list, alias="order_items")
```

A client POSTs `{"items":[...]}`. pydantic populates the field *only* from the
`order_items` key, finds nothing, and falls back to the empty default. The order
is created with **zero items** and `total_amount` computes to `0`. No error — the
data just evaporates. This is the repo's signature "looks fine, isn't" bug.

**Fix:**

```python
items: List[OrderItemRequest] = Field(default_factory=list, alias="items")
# or keep the alias and add: model_config = ConfigDict(populate_by_name=True)
```

**Bug 4 (half of it) — no validation constraints.** The DTOs declare *no*
pydantic constraints — no `gt=0`, no `min_length`, no email validation:

```python
class OrderItemRequest(BaseModel):
    product_id: str = Field(alias="product_id")
    product_name: str = Field(alias="product_name")
    quantity: int = Field(alias="quantity")          # buggy: nothing guards this
    unit_price: Decimal = Field(alias="unit_price")
```

Empty items, negative quantity, blank email all bind happily. This is only half
the bug — the missing domain check at the controller (Stop 6) is what lets it
through. **Fix:** add the constraints now, enforce them at Stop 6.

```python
customer_email: EmailStr
items: List[OrderItemRequest] = Field(min_length=1, alias="items")
quantity: int = Field(gt=0)
unit_price: Decimal = Field(gt=0)
```

### Stop 4 — Serialization config: dates as an int array

`app/config.py`. One helper breaks every timestamp in every response:

```python
def datetime_as_array(dt: datetime) -> Any:
    """BUG 2: emit datetimes as [y, m, d, h, min, s] arrays, not ISO strings."""
    return [dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second]

JSON_ENCODERS = {
    datetime: datetime_as_array,
    Decimal: float,
}
```

**Bug 2.** This is the pydantic/Starlette analog of Jackson's
`write-dates-as-timestamps=true`. `created_at` serializes as
`[2024,1,15,10,30,0]` instead of an ISO-8601 string. Every client parsing
`created_at` as a string breaks. It's disguised as ordinary config, which is why
`README.md` and `CLAUDE.md` both flag it — so nobody "tidies" it away thinking
it's real. The `field_serializer` in the DTO does the same thing at the model
level:

```python
# app/dtos.py — OrderResponse
@field_serializer("created_at", "updated_at")
def _ser_dt(self, dt: datetime, _info):
    return [dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second]
```

**Fix:** let pydantic emit ISO strings (drop `datetime_as_array` from
`JSON_ENCODERS` and delete `_ser_dt`).

### Stop 5 — The service layer, where the bugs cluster

`app/services/order.py` is the heaviest stop. Six bugs. Take them in the order
the code executes.

**Bug 14 — the tenant leak fires.** Remember the unused scoped finder from
Stop 2? Here's the caller picking wrong:

```python
def get_all_orders(self) -> List[OrderResponse]:
    ...
    all_orders = self.repository.find_all()  # BUG 14: not tenant-scoped
```

acme calls `GET /api/orders` and sees globex's orders. **Fix:** thread the
authenticated tenant through and call `find_all_by_tenant_id(tenant)`.

**Bug 5 — O(n²) for a number nobody uses.** Right inside that same list build:

```python
for order in all_orders:
    # BUG 5: O(n^2), computed then discarded
    _same_status_count = sum(1 for o in all_orders if o.status == order.status)
    if self.leader_election.is_leader():
        self._enrich_order_data(order)  # BUG 6
    responses.append(OrderResponse.from_order(order))
```

For every order we scan every order — then throw the count away. **Fix:** delete
it, or if it were real, compute a `status → count` map once.

**Bug 6 — 50ms of sleep per item.** The "enrichment" helper, guarded by
leadership:

```python
def _enrich_order_data(self, order: Order) -> None:
    # BUG 6: blocking sleep per item on the request path
    for _ in order.items:
        time.sleep(0.05)
```

That `is_leader()` guard looks like it limits the damage — except Bug 47 makes
*every* node a leader, so it always runs. A 3-order list eats ~300ms for
nothing. **Fix:** remove the sleep; if enrichment is real, batch it off the
request path.

**Bug 16 — the cache that never clears.** The service keeps its own list cache
(`CACHE_TTL_S = 30.0`):

```python
# get_all_orders:
self._orders_cache = responses          # BUG 16: populated...
self._cache_timestamp = now

# create_order:
self.cache.invalidate("orders:all")     # ...but only the *distributed* cache
return OrderResponse.from_order(saved)  # is invalidated; _orders_cache stays
```

`create_order` invalidates the *distributed* cache but never touches the local
`_orders_cache`. New orders stay invisible for up to 30s. **Fix:**
`self._orders_cache = None` on every mutation.

**Bug 15 — lost update.** `update_order_status` is read-modify-write with no
guard:

```python
def update_order_status(self, order_id: str, new_status: OrderStatus) -> OrderResponse:
    # BUG 15: read-modify-write, no lock, no version check -> lost update
    order = self.repository.find_by_id(order_id)
    if order is None:
        raise OrderNotFoundError(f"Order not found: {order_id}")
    order.status = new_status
    order.updated_at = datetime.now()
    saved = self.repository.save(order)
    return OrderResponse.from_order(saved)
```

Remember `version` from Stop 1? Never read. Two concurrent updates: last write
wins, the other vanishes silently. **Fix:** check-and-bump `version` (optimistic
lock) and reject stale writes.

**Bug 37 — check-all-then-reserve.** Ordering does inventory in two passes:

```python
# BUG 37: check all...
for item in items:
    if not self.inventory.has_stock(item.product_id, item.quantity):
        raise ValueError(f"Insufficient stock for product: {item.product_id}")
# ...then reserve all (non-atomic across items; return ignored)
for item in items:
    self.inventory.reserve_stock(item.product_id, item.quantity)
```

The gap between the two loops is the race, and `reserve_stock`'s boolean return
is thrown away — a reservation can fail mid-way and the order still commits.
**Fix:** reserve one item at a time in a single loop, honor the return, roll back
earlier reservations on failure.

#### Stop 5b — Inventory: the flash-sale oversell

`app/services/inventory.py`. Seed: prod-1=100, prod-2=50, prod-3=10, prod-4=25,
prod-flash-1=5.

**Bug 35 — plain dict, no lock.** The stock map isn't synchronized:

```python
def __init__(self) -> None:
    # BUG 35: no synchronization guarding this shared map.
    self._stock: Dict[str, int] = {
        "prod-1": 100, "prod-2": 50, "prod-3": 10,
        "prod-4": 25, "prod-flash-1": 5,
    }
```

Concurrent flash-sale writes race. **Fix:** guard the map with a `threading.Lock`
(this is the literal analog of Java's non-`ConcurrentHashMap` bug).

**Bug 36 — TOCTOU across two methods.** Check and reserve are separate,
non-atomic calls:

```python
def has_stock(self, product_id: str, quantity: int) -> bool:
    # BUG 36: read-only check, separate from the reserve write below.
    return self._stock.get(product_id, 0) >= quantity

def reserve_stock(self, product_id: str, quantity: int) -> bool:
    current = self._stock.get(product_id, 0)
    if current < quantity:
        return False
    # BUG 36: non-atomic RMW — the value read above may be stale by now.
    self._stock[product_id] = current - quantity
    return True
```

100 concurrent orders each call `has_stock` (all see 5), then all
`reserve_stock` → you sell 100 of 5. **Fix:** one locked check-and-decrement;
drop the separate `has_stock`.

#### Stop 5c — Duplicate detector: same shape, different map

`app/services/duplicate_detector.py` (`DEDUP_WINDOW_S = 5.0`).

**Bug 38 — plain dict again.**

```python
def __init__(self) -> None:
    # BUG 38: unsynchronized shared map.
    self._recent_orders: Dict[str, float] = {}
```

**Bug 39 — check-then-record, non-atomic:**

```python
def is_duplicate(self, customer_email: str, product_id: str) -> bool:
    key = f"{customer_email}:{product_id}"
    now = time.monotonic()
    # BUG 39: check...
    last = self._recent_orders.get(key)
    if last is not None and (now - last) < DEDUP_WINDOW_S:
        return True
    # ...then act — gap between read and write is the race window.
    self._recent_orders[key] = now
    return False
```

Two identical requests both read `None`, both insert, both return `False` — the
duplicate sails through. **Fix:** lock (or atomic put-if-absent within the
window) so check-and-record is one step.

### Stop 6 — The controller closes the validation gap (by not closing it)

`app/controllers/orders.py` maps the routes. The bug here is an omission — the
second half of Bug 4:

```python
@router.post("")
def create_order(body: CreateOrderRequest, request: Request) -> JSONResponse:
    # BUG 4: no @Valid-equivalent constraints on the DTO.
    created = request.app.state.order_service.create_order(body)
    return _encode(created, status_code=201)
```

FastAPI validates the *shape*, but the DTO declares no domain constraints, so
even a null/empty items list or negative quantity reaches the service. Combined
with Bug 1, `items` arrives empty anyway. **Fix:** add the DTO constraints from
Stop 3 (pydantic then enforces them automatically at bind time).

### Stop 7 — The error handler that lies about success

`app/main.py`. The not-found path is fine, but the generic catch-all returns
**200**:

```python
@app.exception_handler(Exception)
async def generic_handler(request: Request, exc: Exception) -> JSONResponse:
    # BUG 3: returns 200 for a server error.
    return JSONResponse(status_code=200, content={"error": "Internal error", "message": str(exc)})
```

**Bug 3.** An unhandled exception comes back as `200 OK`. Every client's error
handling is blind. **Fix:** return `status_code=500`; keep the dedicated 404
handler for `OrderNotFoundError`, and add a 400 path for validation failures.

### Stop 8 — The middleware chain

`app/middleware/`. Runtime order **RateLimit(1) → Auth(2) → Idempotency(3)**
(AiCost(4) arrives with the AI cluster). Note: Starlette runs the *last*-added
middleware first, so `app.main.create_app` adds them in reverse to get the
intended 1..4 order. One bug (often two) per middleware.

**Bug 10 — global rate limit.** `RateLimitMiddleware` counts everyone in one
bucket (`MAX_REQUESTS = 100`, `WINDOW_S = 60.0`):

```python
def __init__(self, app) -> None:
    super().__init__(app)
    # BUG 10: single global counter, not keyed by tenant.
    self._request_count = 0
    self._window_start = time.monotonic()
```

One noisy tenant starves the rest. **Fix:** a per-tenant `dict[str, int]` (or
counter) keyed by the authenticated tenant.

**Bug 11 — the window reset race.** Reset is a non-atomic check-then-reset:

```python
now = time.monotonic()
# BUG 11: non-atomic window reset (read, compare, reset in separate steps).
if now - self._window_start > WINDOW_S:
    self._request_count = 0
    self._window_start = now
self._request_count += 1
```

Concurrent tasks interleave between the read/compare and the two writes and lose
counts. **Fix:** guard the window with a lock, or use sliding-window buckets.

**Bug 12 — timing side channel.** `AuthMiddleware` compares tokens with dict
lookup + equality:

```python
# BUG 12: non-constant-time lookup + equality.
info = VALID_TOKENS.get(token)
if info is None:
    return JSONResponse(status_code=401, content={"error": "Invalid token"})
```

The equality short-circuits on the first differing byte — measurable, so tokens
can be probed byte by byte. **Fix:** `hmac.compare_digest` (constant time)
against known tokens, or real JWT verification.

**Bug 13 — DELETE has no authz.** Only POST is role-checked:

```python
# BUG 13: only POST requires the admin role; DELETE is unchecked.
if request.method == "POST" and info.role != "admin":
    return JSONResponse(status_code=403, content={"error": "Insufficient permissions"})
return await call_next(request)
```

A `token-user-globex` can `DELETE` acme's `ord-003`. **Fix:** require the admin
role (and tenant scope) for DELETE too.

**Bug 9 — idempotency TOCTOU.** `IdempotencyMiddleware` checks then stores in two
steps:

```python
# BUG 9: check-then-act, and key is not tenant-scoped.
if key in self._processed_keys:
    return JSONResponse(status_code=200, content={"message": "Duplicate request ignored (idempotent replay)", ...})
# gap here: another request with the same key can slip through
self._processed_keys[key] = True
return await call_next(request)
```

Two same-key requests both pass the `in` check before either writes. The key is
also not tenant-scoped (cross-tenant replay). **Fix:** atomic set-if-absent;
prefix the key with the tenant.

### Stop 9 — Versioning: the breaking v2

`app/controllers/versioning.py`.

**Bug 17.** v2 renames and drops fields with no migration path:

```python
def _to_v2(order) -> dict:
    # BUG 17: breaking rename + dropped fields.
    return {
        "id": order.id,
        "email": order.customer_email,   # renamed from customer_email
        "total": order.total_amount,     # renamed from total_amount
        "item_count": len(order.items),  # replaces items array
        "status": order.status,
        "created_at": order.created_at,  # updated_at dropped
    }
```

Shared clients break silently. **Fix:** additive versioning — keep the v1 field
names, add new ones alongside, document the migration.

### Stop 10 — The AI cluster (Bugs 18–34)

`app/ai/`, `app/controllers/ai.py`, `app/middleware/ai_cost.py`. This whole
cluster exists to host its bug category: SSE streaming, tool sessions, usage
metering, and the 4th middleware.

**SSE streaming — `app/controllers/ai.py completions_stream` (Bugs 18–22).**

```python
# BUG 20: fixed 2-worker pool shared by every streaming request.
_stream_executor = ThreadPoolExecutor(max_workers=2)

@router.post("/completions/stream")
async def completions_stream(request: Request) -> StreamingResponse:
    ...
    tokens = svc.estimate_tokens(messages)
    usage.record_usage(tenant, model, tokens)   # BUG 22: bill up-front
    chunks = svc.generate_chunks(last_message)

    async def event_generator():
        try:
            for chunk in chunks:
                # BUG 20: block the shared 2-worker pool for pacing.
                await asyncio.get_event_loop().run_in_executor(_stream_executor, time.sleep, 0.1)
                yield f"data: {chunk}\n\n"
            yield "data: [DONE]\n\n"
        except Exception:  # BUG 21: swallow — never emit an error event
            import traceback
            traceback.print_exc()

    # BUG 18/19: no timeout, no disconnect/complete handling.
    return StreamingResponse(event_generator(), media_type="text/event-stream")
```

- **Bug 18** — no timeout/keepalive: a stalled generation streams forever (the
  analog of `new SseEmitter(0L)`). **Fix:** enforce a stream timeout.
- **Bug 19** — no `request.is_disconnected()` watch and no cleanup on
  disconnect/error/complete → leaked work. **Fix:** watch for disconnect, clean
  up on every terminal path.
- **Bug 20** — a 2-worker pool shared across tenants: the 3rd concurrent stream
  starves on an open, silent connection. **Fix:** size the pool properly, or pace
  with `asyncio.sleep` instead of a blocking pool.
- **Bug 21** — `traceback.print_exc()` instead of emitting `event: error`; the
  client hangs to timeout. **Fix:** yield an error event on failure.
- **Bug 22** — `record_usage` runs *before* the first chunk, so an aborted stream
  still bills full tokens. **Fix:** meter *after* successful completion, with
  actual tokens streamed.

**Tool sessions — `app/ai/completion.py` (Bugs 23–25).**

```python
def __init__(self) -> None:
    # BUG 25: never expired. BUG 23: keyed by conversation_id only.
    self._sessions: Dict[str, ToolCallSession] = {}

# process_completion:
if conversation_id:
    # BUG 23: cross-tenant collision possible (no tenant in key).
    self._sessions[conversation_id] = ToolCallSession(tenant_id=tenant_id, ...)

# handle_tool_result:
session = self._sessions.get(conversation_id)
...
# BUG 24: no size limit on appended tool output.
session.context_history.append(output)
```

- **Bug 23** — keyed by `conversation_id` alone, so globex can resume acme's
  session. **Fix:** key by `(tenant_id, conversation_id)`, validate on retrieval.
- **Bug 24** — tool output appended with no size cap → memory + cost blow-up and
  a prompt-injection surface. **Fix:** cap the length, reject oversize.
- **Bug 25** — `_sessions` is never swept (the `dataclass` records `created_at`
  but nothing reads it) → unbounded growth. **Fix:** TTL/LRU eviction.

**Usage metering — `app/ai/usage.py` (Bugs 26–30).**

```python
def __init__(self) -> None:
    # BUG 26: unsynchronized shared maps.
    self._token_usage: Dict[str, int] = {}
    self._tenant_spend: Dict[str, float] = {}  # BUG 28: float money

def record_usage(self, tenant_id: str, model: str, tokens: int) -> None:
    cost = tokens * MODEL_COSTS.get(model, 0.00003)  # BUG 28: float arithmetic
    # BUG 27: non-atomic RMW on both counters.
    self._token_usage[tenant_id] = self._token_usage.get(tenant_id, 0) + tokens
    self._tenant_spend[tenant_id] = self._tenant_spend.get(tenant_id, 0.0) + cost

def can_afford(self, tenant_id: str, model: str, estimated_tokens: int) -> bool:
    ...
    # BUG 30: check is separate from the record below -> TOCTOU.
    return (spent + estimated_cost) <= budget

def get_usage_by_tenant(self, tenant_id: str) -> Dict[str, object]:
    return {
        ...
        # BUG 29: exposes the live spend map reference.
        "_rawSpendMap": self._tenant_spend,
    }
```

- **Bug 26** — plain `dict`s under concurrency → lost updates / corruption. **Fix:**
  a lock around the maps (literal analog of Java's `HashMap`).
- **Bug 27** — `get()` then set is non-atomic; updates lost under load. **Fix:**
  accumulate under a lock.
- **Bug 28** — `float` money drifts (IEEE-754). **Fix:** `Decimal`.
- **Bug 29** — returns the internal `_tenant_spend` by reference; a caller can
  mutate metering state. **Fix:** return a copy, or omit the raw map.
- **Bug 30** — `can_afford` checks but doesn't reserve; two requests both pass and
  overdraft. **Fix:** atomic check-and-deduct.

**AI cost middleware — `app/middleware/ai_cost.py` (Bugs 31–34), the 4th
middleware.**

```python
def __init__(self, app) -> None:
    super().__init__(app)
    self._hourly_spend: dict[str, float] = {}  # BUG 34: float money
    self._window_start = time.monotonic()

# dispatch:
if now - self._window_start > WINDOW_S:
    # BUG 32: clear() racing with concurrent reads/writes.
    self._hourly_spend.clear()
    self._window_start = now

estimated_cost = ESTIMATED_TOKENS * GPT4_COST_PER_TOKEN  # BUG 34
current = self._hourly_spend.get(tenant_id, 0.0)
if current + estimated_cost > DEFAULT_HOURLY_BUDGET:
    return JSONResponse(status_code=429, ...)
# BUG 31: non-atomic RMW. BUG 33: deduct before downstream, no rollback.
self._hourly_spend[tenant_id] = current + estimated_cost
return await call_next(request)
```

- **Bug 31** — `get()` + set is non-atomic; concurrent requests deduct from the
  same stale balance. **Fix:** deduct atomically (under a lock).
- **Bug 32** — `clear()` on window reset races concurrent read/write → free
  tokens. **Fix:** atomic swap of the window map, or synchronize the reset.
- **Bug 33** — deducted *before* `call_next`; a downstream 500 burns budget with
  nothing delivered and no refund. **Fix:** reserve then settle/rollback on
  outcome.
- **Bug 34** — `750 * 0.00003` in `float` drifts. **Fix:** `Decimal`.

### Stop 11 — The distributed cluster (Bugs 40–49)

`app/distributed/`. A single-process *simulation* of distributed primitives, each
carrying a textbook consistency/concurrency bug.

**`cache.py` (Bugs 40, 41, 49).**

```python
PROPAGATION_DELAY_S = 0.5
# BUG 41: shared 2-thread pool for both put and invalidate.
self._pool = ThreadPoolExecutor(max_workers=2)

def put(self, key: str, value: Any) -> None:
    entry = _CacheEntry(value, time.monotonic())
    def _apply() -> None:
        time.sleep(PROPAGATION_DELAY_S)  # BUG 40: delayed write
        with self._lock:
            self._store[key] = entry
    self._pool.submit(_apply)

def invalidate(self, key: str) -> None:
    def _apply() -> None:
        time.sleep(PROPAGATION_DELAY_S)  # BUG 41: same delay/pool as put
        with self._lock:
            self._store.pop(key, None)
    self._pool.submit(_apply)
```

- **Bug 40** — a `put` applies 500ms late, so an immediate read misses your own
  write. **Fix:** write-through, or await propagation / check a local buffer
  first.
- **Bug 41** — put and invalidate race on the shared 2-thread pool; a late
  invalidate wipes a fresh put (or vice versa). **Fix:** single-threaded/ordered
  propagation, or version the writes.
- **Bug 49** — `get()` has no single-flight on a miss, so N readers all recompute
  (thundering herd). **Fix:** request coalescing (lock-per-key single-flight).

**`lock.py` (Bugs 42, 43).**

```python
LOCK_TTL_S = 2.0  # BUG 42: shorter than the critical section it guards

def release_lock(self, resource_key: str) -> None:
    # BUG 43: no owner check — releases whoever holds it.
    with self._lock:
        self._locks.pop(resource_key, None)

def _expire_locks(self) -> None:
    now = time.monotonic()
    with self._lock:
        # BUG 42: TTL shorter than critical section -> premature expiry.
        expired = [k for k, v in self._locks.items() if (now - v.acquired_at) > v.ttl_s]
        for k in expired:
            self._locks.pop(k, None)
```

- **Bug 42** — 2s TTL + 500ms sweeper expires a still-held lock → two holders.
  **Fix:** TTL ≫ worst-case critical section, or lease renewal.
- **Bug 43** — no fencing token; `release_lock` removes the entry without
  checking the owner, so a stale holder releases the new holder's lock. **Fix:**
  return a monotonic fencing token; release only if the owner matches.

**`eventbus.py` (Bugs 44, 45, 46).**

```python
self._queue = queue.Queue(maxsize=QUEUE_CAPACITY)   # cap 10
self._pool = ThreadPoolExecutor(max_workers=CONSUMER_THREADS)  # 3

def publish(self, event: OrderEvent) -> None:
    # BUG 44: drop on full queue, silently.
    try:
        self._queue.put_nowait(event)
    except queue.Full:
        pass

def _dispatch_loop(self) -> None:
    ...
    for handler in list(self._handlers):
        # BUG 45: concurrent fan-out, no cross-event ordering.
        self._pool.submit(self._run_handler, handler, event)

def _run_handler(self, handler, event) -> None:
    try:
        handler(event)
    except Exception:
        # BUG 46: re-enqueue with no dedup tracking -> duplicate processing.
        try:
            self._queue.put_nowait(event)
        except queue.Full:
            pass
```

- **Bug 44** — `put_nowait` raises `queue.Full` at cap 10; swallowed → silent
  drop under burst. **Fix:** blocking `put` (backpressure), or dead-letter.
- **Bug 45** — FIFO read but 3-thread dispatch → CREATED/CANCELLED reorder →
  phantom reservation. **Fix:** partition by `order_id` to per-key single-threaded
  execution.
- **Bug 46** — re-enqueue on handler exception with no dedup → the same event
  processed twice. **Fix:** track processed `event_id`s; bound retries.

**`leader.py` (Bug 47).**

```python
def is_leader(self) -> bool:
    return self._is_leader

def _heartbeat_check(self) -> None:
    now = time.monotonic()
    if self._is_leader:
        self._last_heartbeat = now
    elif self._current_leader_id is None or (now - self._last_heartbeat) > ELECTION_TIMEOUT_S:
        # BUG 47: self-elect with no consensus -> split-brain.
        self._current_leader_id = self._local_node_id
        self._is_leader = True
        self._last_heartbeat = now
```

**Bug 47** — every node self-elects on timeout and reads a *local* boolean that's
never externally revoked → split-brain dual leader. That's why Bug 6's
leader-only enrichment runs everywhere. **Fix:** real consensus/lease — verify
leadership against shared state, single leader.

**`counter.py` (Bug 48).**

```python
def increment(self) -> None:
    shard = random.randrange(SHARD_COUNT)
    with self._lock:
        self._shards[shard] += 1

def get_count(self) -> int:
    # BUG 48: returns the stale snapshot, not the live sum.
    return self._local_snapshot

def _refresh_snapshot(self) -> None:  # runs every 5s
    with self._lock:
        self._local_snapshot = sum(self._shards)
```

**Bug 48** — `get_count()` returns a snapshot refreshed every 5s, not the live
shard sum; under a flash sale it's off by hundreds. **Fix:** sum shards on demand
in `get_count()`, or document bounded staleness.

### Stop 12 — The tests that pass on purpose

`tests/test_orders.py`. The suite is green — and that green is the trap.

**Bug 7 — assertions that check nothing real.**

```python
def test_get_all_orders_returns_list():
    resp = client.get("/api/orders", headers=ADMIN)
    assert resp.status_code == 200
    # BUG 7: only checks it's a non-empty list, not contents.
    assert isinstance(resp.json(), list)
    assert len(resp.json()) >= 1
```

It never asserts `resp.json()[0]["id"] == "ord-001"`, never checks the date
shape, never checks the tenant — so Bugs 1, 2, and 14 all stay green. The create
test only checks the `201`, so Bug 1's empty-items result hides. **Fix:** assert
real field values and serialization shape.

**Bug 8 — no negative paths.** Every test posts a *valid* body against an admin
token. Nothing sends a null/empty/invalid body, nothing checks a 401/403/404 or a
rate-limit 429, nothing exercises duplicate detection or oversell — so Bugs 1 + 4
go completely uncaught:

```python
# buggy: the whole suite is happy-path. There is no test like:
#   post invalid body   → expect 400
#   unauth request       → expect 401
#   cross-tenant delete  → expect 403
#   oversell prod-flash-1 → expect insufficient stock
```

**Fix:** add negative-path coverage (invalid body → 400, unauth → 401/403, 404,
oversell, rate limit).

---

## Part 2 — The fix worklist (all 49, in order)

The condensed answer key — the sequence that undoes Part 1. Don't apply it to the
practice copy.

**Serialization / contract**
1. `CreateOrderRequest.items`: `alias="items"` (or add `populate_by_name=True`).
2. Serialize datetimes as ISO strings (drop `datetime_as_array` + `_ser_dt`).
3. `generic_handler`: `status_code=500`, not `200`; add a 400 path for validation.
4. Add `Field(gt=0)`, `min_length`, email validation to the DTOs.

**Performance**
5. `get_all_orders`: delete the discarded `_same_status_count` (or precompute a map).
6. `_enrich_order_data`: remove the per-item `time.sleep`; batch/async if real.

**Tests**
7. Assert real values (`resp.json()[0]["id"] == "ord-001"`), not just shape.
8. Add negative-path tests (invalid → 400, unauth → 401/403, 404, oversell, rate limit).

**Idempotency / rate limiting**
9. `IdempotencyMiddleware`: atomic set-if-absent; tenant-prefix the key.
10. `RateLimitMiddleware`: per-tenant counter.
11. `RateLimitMiddleware`: atomic window handling (lock, or sliding-window buckets).

**Auth / multi-tenancy**
12. `AuthMiddleware`: `hmac.compare_digest` (constant-time) or JWT.
13. `AuthMiddleware`: require the admin role for DELETE `.../orders`.
14. `get_all_orders`: `find_all_by_tenant_id(tenant)`.

**Consistency / caching / versioning**
15. `update_order_status`: optimistic `version` check (or a lock); reject stale.
16. `create_order`: `self._orders_cache = None` on mutation.
17. v2: additive fields; document migration.

**SSE streaming**
18. Enforce a stream timeout.
19. Watch `request.is_disconnected()`; clean up on disconnect/error/complete.
20. Size the pool (or pace with `asyncio.sleep`).
21. Emit `event: error` on failure.
22. `record_usage` after successful completion, with actual tokens.

**Tool sessions**
23. Key by `(tenant_id, conversation_id)`; validate on retrieval.
24. Cap tool-output size.
25. Expire idle sessions (TTL/LRU).

**Usage metering**
26. Lock around the maps (or atomic structures).
27. Atomic accumulation in `record_usage`.
28. `Decimal` for money.
29. Return a copy (or omit the raw map) from `get_usage_by_tenant`.
30. Atomic check-and-reserve.

**AI cost middleware**
31. Atomic deduct.
32. Atomic swap instead of `clear()`.
33. Reserve then settle/rollback on outcome.
34. `Decimal` cost math.

**Inventory**
35. Lock the stock map.
36. Single locked check-and-decrement; drop the separate `has_stock`.
37. Atomic multi-item reservation with rollback; honor the return value.

**Duplicate detection**
38. Lock the dedup map.
39. Atomic put-if-absent within the window.

**Distributed sims**
40. Write-through `put`, or await propagation before read.
41. Ordered/versioned propagation.
42. TTL ≫ critical section, or lease renewal.
43. Fencing token; release only if the owner matches.
44. Blocking `put`, or dead-letter instead of dropping.
45. Partition by `order_id` → per-key ordering.
46. Track processed event ids / bound retries.
47. Real consensus/lease → single leader.
48. Sum shards on read, or document bounded staleness.
49. Single-flight / request coalescing on miss.

---

**Parity note.** The same 49 live in [`../java/DEVELOPMENT.md`](../java/DEVELOPMENT.md)
and [`../rust/DEVELOPMENT.md`](../rust/DEVELOPMENT.md). Python reproduces the
"non-thread-safe map" bugs (26, 35, 38) **literally** — plain `dict` + non-atomic
read-modify-write, plus the window-reset races (11, 32) as literal check-then-reset.
Under CPython's GIL a single bytecode is atomic, but the multi-step
`get(...)`-then-`set(...)` sequences here span thread-switch / `await` yield
points, so the TOCTOU races are real under `threading` and async interleaving.
Rust can't host the literal data races and shifts their form — a `Mutex` released
between check and act, and `Relaxed` load/store instead of CAS. See
`../rust/DEVELOPMENT.md` → *Language-form notes*.
