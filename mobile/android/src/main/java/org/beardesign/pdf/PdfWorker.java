// One binding for one reader session. Only the background queue waits for IPC.
package org.beardesign.pdf;

import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.ServiceConnection;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.IBinder;
import android.os.Message;
import android.os.Messenger;
import android.os.Process;
import android.os.RemoteException;
import android.os.SystemClock;

import java.io.IOException;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.Consumer;

final class PdfWorker implements ServiceConnection {
    static final String LOST = "{\"ok\":false,\"workerLost\":true,"
            + "\"error\":\"PDF processing stopped. Restart the reader.\"}";
    // The first bind happens on the background queue, never during UI setup.
    private static final class Callbacks {
        static final Handler EVENTS = callbacks();
    }
    private final AtomicBoolean stopped = new AtomicBoolean();
    private final CompletableFuture<Messenger> ready =
            new CompletableFuture<>();
    private Messenger replies;
    private final Context app;
    private final Consumer<PdfWorker> lost;
    private volatile Ticket active;
    private volatile boolean bound;

    private static Handler callbacks() {
        HandlerThread events = new HandlerThread("PDF connection");
        events.start();
        return new Handler(events.getLooper());
    }

    PdfWorker(Context context, Consumer<PdfWorker> lost) {
        app = context.getApplicationContext();
        this.lost = lost;
    }

    @Override
    public void onServiceConnected(ComponentName name, IBinder binder) {
        if (!stopped.get()) ready.complete(new Messenger(binder));
    }

    @Override
    public void onServiceDisconnected(ComponentName name) {
        fail();
    }

    @Override
    public void onBindingDied(ComponentName name) {
        fail();
    }

    @Override
    public void onNullBinding(ComponentName name) {
        fail();
    }

    private boolean receive(Message message) {
        Ticket ticket = active;
        if (message.sendingUid == Process.myUid() && ticket != null) {
            ticket.accept(message.getData().getString("token"));
        }
        return true;
    }

    private Messenger connect(long deadline)
            throws ExecutionException, InterruptedException,
            TimeoutException, IOException {
        if (!bound) {
            Intent intent = new Intent(app, PdfService.class);
            Handler events = Callbacks.EVENTS;
            replies = new Messenger(
                    new Handler(events.getLooper(), this::receive));
            bound = true;
            if (!app.bindService(intent, Context.BIND_AUTO_CREATE,
                    events::post, this)) {
                throw new IOException("No PDF worker.");
            }
        }
        Messenger service = ready.get(deadline - SystemClock.elapsedRealtime(),
                TimeUnit.MILLISECONDS);
        if (service == null || stopped.get()) {
            throw new IOException("PDF worker disconnected.");
        }
        return service;
    }

    String dispatch(String request, String path) {
        if (stopped.get()) return LOST;
        long deadline = SystemClock.elapsedRealtime() + Watchdog.TIMEOUT_MS;
        try (Exchange data = new Exchange(app.getCacheDir())) {
            if (path.length() > Exchange.PATH || !data.send(request)) {
                return Exchange.TOO_LARGE;
            }
            Messenger service = connect(deadline);
            return exchange(service, data, path, deadline);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        } catch (IOException | ExecutionException | TimeoutException
                | RemoteException | RuntimeException ignored) {
            // A retry could apply an edit twice.
        } finally {
            active = null;
        }
        fail();
        return LOST;
    }

    private String exchange(Messenger service, Exchange data, String path,
            long deadline)
            throws RemoteException, InterruptedException, IOException {
        Ticket ticket = new Ticket(data.token);
        active = ticket;
        if (stopped.get()) return LOST;
        Message request = message(PdfService.RUN, data.token);
        request.replyTo = replies;
        request.getData().putString("path", path);
        if (SystemClock.elapsedRealtime() >= deadline) {
            throw new IOException("The worker took too long to start.");
        }
        request.getData().putLong("deadline", deadline);
        service.send(request);
        if (!ticket.await(deadline - SystemClock.elapsedRealtime())
                || SystemClock.elapsedRealtime() >= deadline) {
            // The worker also has an independent alarm on its own thread.
            service.send(message(PdfService.CANCEL, data.token));
            throw new IOException("PDF worker stopped.");
        }
        return data.result();
    }

    private static Message message(int operation, String token) {
        Message message = Message.obtain();
        message.what = operation;
        message.getData().putString("token", token);
        return message;
    }

    void fail() {
        if (stop()) lost.accept(this);
    }

    boolean stopped() {
        return stopped.get();
    }

    boolean stop() {
        if (!stopped.compareAndSet(false, true)) return false;
        ready.complete(null);
        Ticket ticket = active;
        if (ticket != null) ticket.disconnect();
        if (bound) {
            Callbacks.EVENTS.post(() -> {
                try {
                    app.unbindService(this);
                } catch (IllegalArgumentException ignored) {
                    // Binding failed before Android registered the connection.
                }
            });
        }
        return true;
    }
}
