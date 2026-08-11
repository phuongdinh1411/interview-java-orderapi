package com.practice.orderapi.controller;

import com.practice.orderapi.distributed.DistributedCounterService;
import com.practice.orderapi.distributed.LeaderElectionService;
import com.practice.orderapi.dto.CreateOrderRequest;
import com.practice.orderapi.dto.OrderResponse;
import com.practice.orderapi.dto.UpdateStatusRequest;
import com.practice.orderapi.service.InventoryService;
import com.practice.orderapi.service.OrderService;
import org.springframework.http.HttpStatus;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.*;

import java.util.List;
import java.util.Map;

@RestController
@RequestMapping("/api/orders")
public class OrderController {

    private final OrderService orderService;
    private final InventoryService inventoryService;
    private final DistributedCounterService orderCounter;
    private final LeaderElectionService leaderElection;

    public OrderController(OrderService orderService,
                           InventoryService inventoryService,
                           DistributedCounterService orderCounter,
                           LeaderElectionService leaderElection) {
        this.orderService = orderService;
        this.inventoryService = inventoryService;
        this.orderCounter = orderCounter;
        this.leaderElection = leaderElection;
    }

    @GetMapping
    public ResponseEntity<List<OrderResponse>> getAllOrders() {
        List<OrderResponse> orders = orderService.getAllOrders();
        return ResponseEntity.ok(orders);
    }

    @GetMapping("/{id}")
    public ResponseEntity<OrderResponse> getOrderById(@PathVariable String id) {
        OrderResponse order = orderService.getOrderById(id);
        return ResponseEntity.ok(order);
    }

    @PostMapping
    public ResponseEntity<OrderResponse> createOrder(@RequestBody CreateOrderRequest request) {
        OrderResponse created = orderService.createOrder(request);
        return ResponseEntity.status(HttpStatus.CREATED).body(created);
    }

    @PutMapping("/{id}/status")
    public ResponseEntity<OrderResponse> updateStatus(@PathVariable String id,
                                                      @RequestBody UpdateStatusRequest request) {
        OrderResponse updated = orderService.updateOrderStatus(id, request.getStatus());
        return ResponseEntity.ok(updated);
    }

    @DeleteMapping("/{id}")
    public ResponseEntity<Map<String, String>> deleteOrder(@PathVariable String id) {
        orderService.deleteOrder(id);
        return ResponseEntity.ok(Map.of("message", "Order deleted", "id", id));
    }

    @GetMapping("/stock/{productId}")
    public ResponseEntity<Map<String, Object>> getStock(@PathVariable String productId) {
        int available = inventoryService.getStock(productId);
        return ResponseEntity.ok(Map.of("productId", productId, "available", available));
    }

    @GetMapping("/count")
    public ResponseEntity<Map<String, Object>> getOrderCount() {
        long count = orderCounter.getCount();
        return ResponseEntity.ok(Map.of("count", count, "note", "eventually consistent"));
    }

    @GetMapping("/leader")
    public ResponseEntity<Map<String, Object>> getLeaderInfo() {
        return ResponseEntity.ok(Map.of(
                "leaderId", leaderElection.getLeaderId(),
                "localNodeId", leaderElection.getLocalNodeId(),
                "isThisNodeLeader", leaderElection.isLeader()
        ));
    }
}
