package com.practice.orderapi.service;

import org.springframework.stereotype.Service;

import java.util.HashMap;
import java.util.Map;

@Service
public class DuplicateOrderDetector {

    private static final long DEDUP_WINDOW_MS = 5_000;

    private final Map<String, Long> recentOrders = new HashMap<>();

    public boolean isDuplicate(String customerEmail, String productId) {
        String key = customerEmail + ":" + productId;
        Long lastOrderTime = recentOrders.get(key);

        if (lastOrderTime != null) {
            long elapsed = System.currentTimeMillis() - lastOrderTime;
            if (elapsed < DEDUP_WINDOW_MS) {
                return true;
            }
        }

        recentOrders.put(key, System.currentTimeMillis());
        return false;
    }

    public void clear() {
        recentOrders.clear();
    }
}
