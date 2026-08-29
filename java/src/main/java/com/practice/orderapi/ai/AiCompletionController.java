package com.practice.orderapi.ai;

import jakarta.servlet.http.HttpServletRequest;
import org.springframework.http.MediaType;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.*;
import org.springframework.web.servlet.mvc.method.annotation.SseEmitter;

import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

@RestController
@RequestMapping("/api/ai")
public class AiCompletionController {

    private final AiCompletionService completionService;
    private final AiUsageService usageService;

    private final ExecutorService streamExecutor = Executors.newFixedThreadPool(2);

    public AiCompletionController(AiCompletionService completionService,
                                   AiUsageService usageService) {
        this.completionService = completionService;
        this.usageService = usageService;
    }

    @PostMapping("/completions")
    public ResponseEntity<CompletionRequest.CompletionResponse> createCompletion(
            @RequestBody CompletionRequest request,
            HttpServletRequest httpRequest) {

        String tenantId = (String) httpRequest.getAttribute("tenantId");
        if (tenantId == null) {
            tenantId = "anonymous";
        }

        int estimatedTokens = completionService.estimateTokens(request);

        if (!usageService.canAfford(tenantId, request.getModel(), estimatedTokens)) {
            return ResponseEntity.status(429).build();
        }

        CompletionRequest.CompletionResponse response =
                completionService.processCompletion(request, tenantId);

        usageService.recordUsage(tenantId, request.getModel(), response.getTokensUsed());

        return ResponseEntity.ok(response);
    }

    @PostMapping(value = "/completions/stream", produces = MediaType.TEXT_EVENT_STREAM_VALUE)
    public SseEmitter streamCompletion(@RequestBody CompletionRequest request,
                                        HttpServletRequest httpRequest) {

        String tenantId = (String) httpRequest.getAttribute("tenantId");
        if (tenantId == null) {
            tenantId = "anonymous";
        }

        int estimatedTokens = completionService.estimateTokens(request);

        usageService.recordUsage(tenantId, request.getModel(), estimatedTokens);

        SseEmitter emitter = new SseEmitter(0L);

        final String tenant = tenantId;
        streamExecutor.submit(() -> {
            try {
                List<String> chunks = completionService.generateChunks(request);
                for (String chunk : chunks) {
                    Thread.sleep(100);
                    emitter.send(SseEmitter.event()
                            .name("delta")
                            .data(Map.of("content", chunk)));
                }
                emitter.send(SseEmitter.event().name("done").data("[DONE]"));
                emitter.complete();
            } catch (Exception e) {
                e.printStackTrace();
            }
        });

        return emitter;
    }

    @PostMapping("/completions/tool-result")
    public ResponseEntity<CompletionRequest.CompletionResponse> submitToolResult(
            @RequestBody CompletionRequest.ToolCallResult result,
            HttpServletRequest httpRequest) {

        String tenantId = (String) httpRequest.getAttribute("tenantId");
        if (tenantId == null) {
            tenantId = "anonymous";
        }

        CompletionRequest.CompletionResponse response =
                completionService.handleToolResult(result, tenantId);

        usageService.recordUsage(tenantId, "gpt-4", response.getTokensUsed());

        return ResponseEntity.ok(response);
    }

    @GetMapping("/usage")
    public ResponseEntity<Map<String, Object>> getUsage(HttpServletRequest httpRequest) {
        String tenantId = (String) httpRequest.getAttribute("tenantId");

        Map<String, Long> allUsage = usageService.getUsageByTenant();
        Long tenantTokens = allUsage.getOrDefault(tenantId, 0L);
        double remaining = usageService.getRemainingBudget(tenantId);

        return ResponseEntity.ok(Map.of(
                "tenantId", tenantId != null ? tenantId : "unknown",
                "tokensUsed", tenantTokens,
                "remainingBudget", remaining
        ));
    }
}
