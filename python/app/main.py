"""FastAPI app assembly: shared state, middleware chain, routers, exception
handling.

BUG 3: the catch-all exception handler returns HTTP 200 with the error body
(the Java analog: GlobalExceptionHandler.handleGenericException returns
ResponseEntity.ok). Clients see 200 and treat failures as success.

Middleware order note: Starlette runs the LAST-added middleware first, so to get
the intended filter order RateLimit(1) -> Auth(2) -> Idempotency(3) ->
AiCost(4), they are added in reverse.
"""
from __future__ import annotations

from contextlib import asynccontextmanager

from fastapi import FastAPI, Request
from fastapi.responses import JSONResponse

from .ai import AiCompletionService, AiUsageService
from .controllers import ai as ai_controller
from .controllers import orders as orders_controller
from .controllers import versioning as versioning_controller
from .distributed import (
    DistributedCacheService,
    DistributedCounterService,
    DistributedLockService,
    EventBusService,
    LeaderElectionService,
)
from .middleware import (
    AiCostRateLimitMiddleware,
    AuthMiddleware,
    IdempotencyMiddleware,
    RateLimitMiddleware,
)
from .repository import OrderRepository
from .services import (
    DuplicateOrderDetector,
    InventoryService,
    OrderNotFoundError,
    OrderService,
)


@asynccontextmanager
async def lifespan(app: FastAPI):
    # start background sims
    app.state.order_counter.start()
    app.state.lock_service.start()
    app.state.leader_election.start()
    app.state.event_bus.start()
    yield
    app.state.order_counter.stop()
    app.state.lock_service.stop()
    app.state.leader_election.stop()
    app.state.event_bus.stop()


def create_app() -> FastAPI:
    app = FastAPI(title="Order API (Python port)", lifespan=lifespan)

    # --- shared singleton state ---
    repository = OrderRepository()
    inventory = InventoryService()
    duplicate_detector = DuplicateOrderDetector()
    cache = DistributedCacheService()
    lock_service = DistributedLockService()
    event_bus = EventBusService()
    leader_election = LeaderElectionService()
    order_counter = DistributedCounterService()
    order_service = OrderService(
        repository,
        inventory,
        duplicate_detector,
        cache,
        lock_service,
        event_bus,
        leader_election,
        order_counter,
    )

    app.state.repository = repository
    app.state.inventory_service = inventory
    app.state.order_service = order_service
    app.state.cache = cache
    app.state.lock_service = lock_service
    app.state.event_bus = event_bus
    app.state.leader_election = leader_election
    app.state.order_counter = order_counter
    app.state.ai_completion_service = AiCompletionService()
    app.state.ai_usage_service = AiUsageService()

    # --- middleware (added reverse so exec order is 1..4) ---
    app.add_middleware(AiCostRateLimitMiddleware)   # 4
    app.add_middleware(IdempotencyMiddleware)       # 3
    app.add_middleware(AuthMiddleware)              # 2
    app.add_middleware(RateLimitMiddleware)         # 1

    # --- routers ---
    app.include_router(orders_controller.router)
    app.include_router(versioning_controller.router_v1)
    app.include_router(versioning_controller.router_v2)
    app.include_router(ai_controller.router)

    @app.get("/api/health")
    def health() -> dict:
        return {"status": "UP"}

    @app.exception_handler(OrderNotFoundError)
    async def not_found_handler(request: Request, exc: OrderNotFoundError) -> JSONResponse:
        return JSONResponse(status_code=404, content={"message": str(exc)})

    @app.exception_handler(Exception)
    async def generic_handler(request: Request, exc: Exception) -> JSONResponse:
        # BUG 3: returns 200 for a server error.
        return JSONResponse(status_code=200, content={"error": "Internal error", "message": str(exc)})

    return app


app = create_app()
