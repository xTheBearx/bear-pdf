// Only the private :pdf process loads Rust and parses documents.
package org.beardesign.pdf;

import android.app.Application;
import android.app.Service;
import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.Message;
import android.os.Messenger;
import android.os.Process;
import android.os.RemoteException;
import android.os.SystemClock;

import java.io.IOException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;

public final class PdfService extends Service {
    static final int RUN = 1;
    static final int CANCEL = 2;
    private final ExecutorService engine = Executors.newSingleThreadExecutor();
    private final ScheduledExecutorService clock =
            Executors.newSingleThreadScheduledExecutor();
    private final Watchdog watchdog =
            new Watchdog(clock, SystemClock::elapsedRealtime, this::terminate);
    private boolean loaded;

    static native String dispatch(String request, String path);

    private boolean inWorker() {
        return (getPackageName() + ":pdf").equals(Application.getProcessName());
    }

    private void terminate() {
        if (inWorker()) Process.killProcess(Process.myPid());
    }

    @Override
    public IBinder onBind(Intent intent) {
        if (!inWorker()) return null;
        Handler handler = new Handler(Looper.getMainLooper(), this::receive);
        return new Messenger(handler).getBinder();
    }

    private boolean receive(Message message) {
        if (message.sendingUid != Process.myUid()) return true;
        Bundle data = message.getData();
        String token = data.getString("token");
        if (token == null || token.length() != 36) return true;
        if (message.what == CANCEL) {
            watchdog.expire(token);
            return true;
        }
        String path = data.getString("path", "");
        Messenger recipient = message.replyTo;
        if (message.what == RUN && recipient != null
                && path.length() <= Exchange.PATH
                && watchdog.start(token, data.getLong("deadline"))) {
            engine.execute(() -> execute(token, path, recipient));
        }
        return true;
    }

    private void execute(String token, String path, Messenger recipient) {
        try {
            if (!loaded) {
                System.loadLibrary("bear_pdf_mobile");
                loaded = true;
            }
            Exchange files = new Exchange(getCacheDir(), token);
            files.answer(dispatch(files.command(), path));
            if (!watchdog.finish(token)) return;
            Message result = Message.obtain();
            result.getData().putString("token", token);
            recipient.send(result);
        } catch (IOException | RuntimeException | LinkageError e) {
            // A failed exchange may have changed state. Restart explicitly.
            terminate();
        } catch (RemoteException ignored) {
            // The old activity has gone away. Never redirect its answer.
        }
    }

    @Override
    public void onDestroy() {
        engine.shutdown();
        clock.shutdown();
        super.onDestroy();
    }
}
