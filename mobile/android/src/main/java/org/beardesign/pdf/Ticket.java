// A reply is valid only for the exact outstanding operation.
package org.beardesign.pdf;

import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;

final class Ticket {
    private final String token;
    private final CompletableFuture<Boolean> result = new CompletableFuture<>();

    Ticket(String token) {
        this.token = token;
    }

    void accept(String returned) {
        if (token.equals(returned)) result.complete(true);
    }

    void disconnect() {
        result.complete(false);
    }

    boolean await(long millis) throws InterruptedException {
        try {
            return result.get(millis, TimeUnit.MILLISECONDS);
        } catch (ExecutionException | TimeoutException ignored) {
            disconnect();
            return false;
        }
    }
}
