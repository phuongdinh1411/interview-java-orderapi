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
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.mockito.InjectMocks;
import org.mockito.Mock;
import org.mockito.junit.jupiter.MockitoExtension;

import java.math.BigDecimal;
import java.time.LocalDateTime;
import java.util.List;
import java.util.Optional;

import static org.junit.jupiter.api.Assertions.*;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyString;
import static org.mockito.Mockito.when;

@ExtendWith(MockitoExtension.class)
class OrderServiceTest {

    @Mock
    private OrderRepository orderRepository;

    @Mock
    private InventoryService inventoryService;

    @Mock
    private DuplicateOrderDetector duplicateDetector;

    @Mock
    private DistributedCacheService distributedCache;

    @Mock
    private DistributedLockService lockService;

    @Mock
    private EventBusService eventBus;

    @Mock
    private LeaderElectionService leaderElection;

    @Mock
    private DistributedCounterService orderCounter;

    @InjectMocks
    private OrderService orderService;

    private Order sampleOrder;

    @BeforeEach
    void setUp() {
        sampleOrder = new Order(
                "ord-001",
                "test@example.com",
                List.of(new OrderItem("prod-1", "Test Product", 2, new BigDecimal("29.99"))),
                OrderStatus.PENDING,
                LocalDateTime.of(2024, 1, 15, 10, 30, 0),
                LocalDateTime.of(2024, 1, 15, 10, 30, 0)
        );
    }

    @Test
    void getAllOrders_returnsMappedResponses() {
        when(orderRepository.findAll()).thenReturn(List.of(sampleOrder));

        List<OrderResponse> results = orderService.getAllOrders();

        assertEquals(1, results.size());
    }

    @Test
    void getOrderById_existingId_returnsOrder() {
        when(orderRepository.findById("ord-001")).thenReturn(Optional.of(sampleOrder));
        when(distributedCache.get(anyString())).thenReturn(Optional.empty());

        OrderResponse result = orderService.getOrderById("ord-001");

        assertNotNull(result);
        assertEquals("ord-001", result.getId());
    }

    @Test
    void getOrderById_nonExistingId_throwsException() {
        when(orderRepository.findById("ord-999")).thenReturn(Optional.empty());
        when(distributedCache.get(anyString())).thenReturn(Optional.empty());

        assertThrows(OrderNotFoundException.class, () -> {
            orderService.getOrderById("ord-999");
        });
    }

    @Test
    void createOrder_validRequest_savesAndReturns() {
        when(orderRepository.save(any(Order.class))).thenAnswer(invocation -> invocation.getArgument(0));
        when(inventoryService.hasStock(any(), any(Integer.class))).thenReturn(true);
        when(inventoryService.reserveStock(any(), any(Integer.class))).thenReturn(true);
        when(duplicateDetector.isDuplicate(any(), any())).thenReturn(false);
        when(lockService.acquireLock(anyString())).thenReturn(true);

        CreateOrderRequest request = new CreateOrderRequest();
        try {
            var emailField = CreateOrderRequest.class.getDeclaredField("customerEmail");
            emailField.setAccessible(true);
            emailField.set(request, "new@example.com");

            var itemsField = CreateOrderRequest.class.getDeclaredField("items");
            itemsField.setAccessible(true);

            CreateOrderRequest.OrderItemRequest itemReq = new CreateOrderRequest.OrderItemRequest();
            var pidField = CreateOrderRequest.OrderItemRequest.class.getDeclaredField("productId");
            pidField.setAccessible(true);
            pidField.set(itemReq, "prod-1");

            var pnameField = CreateOrderRequest.OrderItemRequest.class.getDeclaredField("productName");
            pnameField.setAccessible(true);
            pnameField.set(itemReq, "Test");

            var qtyField = CreateOrderRequest.OrderItemRequest.class.getDeclaredField("quantity");
            qtyField.setAccessible(true);
            qtyField.set(itemReq, 1);

            var priceField = CreateOrderRequest.OrderItemRequest.class.getDeclaredField("unitPrice");
            priceField.setAccessible(true);
            priceField.set(itemReq, new BigDecimal("10.00"));

            itemsField.set(request, List.of(itemReq));
        } catch (Exception e) {
            throw new RuntimeException(e);
        }

        OrderResponse result = orderService.createOrder(request);

        assertNotNull(result);
        assertNotNull(result.getId());
        assertEquals("new@example.com", result.getCustomerEmail());
    }

}
