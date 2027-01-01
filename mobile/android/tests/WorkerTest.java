// JVM regressions for the worker deadline, disconnects and bounded exchanges.
package org.beardesign.pdf;

import java.io.File;
import java.io.IOException;
import java.io.RandomAccessFile;
import java.nio.file.Files;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicLong;
import javax.xml.parsers.DocumentBuilderFactory;

import org.w3c.dom.Element;

public final class WorkerTest {
    private static void check(boolean value) {
        if (!value) throw new AssertionError();
    }

    private static void workerProcess() throws Exception {
        var parser = DocumentBuilderFactory.newInstance().newDocumentBuilder();
        var manifest = parser.parse(new File("src/main/AndroidManifest.xml"));
        var permissions = manifest.getElementsByTagName("uses-permission");
        check(permissions.getLength() == 0);
        var activity = (Element) manifest.getElementsByTagName("activity").item(0);
        check("singleTask".equals(activity.getAttribute("android:launchMode")));
        externalFilters(activity);
        var services = manifest.getElementsByTagName("service");
        for (int i = 0; i < services.getLength(); i++) {
            Element service = (Element) services.item(i);
            if (".PdfService".equals(service.getAttribute("android:name"))) {
                check("false".equals(service.getAttribute("android:exported")));
                check(":pdf".equals(service.getAttribute("android:process")));
                return;
            }
        }
        throw new AssertionError("Missing PDF processing service");
    }

    private static void externalFilters(Element activity) {
        var filters = activity.getElementsByTagName("intent-filter");
        int found = 0;
        for (int i = 0; i < filters.getLength(); ++i) {
            var filter = (Element) filters.item(i);
            var entry = (Element) filter.getElementsByTagName("action").item(0);
            String action = entry.getAttribute("android:name");
            if (action.equals("android.intent.action.MAIN")) continue;
            var data = (Element) filter.getElementsByTagName("data").item(0);
            check("application/pdf".equals(data.getAttribute("android:mimeType")));
            if (action.equals("android.intent.action.VIEW")) {
                check("content".equals(data.getAttribute("android:scheme")));
                found |= 1;
            } else {
                check(action.equals("android.intent.action.SEND"));
                found |= 2;
            }
        }
        check(found == 3);
    }

    private static void commandAndImage(File dir) throws IOException {
        String command = "a".repeat(Exchange.REQUEST);
        String image = "x".repeat(2 * 1024 * 1024);
        try (Exchange host = new Exchange(dir)) {
            check(host.send(command));
            Exchange worker = new Exchange(dir, host.token);
            check(command.equals(worker.command()));
            worker.answer(image);
            check(image.equals(host.result()));
        }
        check(dir.delete());
    }

    private static void bounds(File dir) throws IOException {
        check(Exchange.REQUEST == 262144 && Exchange.RESPONSE == 16777216);
        check(!Exchange.admissible(null));
        check(Exchange.admissible("é".repeat(Exchange.REQUEST / 2)));
        check(!Exchange.admissible("é".repeat(Exchange.REQUEST / 2 + 1)));
        try (Exchange data = new Exchange(dir)) {
            check(!data.send("a".repeat(Exchange.REQUEST + 1)));
            check(!data.send("é".repeat(Exchange.REQUEST / 2 + 1)));
            data.answer("ë".repeat(Exchange.RESPONSE / 2 + 1));
            check(Exchange.TOO_LARGE.equals(data.result()));
            File output = new File(dir, data.token + ".response");
            try (RandomAccessFile stream = new RandomAccessFile(output, "rw")) {
                stream.setLength(Exchange.RESPONSE + 1);
            }
            try {
                data.result();
                throw new AssertionError("Accepted an oversized reply");
            } catch (IOException expected) {
                check(expected.getMessage() != null);
            }
        }
        check(dir.delete());
    }

    private static void disconnects() throws InterruptedException {
        Ticket old = new Ticket("old");
        old.disconnect();
        old.accept("old");
        check(!old.await(1));
        Ticket current = new Ticket("new");
        current.accept("old");
        current.disconnect();
        check(!current.await(1));
        Ticket late = new Ticket("late");
        check(!late.await(1));
        late.accept("late");
        check(!late.await(1));
        Ticket valid = new Ticket("valid");
        valid.accept("valid");
        check(valid.await(1));
    }

    private static void deadlines(ScheduledExecutorService clock) {
        check(Watchdog.TIMEOUT_MS == 15_000);
        AtomicLong now = new AtomicLong(10);
        AtomicLong stops = new AtomicLong();
        Watchdog gate = new Watchdog(clock, now::get, stops::incrementAndGet);
        check(gate.start("old", 15_010));
        check(!gate.start("another", 15_010));
        check(gate.finish("old"));
        check(gate.start("new", 15_010));
        gate.expire("old");
        check(!gate.finish("old"));
        check(stops.get() == 0);
        now.set(15_010);
        check(!gate.finish("new"));
        gate.expire("new");
        check(stops.get() == 1);
        check(!gate.start("retry", 30_010));
    }

    private static void hangs(ScheduledExecutorService clock)
            throws InterruptedException {
        CountDownLatch timeout = new CountDownLatch(1);
        Watchdog gate = new Watchdog(clock, () -> 0, timeout::countDown);
        check(gate.start("hung", 20));
        check(timeout.await(2, TimeUnit.SECONDS));
        check(!gate.finish("hung"));
    }

    public static void main(String[] args) throws Exception {
        workerProcess();
        commandAndImage(Files.createTempDirectory("bear-pdf-ipc-").toFile());
        bounds(Files.createTempDirectory("bear-pdf-size-").toFile());
        disconnects();
        ScheduledExecutorService clock =
                Executors.newSingleThreadScheduledExecutor();
        try {
            deadlines(clock);
            hangs(clock);
        } finally {
            clock.shutdownNow();
        }
        System.out.println("Android worker checks passed.");
    }
}
