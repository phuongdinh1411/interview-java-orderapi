package com.practice.orderapi.dto;

import com.practice.orderapi.model.Order;
import com.practice.orderapi.model.OrderItem;
import com.practice.orderapi.model.OrderStatus;

import java.math.BigDecimal;
import java.time.LocalDateTime;
import java.util.List;
import java.util.stream.Collectors;

public class OrderResponse {

    private String id;
    private String customerEmail;
    private List<ItemResponse> items;
    private OrderStatus status;
    private BigDecimal totalAmount;
    private LocalDateTime createdAt;
    private LocalDateTime updatedAt;

    public static OrderResponse fromOrder(Order order) {
        OrderResponse response = new OrderResponse();
        response.id = order.getId();
        response.customerEmail = order.getCustomerEmail();
        response.status = order.getStatus();
        response.totalAmount = order.getTotalAmount();
        response.createdAt = order.getCreatedAt();
        response.updatedAt = order.getUpdatedAt();
        if (order.getItems() != null) {
            response.items = order.getItems().stream()
                    .map(ItemResponse::fromItem)
                    .collect(Collectors.toList());
        }
        return response;
    }

    public String getId() {
        return id;
    }

    public String getCustomerEmail() {
        return customerEmail;
    }

    public List<ItemResponse> getItems() {
        return items;
    }

    public OrderStatus getStatus() {
        return status;
    }

    public BigDecimal getTotalAmount() {
        return totalAmount;
    }

    public LocalDateTime getCreatedAt() {
        return createdAt;
    }

    public LocalDateTime getUpdatedAt() {
        return updatedAt;
    }

    public static class ItemResponse {
        private String productId;
        private String productName;
        private int quantity;
        private BigDecimal unitPrice;
        private BigDecimal subtotal;

        public static ItemResponse fromItem(OrderItem item) {
            ItemResponse response = new ItemResponse();
            response.productId = item.getProductId();
            response.productName = item.getProductName();
            response.quantity = item.getQuantity();
            response.unitPrice = item.getUnitPrice();
            response.subtotal = item.getSubtotal();
            return response;
        }

        public String getProductId() {
            return productId;
        }

        public String getProductName() {
            return productName;
        }

        public int getQuantity() {
            return quantity;
        }

        public BigDecimal getUnitPrice() {
            return unitPrice;
        }

        public BigDecimal getSubtotal() {
            return subtotal;
        }
    }
}
