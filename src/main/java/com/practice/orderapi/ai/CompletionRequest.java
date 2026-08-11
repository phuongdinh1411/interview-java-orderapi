package com.practice.orderapi.ai;

import java.util.List;

public class CompletionRequest {

    private String model;
    private List<Message> messages;
    private boolean stream;
    private List<ToolDefinition> tools;
    private String conversationId;

    public String getModel() { return model; }
    public void setModel(String model) { this.model = model; }

    public List<Message> getMessages() { return messages; }
    public void setMessages(List<Message> messages) { this.messages = messages; }

    public boolean isStream() { return stream; }
    public void setStream(boolean stream) { this.stream = stream; }

    public List<ToolDefinition> getTools() { return tools; }
    public void setTools(List<ToolDefinition> tools) { this.tools = tools; }

    public String getConversationId() { return conversationId; }
    public void setConversationId(String conversationId) { this.conversationId = conversationId; }

    public static class Message {
        private String role;
        private String content;
        private String toolCallId;

        public Message() {}
        public Message(String role, String content, String toolCallId) {
            this.role = role;
            this.content = content;
            this.toolCallId = toolCallId;
        }

        public String getRole() { return role; }
        public void setRole(String role) { this.role = role; }
        public String getContent() { return content; }
        public void setContent(String content) { this.content = content; }
        public String getToolCallId() { return toolCallId; }
        public void setToolCallId(String toolCallId) { this.toolCallId = toolCallId; }
    }

    public static class ToolDefinition {
        private String name;
        private String description;

        public ToolDefinition() {}
        public ToolDefinition(String name, String description) {
            this.name = name;
            this.description = description;
        }

        public String getName() { return name; }
        public void setName(String name) { this.name = name; }
        public String getDescription() { return description; }
        public void setDescription(String description) { this.description = description; }
    }

    public static class ToolCallResult {
        private String conversationId;
        private String toolCallId;
        private String output;

        public ToolCallResult() {}

        public String getConversationId() { return conversationId; }
        public void setConversationId(String conversationId) { this.conversationId = conversationId; }
        public String getToolCallId() { return toolCallId; }
        public void setToolCallId(String toolCallId) { this.toolCallId = toolCallId; }
        public String getOutput() { return output; }
        public void setOutput(String output) { this.output = output; }
    }

    public static class CompletionResponse {
        private String status;
        private String content;
        private ToolCall toolCall;
        private int tokensUsed;

        public CompletionResponse() {}
        public CompletionResponse(String status, String content, ToolCall toolCall, int tokensUsed) {
            this.status = status;
            this.content = content;
            this.toolCall = toolCall;
            this.tokensUsed = tokensUsed;
        }

        public String getStatus() { return status; }
        public void setStatus(String status) { this.status = status; }
        public String getContent() { return content; }
        public void setContent(String content) { this.content = content; }
        public ToolCall getToolCall() { return toolCall; }
        public void setToolCall(ToolCall toolCall) { this.toolCall = toolCall; }
        public int getTokensUsed() { return tokensUsed; }
        public void setTokensUsed(int tokensUsed) { this.tokensUsed = tokensUsed; }
    }

    public static class ToolCall {
        private String id;
        private String name;
        private String arguments;

        public ToolCall() {}
        public ToolCall(String id, String name, String arguments) {
            this.id = id;
            this.name = name;
            this.arguments = arguments;
        }

        public String getId() { return id; }
        public void setId(String id) { this.id = id; }
        public String getName() { return name; }
        public void setName(String name) { this.name = name; }
        public String getArguments() { return arguments; }
        public void setArguments(String arguments) { this.arguments = arguments; }
    }
}
