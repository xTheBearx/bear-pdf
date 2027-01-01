// The clock runs independently of Rust. A stale alarm cannot end another job.
package org.beardesign.pdf;

import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.TimeUnit;
import java.util.function.LongSupplier;

final class Watchdog {
    static final long TIMEOUT_MS = 15_000;
    private final ScheduledExecutorService clock;
    private final LongSupplier now;
    private final Runnable stop;
    private ScheduledFuture<?> alarm;
    private String active;
    private long deadline;
    private boolean stopped;

    Watchdog(ScheduledExecutorService clock, LongSupplier now, Runnable stop) {
        this.clock = clock;
        this.now = now;
        this.stop = stop;
    }

    synchronized boolean start(String token, long expires) {
        if (stopped || active != null) return false;
        long budget = Math.min(TIMEOUT_MS, expires - now.getAsLong());
        if (budget <= 0) {
            terminate();
            return false;
        }
        active = token;
        deadline = expires;
        alarm = clock.schedule(() -> expire(token), budget,
                TimeUnit.MILLISECONDS);
        return true;
    }

    synchronized void expire(String token) {
        if (token.equals(active)) terminate();
    }

    synchronized boolean finish(String token) {
        if (!token.equals(active) || stopped) return false;
        if (now.getAsLong() >= deadline) {
            terminate();
            return false;
        }
        active = null;
        alarm.cancel(false);
        return true;
    }

    private void terminate() {
        if (stopped) return;
        stopped = true;
        stop.run();
    }
}
