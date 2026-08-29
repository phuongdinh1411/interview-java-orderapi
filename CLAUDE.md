# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

Interview-practice repo, NOT a real service. Spring Boot 3.2.5 / Java 17 Order Management REST API with **~49 deliberately planted bugs**. Runs fully in-memory — no DB, no external deps.

`BUGS.md` is the answer key: every bug numbered with file, root cause, and fix. `README.md` frames it as a 90-minute "find and fix the bugs" exercise across 22 categories (serialization, error handling, concurrency, multi-tenancy, distributed-systems primitives).

Implication for edits: code that looks wrong is usually wrong *on purpose*. Before "fixing" something, check `BUGS.md` — the user may be practicing and want to find it themselves, or may want a specific planted bug fixed. Ask if scope is unclear. Don't sweep-fix bugs unprompted.

## Commands

```bash
mvn clean compile          # build
mvn spring-boot:run        # run on :8080
mvn test                   # all tests
mvn test -Dtest=OrderServiceTest                       # single class
mvn test -Dtest=OrderControllerTest#createOrder_valid  # single method
```

Note: `application.properties` sets `write-dates-as-timestamps=true` — that is Bug 2, not a config to preserve.

## Auth for manual testing

`/api/orders` needs `Authorization: Bearer <token>`. Test tokens: `token-admin-acme`, `token-user-acme`, `token-admin-globex`, `token-user-globex` (pattern: `token-<role>-<tenant>`). Seeded orders: ord-001/ord-002 (acme), ord-003 (globex).

## Architecture

Standard Spring layered flow — Controller → Service → in-memory Repository — wrapped in a servlet Filter chain, plus two feature clusters (`ai/`, `distributed/`) that exist mainly to host their bug categories.

**Request path.** Servlet filters run before controllers (`filter/`): `AuthFilter` (token validation, sets tenant/role request attributes), `RateLimitFilter`, `IdempotencyFilter` (+ `CachedResponseWrapper` to buffer responses for replay). Filters set request attributes that downstream services rely on for tenant scoping — many multi-tenancy bugs live in this handoff.

**Core domain.** `controller/OrderController` → `service/OrderService` → `repository/OrderRepository` (in-memory map; already exposes `findAllByTenantId` even where callers wrongly use `findAll`). `model/` holds `Order`/`OrderItem`/`OrderStatus`; `dto/` holds request/response shapes; Jackson (de)serialization config in `config/AppConfig` + `application.properties`. `exception/GlobalExceptionHandler` centralizes error responses.

**Versioning.** `versioning/OrderControllerV1` and `OrderControllerV2` serve `/api/v1` and `/api/v2` — V2 intentionally breaks V1 contract assumptions.

**AI cluster (`ai/`).** `AiCompletionController` → `AiCompletionService` (sync + SSE streaming + tool-call result submission), `AiUsageService` (per-tenant token metering), `AiCostRateLimitFilter` (budget enforcement). Bug themes: thread/connection leaks in streaming, cross-tenant session leakage, counter drift, budget overdraft under concurrency.

**Distributed cluster (`distributed/`).** Single-process *simulations* of distributed primitives, each carrying classic concurrency/consistency bugs: `DistributedLockService` (TTL < critical section, no fencing token), `LeaderElectionService` (split-brain via stale local flag), `EventBusService` (drops, ordering, no dedup), `DistributedCounterService` (sharded, stale reads), `DistributedCacheService` (write-behind, invalidation races, cache stampede). `service/InventoryService` + `service/DuplicateOrderDetector` cover flash-sale oversell and non-thread-safe dedup.

**Tests (`src/test/`).** `OrderControllerTest`, `OrderServiceTest`. Intentionally weak (assert list size, not content; no error-path coverage) — that weakness is itself Bugs 7–8. Strengthening assertions is part of the exercise.

## Bug categories → where they live

Concurrency/thread-safety issues dominate and cluster in filters (`filter/`), `ai/`, and `distributed/`. Serialization/validation/error-handling bugs cluster in `dto/`, `config/`, `controller/`, `exception/`. Consult `BUGS.md` by number for the exact file and intended fix.
