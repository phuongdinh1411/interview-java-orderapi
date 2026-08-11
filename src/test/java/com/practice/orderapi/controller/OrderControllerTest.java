package com.practice.orderapi.controller;

import com.fasterxml.jackson.databind.ObjectMapper;
import com.practice.orderapi.distributed.DistributedCounterService;
import com.practice.orderapi.distributed.LeaderElectionService;
import com.practice.orderapi.dto.CreateOrderRequest;
import com.practice.orderapi.dto.OrderResponse;
import com.practice.orderapi.exception.OrderNotFoundException;
import com.practice.orderapi.model.OrderStatus;
import com.practice.orderapi.service.InventoryService;
import com.practice.orderapi.service.OrderService;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.autoconfigure.web.servlet.WebMvcTest;
import org.springframework.boot.test.mock.mockito.MockBean;
import org.springframework.context.annotation.ComponentScan;
import org.springframework.context.annotation.FilterType;
import org.springframework.http.MediaType;
import org.springframework.test.web.servlet.MockMvc;

import java.math.BigDecimal;
import java.time.LocalDateTime;
import java.util.List;

import static org.mockito.ArgumentMatchers.any;
import static org.mockito.Mockito.when;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.get;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.post;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.*;

@WebMvcTest(value = OrderController.class,
        excludeFilters = @ComponentScan.Filter(type = FilterType.ASSIGNABLE_TYPE,
                classes = {com.practice.orderapi.filter.AuthFilter.class,
                           com.practice.orderapi.filter.RateLimitFilter.class,
                           com.practice.orderapi.filter.IdempotencyFilter.class,
                           com.practice.orderapi.ai.AiCostRateLimitFilter.class}))
class OrderControllerTest {

    @Autowired
    private MockMvc mockMvc;

    @MockBean
    private OrderService orderService;

    @MockBean
    private InventoryService inventoryService;

    @MockBean
    private DistributedCounterService orderCounter;

    @MockBean
    private LeaderElectionService leaderElection;

    @Autowired
    private ObjectMapper objectMapper;

    @Test
    void getAllOrders_returnsOrderList() throws Exception {
        OrderResponse response = createSampleResponse();
        when(orderService.getAllOrders()).thenReturn(List.of(response));

        mockMvc.perform(get("/api/orders"))
                .andExpect(status().isOk())
                .andExpect(jsonPath("$").isArray())
                .andExpect(jsonPath("$.length()").value(1));
    }

    @Test
    void getOrderById_existingOrder_returnsOrder() throws Exception {
        OrderResponse response = createSampleResponse();
        when(orderService.getOrderById("ord-001")).thenReturn(response);

        mockMvc.perform(get("/api/orders/ord-001"))
                .andExpect(status().isOk())
                .andExpect(jsonPath("$.id").value("ord-001"))
                .andExpect(jsonPath("$.customerEmail").value("test@example.com"));
    }

    @Test
    void getOrderById_nonExistingOrder_returns404() throws Exception {
        when(orderService.getOrderById("ord-999"))
                .thenThrow(new OrderNotFoundException("Order not found: ord-999"));

        mockMvc.perform(get("/api/orders/ord-999"))
                .andExpect(status().isNotFound())
                .andExpect(jsonPath("$.message").value("Order not found: ord-999"));
    }

    @Test
    void createOrder_validRequest_returnsCreated() throws Exception {
        OrderResponse response = createSampleResponse();
        when(orderService.createOrder(any(CreateOrderRequest.class))).thenReturn(response);

        String requestBody = """
                {
                    "customer_email": "test@example.com",
                    "items": [
                        {
                            "product_id": "prod-1",
                            "product_name": "Test Product",
                            "quantity": 2,
                            "unit_price": 29.99
                        }
                    ]
                }
                """;

        mockMvc.perform(post("/api/orders")
                        .contentType(MediaType.APPLICATION_JSON)
                        .content(requestBody))
                .andExpect(status().isCreated())
                .andExpect(jsonPath("$.id").value("ord-001"));
    }

    private OrderResponse createSampleResponse() {
        OrderResponse response = new OrderResponse();
        try {
            var idField = OrderResponse.class.getDeclaredField("id");
            idField.setAccessible(true);
            idField.set(response, "ord-001");

            var emailField = OrderResponse.class.getDeclaredField("customerEmail");
            emailField.setAccessible(true);
            emailField.set(response, "test@example.com");

            var statusField = OrderResponse.class.getDeclaredField("status");
            statusField.setAccessible(true);
            statusField.set(response, OrderStatus.PENDING);

            var totalField = OrderResponse.class.getDeclaredField("totalAmount");
            totalField.setAccessible(true);
            totalField.set(response, new BigDecimal("59.98"));

            var createdField = OrderResponse.class.getDeclaredField("createdAt");
            createdField.setAccessible(true);
            createdField.set(response, LocalDateTime.of(2024, 1, 15, 10, 30, 0));
        } catch (Exception e) {
            throw new RuntimeException(e);
        }
        return response;
    }
}
