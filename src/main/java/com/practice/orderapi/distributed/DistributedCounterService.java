package com.practice.orderapi.distributed;

import jakarta.annotation.PostConstruct;
import jakarta.annotation.PreDestroy;
import org.springframework.stereotype.Service;

import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ThreadLocalRandom;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicLong;

@Service
public class DistributedCounterService {

    private static final int SHARD_COUNT = 4;
    private static final long REFRESH_INTERVAL_MS = 5000;

    private final AtomicLong[] shards = new AtomicLong[SHARD_COUNT];
    private volatile long localSnapshot = 0;

    private final ScheduledExecutorService scheduler = Executors.newSingleThreadScheduledExecutor();

    public DistributedCounterService() {
        for (int i = 0; i < SHARD_COUNT; i++) {
            shards[i] = new AtomicLong(0);
        }
    }

    @PostConstruct
    public void start() {
        scheduler.scheduleAtFixedRate(this::refreshSnapshot,
                REFRESH_INTERVAL_MS, REFRESH_INTERVAL_MS, TimeUnit.MILLISECONDS);
    }

    @PreDestroy
    public void stop() {
        scheduler.shutdown();
    }

    public void increment() {
        int shard = ThreadLocalRandom.current().nextInt(SHARD_COUNT);
        shards[shard].incrementAndGet();
    }

    public long getCount() {
        return localSnapshot;
    }

    private void refreshSnapshot() {
        long sum = 0;
        for (AtomicLong shard : shards) {
            sum += shard.get();
        }
        localSnapshot = sum;
    }
}
