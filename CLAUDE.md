# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

Interview-practice **monorepo**, NOT a real service. The same in-memory Order
Management REST API with **49 deliberately planted bugs**, implemented three
times — one per language subfolder:

| Dir | Stack | Build/run | Test |
|-----|-------|-----------|------|
| `java/`   | Spring Boot 3.2.5 / Java 17 | `mvn spring-boot:run` (:8080) | `mvn test` |
| `python/` | FastAPI + uvicorn           | `uvicorn app.main:app` (:8000) | `pytest` |
| `rust/`   | axum 0.7 + tokio            | `cargo run` (:8080) | `cargo test` |

Each subfolder has its own `README.md` and `BUGS.md`. The 49 bug numbers/titles
are identical across all three; per-language files/lines differ. Everything runs
fully in-memory — no DB, no external deps.

`<lang>/BUGS.md` is the answer key: every bug numbered with file, root cause, and
fix. Each `README.md` frames a "find and fix the bugs" exercise.

Implication for edits: **code that looks wrong is usually wrong on purpose.**
Before "fixing" anything, check that folder's `BUGS.md` — the user may be
practicing and want to find it themselves, or want a specific planted bug fixed.
Ask if scope is unclear. Don't sweep-fix bugs unprompted. When changing a bug in
one language, consider whether parity with the other two matters.

## Commands

```bash
# Java
cd java && mvn clean compile && mvn spring-boot:run
mvn test -Dtest=OrderServiceTest                       # single class
mvn test -Dtest=OrderControllerTest#createOrder_valid  # single method

# Python
cd python && python -m venv .venv && source .venv/bin/activate
pip install fastapi uvicorn 'pydantic>=2.6' pytest httpx
uvicorn app.main:app --reload                          # :8000
pytest tests/test_orders.py::test_health               # single test

# Rust
cd rust && cargo run                                   # :8080
cargo test --test api_tests health_is_up               # single test
```

Note (Java): `application.properties` sets `write-dates-as-timestamps=true` —
that is Bug 2, not config to preserve. The datetime-as-array shape is
reproduced by a custom serializer in python (`field_serializer`) and rust
(`dt_as_array`).

## Auth for manual testing (all three)

Non-public routes need `Authorization: Bearer <token>`. Tokens:
`token-admin-acme`, `token-user-acme`, `token-admin-globex`, `token-user-globex`
(pattern `token-<role>-<tenant>`). Public: `/api/health`, `/api/v1/orders`,
`/api/v2/orders`. Seed orders: ord-001/ord-003 (acme), ord-002 (globex). Stock:
prod-1=100, prod-2=50, prod-3=10, prod-4=25, prod-flash-1=5.

Middleware/filter chain (runtime order, all three): RateLimit(1) → Auth(2) →
Idempotency(3) → AiCost(4).

## Architecture (shared shape)

Controller/handler → Service → in-memory Repository, wrapped in a
filter/middleware chain, plus two feature clusters (`ai/`, `distributed/`) that
exist mainly to host their bug categories.

- **Java** (`java/src/main/java/com/practice/orderapi/`): servlet `filter/`,
  `controller/`→`service/`→`repository/`, `model/`, `dto/`, `config/AppConfig` +
  `application.properties`, `exception/GlobalExceptionHandler`, `versioning/`,
  `ai/`, `distributed/`. Tests in `java/src/test/` (weak on purpose — Bugs 7–8).
- **Python** (`python/app/`): `middleware/`, `controllers/`→`services/`→
  `repository.py`, `models.py`, `dtos.py`, `config.py`, `main.py`, `distributed/`.
  Tests in `python/tests/`.
- **Rust** (`rust/src/`): `middleware/` (axum layers),
  `handlers/`→`services/`→`repository.rs`, `models.rs`, `dtos.rs`, `config.rs`,
  `state.rs` (shared `AppState`), `lib.rs` (`build_router`), `main.rs`,
  `distributed/`. Tests in `rust/tests/`.

The repository in each already exposes a tenant-scoped finder even where callers
wrongly use the unscoped one (Bug 14). The `distributed/` cluster is a
single-process *simulation* of distributed primitives (lock, leader, event bus,
counter, cache), each carrying classic concurrency/consistency bugs.

## Language-form notes (Rust)

Rust's `Send + Sync` rules forbid the literal Java data races. The "HashMap not
thread-safe" bugs (26/35/38) are reproduced as the same logic defect — a `Mutex`
released between check and act (TOCTOU) — and the window-reset races (11/32) use
`Relaxed` `load`/`store` instead of CAS. See `rust/BUGS.md` → *Language-form
notes*. Python reproduces them literally (plain `dict` + non-atomic
read-modify-write; GIL caveat noted in `python/BUGS.md`).

## Bug categories → where they live

Concurrency/thread-safety issues dominate and cluster in the middleware/filter
chain, `ai/`, and `distributed/`. Serialization/validation/error-handling bugs
cluster in the DTO/config/handler/exception layers. Consult the relevant
`<lang>/BUGS.md` by number for the exact file and intended fix.
