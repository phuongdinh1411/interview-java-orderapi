package com.practice.orderapi.distributed;

import jakarta.annotation.PostConstruct;
import jakarta.annotation.PreDestroy;
import org.springframework.stereotype.Service;

import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;

@Service
public class DistributedLockService {

    private static final long LOCK_TTL_MS = 2000;

    private final ConcurrentHashMap<String, LockEntry> locks = new ConcurrentHashMap<>();
    private final ScheduledExecutorService cleanupExecutor = Executors.newSingleThreadScheduledExecutor();

    @PostConstruct
    public void start() {
        cleanupExecutor.scheduleAtFixedRate(this::expireLocks, 500, 500, TimeUnit.MILLISECONDS);
    }

    @PreDestroy
    public void stop() {
        cleanupExecutor.shutdown();
    }

    public boolean acquireLock(String resourceKey) {
        String ownerId = Thread.currentThread().getName();
        LockEntry entry = new LockEntry(ownerId, System.currentTimeMillis(), LOCK_TTL_MS);
        return locks.putIfAbsent(resourceKey, entry) == null;
    }

    public void releaseLock(String resourceKey) {
        locks.remove(resourceKey);
    }

    public boolean isLocked(String resourceKey) {
        return locks.containsKey(resourceKey);
    }

    private void expireLocks() {
        long now = System.currentTimeMillis();
        locks.entrySet().removeIf(entry -> {
            LockEntry lock = entry.getValue();
            return (now - lock.acquiredAt) > lock.ttlMs;
        });
    }

    private static class LockEntry {
        final String ownerId;
        final long acquiredAt;
        final long ttlMs;

        LockEntry(String ownerId, long acquiredAt, long ttlMs) {
            this.ownerId = ownerId;
            this.acquiredAt = acquiredAt;
            this.ttlMs = ttlMs;
        }
    }
}
