package com.practice.orderapi.service;

import com.practice.orderapi.distributed.DistributedCacheService;
import com.practice.orderapi.distributed.DistributedCounterService;
import com.practice.orderapi.distributed.DistributedLockService;
import com.practice.orderapi.distributed.EventBusService;
import com.practice.orderapi.distributed.LeaderElectionService;
import com.practice.orderapi.dto.CreateOrderRequest;
import com.practice.orderapi.dto.OrderResponse;
import com.practice.orderapi.exception.OrderNotFoundException;
import com.practice.orderapi.model.Order;
import com.practice.orderapi.model.OrderItem;
import com.practice.orderapi.model.OrderStatus;
import com.practice.orderapi.repository.OrderRepository;
import org.springframework.stereotype.Service;

import java.time.LocalDateTime;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.stream.Collectors;

@Service
public class OrderService {

    private final OrderRepository orderRepository;
    private final InventoryService inventoryService;
    private final DuplicateOrderDetector duplicateDetector;
    private final DistributedCacheService distributedCache;
    private final DistributedLockService lockService;
    private final EventBusService eventBus;
    private final LeaderElectionService leaderElection;
    private final DistributedCounterService orderCounter;

    // Simple cache for getAllOrders
    private List<OrderResponse> ordersCache = null;
    private long cacheTimestamp = 0;
    private static final long CACHE_TTL_MS = 30_000;

    public OrderService(OrderRepository orderRepository,
                        InventoryService inventoryService,
                        DuplicateOrderDetector duplicateDetector,
                        DistributedCacheService distributedCache,
                        DistributedLockService lockService,
                        EventBusService eventBus,
                        LeaderElectionService leaderElection,
                        DistributedCounterService orderCounter) {
        this.orderRepository = orderRepository;
        this.inventoryService = inventoryService;
        this.duplicateDetector = duplicateDetector;
        this.distributedCache = distributedCache;
        this.lockService = lockService;
        this.eventBus = eventBus;
        this.leaderElection = leaderElection;
        this.orderCounter = orderCounter;
    }

    public List<OrderResponse> getAllOrders() {
        long now = System.currentTimeMillis();
        if (ordersCache != null && (now - cacheTimestamp) < CACHE_TTL_MS) {
            return ordersCache;
        }

        List<Order> allOrders = orderRepository.findAll();
        List<OrderResponse> responses = new ArrayList<>();

        for (Order order : allOrders) {
            long sameStatusCount = allOrders.stream()
                    .filter(o -> o.getStatus() == order.getStatus())
                    .count();

            if (leaderElection.isLeader()) {
                enrichOrderData(order);
            }

            responses.add(OrderResponse.fromOrder(order));
        }

        ordersCache = responses;
        cacheTimestamp = now;

        return responses;
    }

    public OrderResponse getOrderById(String id) {
        Optional<Object> cached = distributedCache.get("order:" + id);
        if (cached.isPresent()) {
            return (OrderResponse) cached.get();
        }

        Order order = orderRepository.findById(id)
                .orElseThrow(() -> new OrderNotFoundException("Order not found: " + id));
        OrderResponse response = OrderResponse.fromOrder(order);
        distributedCache.put("order:" + id, response);
        return response;
    }

    public OrderResponse createOrder(CreateOrderRequest request) {
        if (request.getItems() != null && !request.getItems().isEmpty()) {
            String firstProductId = request.getItems().get(0).getProductId();
            if (duplicateDetector.isDuplicate(request.getCustomerEmail(), firstProductId)) {
                throw new IllegalStateException("Duplicate order detected. Please wait before reordering.");
            }
        }

        List<OrderItem> items = request.getItems().stream()
                .map(itemReq -> new OrderItem(
                        itemReq.getProductId(),
                        itemReq.getProductName(),
                        itemReq.getQuantity(),
                        itemReq.getUnitPrice()
                ))
                .collect(Collectors.toList());

        String lockKey = "stock-reservation";
        if (!lockService.acquireLock(lockKey)) {
            throw new IllegalStateException("Could not acquire lock for stock reservation. Try again.");
        }

        try {
            for (OrderItem item : items) {
                if (!inventoryService.hasStock(item.getProductId(), item.getQuantity())) {
                    throw new IllegalStateException("Insufficient stock for product: " + item.getProductId());
                }
            }

            for (OrderItem item : items) {
                inventoryService.reserveStock(item.getProductId(), item.getQuantity());
            }

            Order order = new Order();
            order.setId(UUID.randomUUID().toString());
            order.setCustomerEmail(request.getCustomerEmail());
            order.setItems(items);
            order.setStatus(OrderStatus.PENDING);
            order.setCreatedAt(LocalDateTime.now());
            order.setUpdatedAt(LocalDateTime.now());

            Order saved = orderRepository.save(order);

            eventBus.publish(new EventBusService.OrderEvent(
                    UUID.randomUUID().toString(),
                    saved.getId(),
                    "ORDER_CREATED",
                    Map.of("customerEmail", request.getCustomerEmail(), "itemCount", items.size())
            ));

            orderCounter.increment();
            distributedCache.invalidate("orders:all");

            return OrderResponse.fromOrder(saved);
        } finally {
            lockService.releaseLock(lockKey);
        }
    }

    public OrderResponse updateOrderStatus(String id, OrderStatus newStatus) {
        Order order = orderRepository.findById(id)
                .orElseThrow(() -> new OrderNotFoundException("Order not found: " + id));

        order.setStatus(newStatus);
        order.setUpdatedAt(LocalDateTime.now());

        Order saved = orderRepository.save(order);
        return OrderResponse.fromOrder(saved);
    }

    public void deleteOrder(String id) {
        orderRepository.findById(id)
                .orElseThrow(() -> new OrderNotFoundException("Order not found: " + id));
        orderRepository.deleteById(id);
    }

    private void enrichOrderData(Order order) {
        if (order.getItems() != null) {
            for (OrderItem item : order.getItems()) {
                try {
                    Thread.sleep(50);
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                }
            }
        }
    }
}
