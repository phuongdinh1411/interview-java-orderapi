package com.practice.orderapi.distributed;

import jakarta.annotation.PostConstruct;
import jakarta.annotation.PreDestroy;
import org.springframework.stereotype.Service;

import java.util.List;
import java.util.Map;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.Consumer;

@Service
public class EventBusService {

    private final ArrayBlockingQueue<OrderEvent> eventQueue = new ArrayBlockingQueue<>(10);
    private final ExecutorService consumerPool = Executors.newFixedThreadPool(3);
    private final List<Consumer<OrderEvent>> handlers = new CopyOnWriteArrayList<>();
    private volatile boolean running = true;
    private Thread dispatcherThread;

    @PostConstruct
    public void start() {
        dispatcherThread = new Thread(this::dispatchLoop, "event-dispatcher");
        dispatcherThread.setDaemon(true);
        dispatcherThread.start();
    }

    @PreDestroy
    public void stop() {
        running = false;
        if (dispatcherThread != null) {
            dispatcherThread.interrupt();
        }
        consumerPool.shutdown();
    }

    public void publish(OrderEvent event) {
        eventQueue.offer(event);
    }

    public void subscribe(Consumer<OrderEvent> handler) {
        handlers.add(handler);
    }

    private void dispatchLoop() {
        while (running) {
            try {
                OrderEvent event = eventQueue.take();
                for (Consumer<OrderEvent> handler : handlers) {
                    consumerPool.submit(() -> {
                        try {
                            handler.accept(event);
                        } catch (Exception e) {
                            eventQueue.offer(event);
                        }
                    });
                }
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
                break;
            }
        }
    }

    public static class OrderEvent {
        private final String eventId;
        private final String orderId;
        private final String eventType;
        private final Map<String, Object> payload;
        private final long timestamp;

        public OrderEvent(String eventId, String orderId, String eventType, Map<String, Object> payload) {
            this.eventId = eventId;
            this.orderId = orderId;
            this.eventType = eventType;
            this.payload = payload;
            this.timestamp = System.currentTimeMillis();
        }

        public String getEventId() { return eventId; }
        public String getOrderId() { return orderId; }
        public String getEventType() { return eventType; }
        public Map<String, Object> getPayload() { return payload; }
        public long getTimestamp() { return timestamp; }
    }
}
