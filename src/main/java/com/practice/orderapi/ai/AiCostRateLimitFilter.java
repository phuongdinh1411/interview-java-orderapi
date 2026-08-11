package com.practice.orderapi.ai;

import jakarta.servlet.*;
import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletResponse;
import org.springframework.core.annotation.Order;
import org.springframework.stereotype.Component;

import java.io.IOException;
import java.util.concurrent.ConcurrentHashMap;

@Component
@Order(4)
public class AiCostRateLimitFilter implements Filter {

    private static final double DEFAULT_HOURLY_BUDGET = 10.0;
    private static final long WINDOW_MS = 3_600_000;
    private static final int ESTIMATED_TOKENS_PER_REQUEST = 750;

    private final ConcurrentHashMap<String, Double> remainingBudgets = new ConcurrentHashMap<>();
    private volatile long windowStart = System.currentTimeMillis();

    @Override
    public void doFilter(ServletRequest request, ServletResponse response, FilterChain chain)
            throws IOException, ServletException {

        HttpServletRequest httpRequest = (HttpServletRequest) request;
        HttpServletResponse httpResponse = (HttpServletResponse) response;

        if (!httpRequest.getRequestURI().startsWith("/api/ai/completions")) {
            chain.doFilter(request, response);
            return;
        }

        String tenantId = (String) httpRequest.getAttribute("tenantId");
        if (tenantId == null) {
            chain.doFilter(request, response);
            return;
        }

        long now = System.currentTimeMillis();
        if (now - windowStart > WINDOW_MS) {
            windowStart = now;
            remainingBudgets.clear();
        }

        double estimatedCost = ESTIMATED_TOKENS_PER_REQUEST * 0.00003;

        double remaining = remainingBudgets.getOrDefault(tenantId, DEFAULT_HOURLY_BUDGET);

        if (remaining < estimatedCost) {
            httpResponse.setStatus(429);
            httpResponse.setContentType("application/json");
            httpResponse.getWriter().write(String.format(
                    "{\"error\":\"Budget Exceeded\",\"message\":\"Hourly cost limit reached. " +
                    "Remaining: $%.6f, Required: $%.6f\"}", remaining, estimatedCost));
            return;
        }

        remainingBudgets.put(tenantId, remaining - estimatedCost);

        chain.doFilter(request, response);
    }
}
