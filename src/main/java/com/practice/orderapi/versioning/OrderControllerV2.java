package com.practice.orderapi.versioning;

import com.practice.orderapi.model.Order;
import com.practice.orderapi.model.OrderStatus;
import com.practice.orderapi.exception.OrderNotFoundException;
import com.practice.orderapi.repository.OrderRepository;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PathVariable;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;

import java.math.BigDecimal;
import java.time.LocalDateTime;
import java.util.List;
import java.util.stream.Collectors;

@RestController
@RequestMapping("/api/v2/orders")
public class OrderControllerV2 {

    private final OrderRepository orderRepository;

    public OrderControllerV2(OrderRepository orderRepository) {
        this.orderRepository = orderRepository;
    }

    @GetMapping
    public ResponseEntity<List<OrderResponseV2>> getAllOrders() {
        List<OrderResponseV2> orders = orderRepository.findAll().stream()
                .map(OrderResponseV2::fromOrder)
                .collect(Collectors.toList());
        return ResponseEntity.ok(orders);
    }

    @GetMapping("/{id}")
    public ResponseEntity<OrderResponseV2> getOrderById(@PathVariable String id) {
        Order order = orderRepository.findById(id)
                .orElseThrow(() -> new OrderNotFoundException("Order not found: " + id));
        return ResponseEntity.ok(OrderResponseV2.fromOrder(order));
    }

    public static class OrderResponseV2 {
        private String id;
        private String email;          // was "customerEmail" in v1
        private OrderStatus status;
        private BigDecimal total;       // was "totalAmount" in v1
        private int itemCount;          // summary instead of full items
        private LocalDateTime createdAt;

        public static OrderResponseV2 fromOrder(Order order) {
            OrderResponseV2 v2 = new OrderResponseV2();
            v2.id = order.getId();
            v2.email = order.getCustomerEmail();
            v2.status = order.getStatus();
            v2.total = order.getTotalAmount();
            v2.itemCount = order.getItems() != null ? order.getItems().size() : 0;
            v2.createdAt = order.getCreatedAt();
            return v2;
        }

        public String getId() { return id; }
        public String getEmail() { return email; }
        public OrderStatus getStatus() { return status; }
        public BigDecimal getTotal() { return total; }
        public int getItemCount() { return itemCount; }
        public LocalDateTime getCreatedAt() { return createdAt; }
    }
}
