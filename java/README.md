# Order Management API — Interview Exercise

## Scenario

You've joined a team that maintains this Order Management REST API. The service has been in production but users are reporting issues. Your task is to identify and fix the problems.

Answer key: [`BUGS.md`](./BUGS.md). Build/plant/fix narrative: [`DEVELOPMENT.md`](./DEVELOPMENT.md).

## Setup

```bash
mvn clean compile
mvn spring-boot:run
```

No database or external dependencies required — everything runs in-memory.

## Endpoints

| Method | Path | Description |
|--------|------|-------------|
| GET | /api/orders | List all orders |
| GET | /api/orders/{id} | Get order by ID |
| POST | /api/orders | Create new order |
| PUT | /api/orders/{id}/status | Update order status |
| DELETE | /api/orders/{id} | Delete an order |
| GET | /api/v1/orders | List orders (v1 API) |
| GET | /api/v2/orders | List orders (v2 API) |
| POST | /api/ai/completions | AI completion (sync) |
| POST | /api/ai/completions/stream | AI completion (streaming SSE) |
| POST | /api/ai/completions/tool-result | Submit tool call result |
| GET | /api/ai/usage | Usage stats for tenant |
| GET | /api/orders/stock/{productId} | Check inventory stock |
| GET | /api/orders/count | Order count (distributed counter) |
| GET | /api/orders/leader | Leader election info |

### Authentication

Requests to `/api/orders` require a Bearer token in the Authorization header:

```
Authorization: Bearer token-admin-acme
```

Available test tokens: `token-admin-acme`, `token-user-acme`, `token-admin-globex`, `token-user-globex`

### Idempotency

POST requests support the `Idempotency-Key` header for safe retries.

### Sample POST body

```json
{
    "customer_email": "user@example.com",
    "items": [
        {
            "product_id": "prod-1",
            "product_name": "Widget",
            "quantity": 2,
            "unit_price": 19.99
        }
    ]
}
```

### Sample AI Completion Request

```json
{
    "model": "gpt-4",
    "messages": [
        {"role": "user", "content": "Analyze Q3 revenue trends"}
    ],
    "stream": false,
    "tools": [
        {"name": "search_database", "description": "Search revenue data"}
    ],
    "conversationId": "conv-123"
}
```

## Reported Issues

Users have reported the following categories of problems:

1. **Serialization** — API responses contain unexpected data formats; POST requests seem to lose data
2. **Error Handling** — Error responses don't follow HTTP standards; some errors crash with stack traces
3. **Performance** — The GET /api/orders endpoint is noticeably slow, even with few orders
4. **Test Coverage** — Existing tests pass but team suspects they're not catching real bugs
5. **Idempotency** — Duplicate POST requests sometimes create duplicate resources under load
6. **Rate Limiting** — Rate limiter doesn't work correctly per-tenant; misbehaves under concurrency
7. **Auth / Authorization** — Security concerns with token validation; some operations lack permission checks
8. **Multi-tenancy** — Users can see data belonging to other tenants
9. **Concurrency** — Concurrent status updates produce unexpected results
10. **Caching** — New orders don't appear in subsequent GET calls until cache expires
11. **API Versioning** — V2 API breaks assumptions from V1 without migration path
12. **Streaming** — SSE streaming endpoint leaks threads, drops connections, times out unexpectedly
13. **Tool Calling** — Agent tool-call sessions leak across tenants; no input validation
14. **Usage Metering** — Token counters drift under concurrent load; billing inaccuracies
15. **Cost-Based Rate Limiting** — Budget enforcement fails under concurrency; overdraft possible
16. **Inventory / Flash Sale** — Stock oversells under concurrent orders; race conditions in reservation
17. **Duplicate Detection** — Duplicate order detector fails under concurrent load; not thread-safe
18. **Distributed Cache** — Write-behind propagation breaks read-your-own-writes; invalidation races
19. **Distributed Locking** — Lock TTL shorter than critical section; no fencing token
20. **Event Bus** — Silent event drops, ordering violations, no consumer deduplication
21. **Leader Election** — Split-brain with stale local leadership flag
22. **Distributed Counter** — Stale snapshot reads; sharded counter eventually consistent

## Your Task (90 minutes)

1. Run the application and exercise the endpoints
2. Read the code and identify bugs
3. Fix what you find
4. Improve test coverage where you see gaps

## Evaluation Criteria

- How systematically you diagnose issues
- Quality of fixes (not just "make it work" but proper solutions)
- Whether you identify root causes vs. symptoms
- Test improvements that would catch regressions
- Understanding of concurrency and distributed-systems concerns

## Running Tests

```bash
mvn test
```

## Pre-seeded Data

The application starts with 3 orders for testing:
- ord-001, ord-002 (tenant: acme)
- ord-003 (tenant: globex)

Pre-seeded inventory stock:
- prod-1: 100 units
- prod-2: 50 units
- prod-3: 10 units
- prod-4: 25 units
- prod-flash-1: 5 units (flash sale item — limited stock)
