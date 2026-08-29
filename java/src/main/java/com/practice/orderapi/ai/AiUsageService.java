package com.practice.orderapi.ai;

import org.springframework.stereotype.Service;

import java.util.HashMap;
import java.util.Map;

@Service
public class AiUsageService {

    private static final Map<String, Double> MODEL_COSTS = Map.of(
            "gpt-4", 0.00003,
            "gpt-3.5-turbo", 0.000002,
            "claude-3-opus", 0.000015,
            "claude-3-sonnet", 0.000003
    );

    private static final Map<String, Double> TENANT_BUDGETS = Map.of(
            "acme", 100.0,
            "globex", 50.0
    );

    private final Map<String, Long> tokenUsage = new HashMap<>();
    private final Map<String, Double> tenantSpend = new HashMap<>();

    public void recordUsage(String tenantId, String model, int tokens) {
        long current = tokenUsage.getOrDefault(tenantId, 0L);
        tokenUsage.put(tenantId, current + tokens);

        double cost = tokens * MODEL_COSTS.getOrDefault(model, 0.00003);
        double currentSpend = tenantSpend.getOrDefault(tenantId, 0.0);
        tenantSpend.put(tenantId, currentSpend + cost);
    }

    public boolean canAfford(String tenantId, String model, int estimatedTokens) {
        double cost = estimatedTokens * MODEL_COSTS.getOrDefault(model, 0.00003);
        double remaining = getRemainingBudget(tenantId);
        return remaining >= cost;
    }

    public double getRemainingBudget(String tenantId) {
        double spent = tenantSpend.getOrDefault(tenantId, 0.0);
        double budget = TENANT_BUDGETS.getOrDefault(tenantId, 0.0);
        return budget - spent;
    }

    public Map<String, Long> getUsageByTenant() {
        return tokenUsage;
    }

    public Map<String, Double> getSpendByTenant() {
        return tenantSpend;
    }

    public double getModelCost(String model) {
        return MODEL_COSTS.getOrDefault(model, 0.00003);
    }
}
