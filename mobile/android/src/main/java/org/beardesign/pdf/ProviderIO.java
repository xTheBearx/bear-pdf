// Bound slow provider calls without queuing work behind a stalled cloud sync.
package org.beardesign.pdf;

import java.io.IOException;
import java.util.concurrent.CancellationException;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.Future;
import java.util.concurrent.FutureTask;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.SynchronousQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;

final class ProviderIO {
    static final long TIMEOUT_MS = 120_000;
    // Some providers ignore interrupts. Allow one replacement operation but
    // never accumulate threads, buffers or queued files behind hung calls.
    private static final ThreadPoolExecutor IO = new ThreadPoolExecutor(
            0, 2, 30, TimeUnit.SECONDS, new SynchronousQueue<>(), task -> {
                Thread thread = new Thread(task, "PDF provider");
                thread.setDaemon(true);
                return thread;
            });

    interface Transfer<T> {
        T run(ProviderIO guard) throws IOException;
    }

    static final class Unavailable extends IOException {
        private static final long serialVersionUID = 1L;
    }

    static final class Cancelled extends IOException {
        private static final long serialVersionUID = 1L;
    }

    private long deadline;
    private volatile boolean stopped;
    private volatile Future<?> active;

    void cancel() {
        Future<?> call = active;
        if (call != null && call.cancel(false)) stopped = true;
    }

    void check() throws Unavailable {
        if (stopped || System.nanoTime() - deadline >= 0) throw new Unavailable();
    }

    <T> T await(Transfer<T> transfer) throws IOException {
        return await(transfer, TIMEOUT_MS);
    }

    <T> T await(Transfer<T> transfer, long timeoutMs) throws IOException {
        deadline = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(timeoutMs);
        FutureTask<T> call = new FutureTask<>(() -> {
            check();
            return transfer.run(this);
        });
        active = call;
        try {
            IO.execute(call);
            T result = call.get(timeoutMs, TimeUnit.MILLISECONDS);
            check();
            return result;
        } catch (RejectedExecutionException e) {
            throw new Unavailable();
        } catch (CancellationException e) {
            stopped = true;
            throw new Cancelled();
        } catch (ExecutionException e) {
            if (e.getCause() instanceof IOException) {
                throw (IOException) e.getCause();
            }
            throw new IOException("Cannot access the provider.", e.getCause());
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        } catch (TimeoutException ignored) {
            // Never wait for a provider to acknowledge cancellation.
        } finally {
            active = null;
        }
        stopped = true;
        call.cancel(false);
        throw new Unavailable();
    }
}
