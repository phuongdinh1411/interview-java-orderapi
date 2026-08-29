package com.practice.orderapi.repository;

import com.practice.orderapi.model.Order;
import com.practice.orderapi.model.OrderItem;
import com.practice.orderapi.model.OrderStatus;
import org.springframework.stereotype.Repository;

import jakarta.annotation.PostConstruct;
import java.math.BigDecimal;
import java.time.LocalDateTime;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;
import java.util.stream.Collectors;

@Repository
public class OrderRepository {

    private final Map<String, Order> orders = new ConcurrentHashMap<>();

    @PostConstruct
    public void init() {
        Order order1 = new Order(
                "ord-001",
                "alice@example.com",
                List.of(
                        new OrderItem("prod-1", "Wireless Mouse", 2, new BigDecimal("29.99")),
                        new OrderItem("prod-2", "USB-C Cable", 3, new BigDecimal("12.50"))
                ),
                OrderStatus.CONFIRMED,
                LocalDateTime.of(2024, 1, 15, 10, 30, 0),
                LocalDateTime.of(2024, 1, 15, 11, 0, 0)
        );
        order1.setTenantId("acme");

        Order order2 = new Order(
                "ord-002",
                "bob@example.com",
                List.of(
                        new OrderItem("prod-3", "Mechanical Keyboard", 1, new BigDecimal("89.99")),
                        new OrderItem("prod-4", "Monitor Stand", 1, new BigDecimal("45.00"))
                ),
                OrderStatus.SHIPPED,
                LocalDateTime.of(2024, 1, 16, 14, 0, 0),
                LocalDateTime.of(2024, 1, 17, 9, 15, 0)
        );
        order2.setTenantId("globex");

        Order order3 = new Order(
                "ord-003",
                "carol@example.com",
                List.of(
                        new OrderItem("prod-1", "Wireless Mouse", 1, new BigDecimal("29.99"))
                ),
                OrderStatus.PENDING,
                LocalDateTime.of(2024, 1, 18, 8, 0, 0),
                LocalDateTime.of(2024, 1, 18, 8, 0, 0)
        );
        order3.setTenantId("acme");

        orders.put(order1.getId(), order1);
        orders.put(order2.getId(), order2);
        orders.put(order3.getId(), order3);
    }

    public List<Order> findAll() {
        return new ArrayList<>(orders.values());
    }

    public List<Order> findAllByTenantId(String tenantId) {
        return orders.values().stream()
                .filter(o -> tenantId.equals(o.getTenantId()))
                .collect(Collectors.toList());
    }

    public Optional<Order> findById(String id) {
        return Optional.ofNullable(orders.get(id));
    }

    public Order save(Order order) {
        orders.put(order.getId(), order);
        return order;
    }

    public void deleteById(String id) {
        orders.remove(id);
    }

    public long count() {
        return orders.size();
    }
}
