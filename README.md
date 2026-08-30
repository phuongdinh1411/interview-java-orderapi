# Interview Order API — 3-language bug-hunt monorepo

The same in-memory **Order Management REST API** with **49 deliberately planted
bugs**, implemented three times — Java, Python, and Rust. Pick a language, find
the bugs, fix them. Same 49 bug numbers and titles in every language; the answer
key lives in each subfolder's `BUGS.md`.

The API is an interview-practice fixture, **not** a real service: everything is
in-memory, no database, no external dependencies. The bugs span serialization,
validation, error handling, multi-tenancy, concurrency, AI streaming/metering,
and single-process simulations of distributed primitives (lock, leader, event
bus, counter, cache).

## Layout

| Dir | Stack | Run | Test | Port |
|-----|-------|-----|------|------|
| [`java/`](./java)     | Spring Boot 3.2.5 / Java 17 | `mvn spring-boot:run` | `mvn test`   | 8080 |
| [`python/`](./python) | FastAPI + uvicorn           | `uvicorn app.main:app` | `pytest`   | 8000 |
| [`rust/`](./rust)     | axum 0.7 + tokio            | `cargo run`          | `cargo test` | 8080 |

Each subfolder has its own `README.md` (setup, endpoints, curl repros) and
`BUGS.md` (the answer key). Each also has a `DEVELOPMENT.md` — a build/plant/fix
narrative that scaffolds the service layer by layer, planting each bug where it
lives, then walks the intended fix for all 49:
[java](./java/DEVELOPMENT.md), [python](./python/DEVELOPMENT.md),
[rust](./rust/DEVELOPMENT.md).

## Shared contract (identical across all three)

- **Seed orders:** `ord-001` (acme, CONFIRMED), `ord-002` (globex, SHIPPED),
  `ord-003` (acme, PENDING).
- **Seed stock:** prod-1=100, prod-2=50, prod-3=10, prod-4=25, prod-flash-1=5.
- **Auth tokens:** `token-<role>-<tenant>` — `token-admin-acme`,
  `token-user-acme`, `token-admin-globex`, `token-user-globex`. Public paths:
  `/api/health`, `/api/v1/orders`, `/api/v2/orders`.
- **Middleware/filter chain (runtime order):** RateLimit(1) → Auth(2) →
  Idempotency(3) → AiCost(4).
- **AI model cost** ($/token): gpt-4 0.00003, gpt-3.5-turbo 0.000002,
  claude-3-opus 0.000015, claude-3-sonnet 0.000003. Tenant budgets: acme 100.0,
  globex 50.0.

## The exercise

1. Boot one language's service and hit the endpoints (see that folder's README).
2. Hunt bugs by reading code and probing behavior — start with the obvious ones
   (Bug 1: POST `items` comes back empty; Bug 2: dates as `[y,m,d,...]`; Bug 3:
   unknown routes return HTTP 200).
3. Check your findings against `BUGS.md` when done, or use it as a fix worklist.

Bug numbers match across languages, so you can compare how the *same* defect
takes a different shape per language. Rust's type system forbids the literal Java
data races, so a few bugs (26/35/38 TOCTOU, 11/32 window-reset) are reproduced as
the equivalent *logic* defect — see `rust/BUGS.md` → *Language-form notes*.
Python reproduces them literally (plain `dict` + non-atomic read-modify-write,
with a GIL caveat in `python/BUGS.md`).

> These bugs are intentional. Don't send "fixes" upstream expecting them merged —
> the whole repo is the puzzle.
