package com.practice.orderapi.filter;

import jakarta.servlet.*;
import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletResponse;
import org.springframework.core.annotation.Order;
import org.springframework.stereotype.Component;

import java.io.IOException;
import java.util.Map;
import java.util.Set;

@Component
@Order(2)
public class AuthFilter implements Filter {

    // Simulated token store: token -> (tenant, role)
    private static final Map<String, TokenInfo> VALID_TOKENS = Map.of(
            "token-admin-acme", new TokenInfo("acme", "ADMIN"),
            "token-user-acme", new TokenInfo("acme", "USER"),
            "token-admin-globex", new TokenInfo("globex", "ADMIN"),
            "token-user-globex", new TokenInfo("globex", "USER")
    );

    private static final Set<String> PUBLIC_PATHS = Set.of(
            "/api/health",
            "/api/v1/orders",
            "/api/v2/orders"
    );

    @Override
    public void doFilter(ServletRequest request, ServletResponse response, FilterChain chain)
            throws IOException, ServletException {

        HttpServletRequest httpRequest = (HttpServletRequest) request;
        HttpServletResponse httpResponse = (HttpServletResponse) response;

        String path = httpRequest.getRequestURI();

        // Skip auth for public paths
        if (PUBLIC_PATHS.contains(path)) {
            chain.doFilter(request, response);
            return;
        }

        String authHeader = httpRequest.getHeader("Authorization");

        if (authHeader == null || !authHeader.startsWith("Bearer ")) {
            httpResponse.setStatus(401);
            httpResponse.setContentType("application/json");
            httpResponse.getWriter().write(
                    "{\"error\":\"Unauthorized\",\"message\":\"Missing or invalid Authorization header\"}");
            return;
        }

        String token = authHeader.substring(7);

        TokenInfo tokenInfo = VALID_TOKENS.get(token);

        if (tokenInfo == null) {
            httpResponse.setStatus(401);
            httpResponse.setContentType("application/json");
            httpResponse.getWriter().write(
                    "{\"error\":\"Unauthorized\",\"message\":\"Invalid token\"}");
            return;
        }

        // Set tenant and role for downstream use
        httpRequest.setAttribute("tenantId", tokenInfo.tenantId());
        httpRequest.setAttribute("userRole", tokenInfo.role());

        if ("POST".equalsIgnoreCase(httpRequest.getMethod()) && path.contains("/orders")) {
            if (!"ADMIN".equals(tokenInfo.role()) && !"USER".equals(tokenInfo.role())) {
                httpResponse.setStatus(403);
                httpResponse.setContentType("application/json");
                httpResponse.getWriter().write(
                        "{\"error\":\"Forbidden\",\"message\":\"Insufficient permissions\"}");
                return;
            }
        }

        chain.doFilter(request, response);
    }

    public record TokenInfo(String tenantId, String role) {}
}
