// Late cloud transfers cannot confirm an export or block another provider.
package org.beardesign.pdf;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;

public final class ProviderTest {
    private static void check(boolean value) {
        if (!value) throw new AssertionError();
    }

    private static void waitFor(CountDownLatch latch) {
        try {
            check(latch.await(5, TimeUnit.SECONDS));
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            throw new AssertionError(e);
        }
    }

    private static void blockedRead() throws Exception {
        CountDownLatch release = new CountDownLatch(1);
        CountDownLatch done = new CountDownLatch(1);
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        var input = new ByteArrayInputStream(new byte[]{1}) {
            @Override
            public int read(byte[] bytes, int offset, int len) {
                waitFor(release);
                return super.read(bytes, offset, len);
            }
        };
        try {
            new ProviderIO().await(guard -> {
                try {
                    Transfers.copy(input, out, 1, guard);
                    return true;
                } finally {
                    done.countDown();
                }
            }, 300);
            throw new AssertionError("Read did not expire");
        } catch (ProviderIO.Unavailable expected) {
            check(new ProviderIO().await(other -> true));
        } finally {
            release.countDown();
        }
        waitFor(done);
        check(out.size() == 0);
    }

    private static void blockedClose() throws Exception {
        CountDownLatch release = new CountDownLatch(1);
        CountDownLatch closed = new CountDownLatch(1);
        AtomicBoolean acknowledged = new AtomicBoolean();
        try {
            new ProviderIO().await(guard -> {
                try (var target = new ByteArrayOutputStream() {
                    @Override
                    public void close() {
                        waitFor(release);
                        closed.countDown();
                    }
                }) {
                    target.write(1);
                }
                return true;
            }, 300);
            acknowledged.set(true);
        } catch (ProviderIO.Unavailable expected) {
            check(!acknowledged.get());
        } finally {
            release.countDown();
        }
        waitFor(closed);
        check(!acknowledged.get());
    }

    private static void cancelWait() throws Exception {
        ProviderIO provider = new ProviderIO();
        CountDownLatch blocked = new CountDownLatch(1);
        CountDownLatch release = new CountDownLatch(1);
        CountDownLatch finished = new CountDownLatch(1);
        AtomicBoolean cancelled = new AtomicBoolean();
        Thread waiting = new Thread(() -> {
            try {
                provider.await(guard -> {
                    blocked.countDown();
                    waitFor(release);
                    return true;
                }, 5000);
            } catch (ProviderIO.Cancelled expected) {
                cancelled.set(true);
            } catch (java.io.IOException e) {
                throw new AssertionError(e);
            } finally {
                finished.countDown();
            }
        });
        waiting.start();
        try {
            waitFor(blocked);
            provider.cancel();
            waitFor(finished);
            check(cancelled.get());
        } finally {
            release.countDown();
            waiting.join();
        }
    }

    public static void main(String[] args) throws Exception {
        check(ProviderIO.TIMEOUT_MS == 120_000);
        try {
            new ProviderIO().await(guard -> {
                throw new Transfers.TooLarge();
            });
            throw new AssertionError("Lost import error");
        } catch (Transfers.TooLarge expected) {
            check(expected.getCause() == null);
        }
        blockedRead();
        blockedClose();
        cancelWait();
        System.out.println("Android provider timeout checks passed.");
    }
}
