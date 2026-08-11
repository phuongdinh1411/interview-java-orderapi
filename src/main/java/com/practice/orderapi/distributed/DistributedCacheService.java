package com.practice.orderapi.distributed;

import org.springframework.stereotype.Service;

import java.util.Optional;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

@Service
public class DistributedCacheService {

    private static final long PROPAGATION_DELAY_MS = 500;
    private static final long CACHE_TTL_MS = 10_000;

    private final ConcurrentHashMap<String, CacheEntry> sharedStore = new ConcurrentHashMap<>();
    private final ExecutorService propagationExecutor = Executors.newFixedThreadPool(2);

    public Optional<Object> get(String key) {
        CacheEntry entry = sharedStore.get(key);
        if (entry == null) {
            return Optional.empty();
        }
        if (System.currentTimeMillis() - entry.createdAt > CACHE_TTL_MS) {
            sharedStore.remove(key);
            return Optional.empty();
        }
        return Optional.of(entry.value);
    }

    public void put(String key, Object value) {
        CacheEntry entry = new CacheEntry(value, System.currentTimeMillis());
        propagationExecutor.submit(() -> {
            try {
                Thread.sleep(PROPAGATION_DELAY_MS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            sharedStore.put(key, entry);
        });
    }

    public void invalidate(String key) {
        propagationExecutor.submit(() -> {
            try {
                Thread.sleep(PROPAGATION_DELAY_MS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            sharedStore.remove(key);
        });
    }

    private static class CacheEntry {
        final Object value;
        final long createdAt;

        CacheEntry(Object value, long createdAt) {
            this.value = value;
            this.createdAt = createdAt;
        }
    }
}
