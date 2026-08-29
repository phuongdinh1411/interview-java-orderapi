package com.practice.orderapi.filter;

import jakarta.servlet.*;
import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletResponse;
import org.springframework.core.annotation.Order;
import org.springframework.stereotype.Component;

import java.io.IOException;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

@Component
@Order(3)
public class IdempotencyFilter implements Filter {

    private static final String IDEMPOTENCY_HEADER = "Idempotency-Key";

    // Stores idempotency key -> cached response body
    private final Map<String, String> processedKeys = new ConcurrentHashMap<>();

    @Override
    public void doFilter(ServletRequest request, ServletResponse response, FilterChain chain)
            throws IOException, ServletException {

        HttpServletRequest httpRequest = (HttpServletRequest) request;
        HttpServletResponse httpResponse = (HttpServletResponse) response;

        if (!"POST".equalsIgnoreCase(httpRequest.getMethod())) {
            chain.doFilter(request, response);
            return;
        }

        String idempotencyKey = httpRequest.getHeader(IDEMPOTENCY_HEADER);

        if (idempotencyKey == null || idempotencyKey.isBlank()) {
            chain.doFilter(request, response);
            return;
        }

        if (processedKeys.containsKey(idempotencyKey)) {
            httpResponse.setStatus(200);
            httpResponse.setContentType("application/json");
            httpResponse.getWriter().write(processedKeys.get(idempotencyKey));
            return;
        }

        // Process the request
        CachedResponseWrapper responseWrapper = new CachedResponseWrapper(httpResponse);
        chain.doFilter(request, responseWrapper);

        // Store result after processing
        String responseBody = responseWrapper.getCapturedBody();
        processedKeys.put(idempotencyKey, responseBody);

        httpResponse.setStatus(responseWrapper.getStatus());
        httpResponse.setContentType("application/json");
        httpResponse.getWriter().write(responseBody);
    }
}
