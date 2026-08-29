//! Shared application state (analog of Spring singletons).
use std::sync::Arc;

use crate::ai::completion::AiCompletionService;
use crate::ai::usage::AiUsageService;
use crate::distributed::cache::DistributedCache;
use crate::distributed::counter::DistributedCounter;
use crate::distributed::eventbus::EventBus;
use crate::distributed::leader::LeaderElection;
use crate::distributed::lock::DistributedLock;
use crate::middleware::ai_cost::AiCostState;
use crate::middleware::idempotency::IdempotencyState;
use crate::middleware::rate_limit::RateLimitState;
use crate::repository::OrderRepository;
use crate::services::duplicate_detector::DuplicateOrderDetector;
use crate::services::inventory::InventoryService;
use crate::services::order::OrderService;

#[derive(Clone)]
pub struct AppState {
    pub repository: Arc<OrderRepository>,
    pub inventory: Arc<InventoryService>,
    pub duplicate_detector: Arc<DuplicateOrderDetector>,
    pub order_service: Arc<OrderService>,
    pub usage: Arc<AiUsageService>,
    pub completion: Arc<AiCompletionService>,
    pub cache: Arc<DistributedCache>,
    pub counter: Arc<DistributedCounter>,
    pub lock: Arc<DistributedLock>,
    pub event_bus: Arc<EventBus>,
    pub leader: Arc<LeaderElection>,
    pub rate_limit: Arc<RateLimitState>,
    pub idempotency: Arc<IdempotencyState>,
    pub ai_cost: Arc<AiCostState>,
}

impl AppState {
    pub fn new() -> Self {
        let counter = DistributedCounter::new();
        let lock = DistributedLock::new();
        let leader = LeaderElection::new();
        counter.start();
        lock.start();
        leader.start();

        AppState {
            repository: Arc::new(OrderRepository::new()),
            inventory: Arc::new(InventoryService::new()),
            duplicate_detector: Arc::new(DuplicateOrderDetector::new()),
            order_service: Arc::new(OrderService::new()),
            usage: Arc::new(AiUsageService::new()),
            completion: Arc::new(AiCompletionService::new()),
            cache: DistributedCache::new(),
            counter,
            lock,
            event_bus: EventBus::new(),
            leader,
            rate_limit: Arc::new(RateLimitState::new()),
            idempotency: Arc::new(IdempotencyState::new()),
            ai_cost: Arc::new(AiCostState::new()),
        }
    }
}
