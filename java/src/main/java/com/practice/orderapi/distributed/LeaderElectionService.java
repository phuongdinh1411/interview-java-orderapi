package com.practice.orderapi.distributed;

import jakarta.annotation.PostConstruct;
import jakarta.annotation.PreDestroy;
import org.springframework.stereotype.Service;

import java.util.UUID;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;

@Service
public class LeaderElectionService {

    private static final long HEARTBEAT_INTERVAL_MS = 3000;
    private static final long ELECTION_TIMEOUT_MS = 5000;

    private final String localNodeId = UUID.randomUUID().toString().substring(0, 8);
    private volatile String currentLeaderId = null;
    private volatile long lastHeartbeatMs = System.currentTimeMillis();
    private volatile boolean isCurrentNodeLeader = false;

    private final ScheduledExecutorService scheduler = Executors.newSingleThreadScheduledExecutor();

    @PostConstruct
    public void start() {
        scheduler.scheduleAtFixedRate(this::heartbeatCheck, 1000, HEARTBEAT_INTERVAL_MS, TimeUnit.MILLISECONDS);
    }

    @PreDestroy
    public void stop() {
        scheduler.shutdown();
    }

    public boolean isLeader() {
        return isCurrentNodeLeader;
    }

    public String getLeaderId() {
        return currentLeaderId != null ? currentLeaderId : "none";
    }

    public String getLocalNodeId() {
        return localNodeId;
    }

    private void heartbeatCheck() {
        long now = System.currentTimeMillis();

        if (isCurrentNodeLeader) {
            lastHeartbeatMs = now;
            return;
        }

        if (currentLeaderId == null || (now - lastHeartbeatMs) > ELECTION_TIMEOUT_MS) {
            currentLeaderId = localNodeId;
            isCurrentNodeLeader = true;
            lastHeartbeatMs = now;
        }
    }
}
