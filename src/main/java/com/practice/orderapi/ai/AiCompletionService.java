package com.practice.orderapi.ai;

import org.springframework.stereotype.Service;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

@Service
public class AiCompletionService {

    private final ConcurrentHashMap<String, ToolCallSession> sessions = new ConcurrentHashMap<>();

    private static final List<String> SIMULATED_RESPONSES = List.of(
            "Based on the analysis, ",
            "the data shows ",
            "a clear trend toward ",
            "increased efficiency ",
            "in the target metrics. ",
            "I recommend ",
            "focusing on the top 3 ",
            "contributing factors."
    );

    public CompletionRequest.CompletionResponse processCompletion(CompletionRequest request, String tenantId) {
        int tokens = estimateTokens(request);

        if (request.getTools() != null && !request.getTools().isEmpty()) {
            return handleToolCallRequest(request, tenantId, tokens);
        }

        String response = generateSyncResponse(request);
        return new CompletionRequest.CompletionResponse("completed", response, null, tokens);
    }

    public List<String> generateChunks(CompletionRequest request) {
        List<String> chunks = new ArrayList<>();
        for (String word : SIMULATED_RESPONSES) {
            chunks.add(word);
        }
        if (request.getMessages() != null && !request.getMessages().isEmpty()) {
            String lastMessage = request.getMessages().get(request.getMessages().size() - 1).getContent();
            if (lastMessage != null && lastMessage.length() > 20) {
                chunks.add("Regarding your point about " + lastMessage.substring(0, 20) + "... ");
                chunks.add("this is particularly relevant.");
            }
        }
        return chunks;
    }

    public CompletionRequest.CompletionResponse handleToolResult(
            CompletionRequest.ToolCallResult result, String tenantId) {

        ToolCallSession session = sessions.get(result.getConversationId());

        if (session == null) {
            throw new IllegalStateException(
                    "No active session for conversation: " + result.getConversationId());
        }

        session.contextHistory.add("tool_result: " + result.getOutput());

        String generatedResponse = simulateGeneration(session.contextHistory);
        int tokens = generatedResponse.length() / 4;

        sessions.remove(result.getConversationId());

        return new CompletionRequest.CompletionResponse("completed", generatedResponse, null, tokens);
    }

    public int estimateTokens(CompletionRequest request) {
        int tokens = 50;
        if (request.getMessages() != null) {
            for (CompletionRequest.Message msg : request.getMessages()) {
                if (msg.getContent() != null) {
                    tokens += msg.getContent().length() / 4;
                }
            }
        }
        return tokens + 200;
    }

    private CompletionRequest.CompletionResponse handleToolCallRequest(
            CompletionRequest request, String tenantId, int tokens) {

        CompletionRequest.ToolDefinition selectedTool = request.getTools().get(0);

        String conversationId = request.getConversationId();
        if (conversationId == null) {
            conversationId = UUID.randomUUID().toString();
        }

        ToolCallSession session = new ToolCallSession();
        session.tenantId = tenantId;
        session.contextHistory = new ArrayList<>();
        session.createdAt = System.currentTimeMillis();

        if (request.getMessages() != null) {
            for (CompletionRequest.Message msg : request.getMessages()) {
                session.contextHistory.add(msg.getRole() + ": " + msg.getContent());
            }
        }

        String toolCallId = "call_" + UUID.randomUUID().toString().substring(0, 8);
        session.pendingToolCallId = toolCallId;

        sessions.put(conversationId, session);

        String arguments = "{\"query\": \"" + extractQuery(request) + "\"}";
        CompletionRequest.ToolCall toolCall = new CompletionRequest.ToolCall(
                toolCallId, selectedTool.getName(), arguments);

        CompletionRequest.CompletionResponse response = new CompletionRequest.CompletionResponse(
                "requires_action", null, toolCall, tokens);

        return response;
    }

    private String extractQuery(CompletionRequest request) {
        if (request.getMessages() != null && !request.getMessages().isEmpty()) {
            String lastContent = request.getMessages()
                    .get(request.getMessages().size() - 1).getContent();
            if (lastContent != null && lastContent.length() > 50) {
                return lastContent.substring(0, 50);
            }
            return lastContent != null ? lastContent : "default query";
        }
        return "default query";
    }

    private String generateSyncResponse(CompletionRequest request) {
        StringBuilder sb = new StringBuilder();
        for (String chunk : SIMULATED_RESPONSES) {
            sb.append(chunk);
        }
        return sb.toString();
    }

    private String simulateGeneration(List<String> context) {
        StringBuilder sb = new StringBuilder("Based on the tool results and context:\n");
        int contextSize = context.size();
        sb.append("Analyzed ").append(contextSize).append(" context entries. ");
        sb.append("The tool execution confirms the initial hypothesis. ");
        sb.append("Recommendation: proceed with the outlined approach.");
        return sb.toString();
    }

    private static class ToolCallSession {
        String tenantId;
        List<String> contextHistory;
        String pendingToolCallId;
        long createdAt;
    }
}
