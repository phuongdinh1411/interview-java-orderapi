package com.practice.orderapi.service;

import org.springframework.stereotype.Service;

import java.util.HashMap;
import java.util.Map;

@Service
public class InventoryService {

    private final Map<String, Integer> stock = new HashMap<>(Map.of(
            "prod-1", 100,
            "prod-2", 50,
            "prod-3", 10,
            "prod-4", 25,
            "prod-flash-1", 5
    ));

    public boolean hasStock(String productId, int quantity) {
        int available = stock.getOrDefault(productId, 0);
        return available >= quantity;
    }

    public boolean reserveStock(String productId, int quantity) {
        int available = stock.getOrDefault(productId, 0);
        if (available >= quantity) {
            stock.put(productId, available - quantity);
            return true;
        }
        return false;
    }

    public int getStock(String productId) {
        return stock.getOrDefault(productId, 0);
    }

    public Map<String, Integer> getAllStock() {
        return stock;
    }
}
