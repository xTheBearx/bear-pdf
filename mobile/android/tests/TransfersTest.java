// JVM regressions for the Android picker and native acknowledgement boundary.
package org.beardesign.pdf;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;

public final class TransfersTest {
    private static void check(boolean value) {
        if (!value) throw new AssertionError();
    }

    private static void permissions() {
        check(Transfers.allowed("start", false));
        check(!Transfers.allowed("start", true));
        check(!Transfers.allowed("open", false));
        check(Transfers.allowed("open", true));
        check(Transfers.allowed("save", true));
        check(Transfers.allowed("displayed", true));
        check(!Transfers.allowed("saved", true));
        check(!Transfers.allowed("recovered", true));
        check(!Transfers.allowed("", true));
    }

    private static void offeredDocument() {
        var pending = new PendingOpen<String>();
        check(pending.take(null) == null);
        pending.offer("first");
        String stale = pending.token();
        pending.offer("second");
        String current = pending.token();
        check(!stale.equals(current));
        check(pending.take(stale) == null);
        check(pending.take(null) == null);
        check(pending.take("second") == null);
        check("second".equals(pending.take(current)));
        check(pending.take(current) == null);
        check(pending.token() == null);
        check(!Transfers.allowed("decline", true));
    }

    private static void fileNames() {
        check("paper.PDF".equals(Transfers.copyName("/docs/paper.PDF")));
        check("paper.pdf".equals(Transfers.copyName("C:\\docs\\paper")));
        check("Document.pdf".equals(Transfers.copyName("")));
        check("Document.pdf".equals(Transfers.copyName("line\nbreak.pdf")));
        check("Document.pdf".equals(Transfers.copyName("x".repeat(2048))));
    }

    private static void copies() throws IOException {
        Transfers.verifyImport(-1, 20);
        Transfers.verifyImport(20, 20);
        for (int length : new int[]{0, 19, 21}) {
            try {
                Transfers.verifyImport(20, length);
                throw new AssertionError("Accepted a partial provider read");
            } catch (IOException expected) {
                check(expected.getMessage().contains("Incomplete"));
            }
        }
        byte[] source = new byte[65537];
        source[65536] = 1;
        ByteArrayOutputStream target = new ByteArrayOutputStream();
        Transfers.copy(new ByteArrayInputStream(source), target, source.length);
        check(Arrays.equals(source, target.toByteArray()));
        check(Transfers.IMPORT_LIMIT == 33554432);
        target.reset();
        try {
            Transfers.copy(new ByteArrayInputStream(source), target, 65536);
            throw new AssertionError("Accepted oversized file");
        } catch (Transfers.TooLarge expected) {
            check(target.size() == 65536);
        }
    }

    private static void failures() throws IOException {
        byte[] source = {1};
        try {
            Transfers.copy(null, new ByteArrayOutputStream(), 1);
            throw new AssertionError("Provider unavailable");
        } catch (IOException expected) {
            check(expected.getMessage() != null);
        }
        OutputStream denied = new OutputStream() {
            @Override
            public void write(int b) throws IOException {
                throw new IOException("No space");
            }
        };
        try (InputStream input = new ByteArrayInputStream(source)) {
            Transfers.copy(input, denied, 1);
            throw new AssertionError("Failed export reported success");
        } catch (IOException expected) {
            check("No space".equals(expected.getMessage()));
        }
    }

    private static void stalledRead() throws IOException {
        InputStream stalled = new InputStream() {
            @Override
            public int read() {
                return -1;
            }

            @Override
            public int read(byte[] bytes) {
                return 0;
            }
        };
        try {
            Transfers.copy(stalled, new ByteArrayOutputStream(), 1);
            throw new AssertionError("Stalled read reported success");
        } catch (IOException expected) {
            check(expected.getMessage() != null);
        }
    }

    private static void interruptedTransfers() throws IOException {
        Path root = Files.createTempDirectory("private-cache");
        Path untouched = Files.createFile(root.resolve("draft.pdf"));
        Path unrelated = Files.createDirectory(root.resolve("pdf-preview"));
        Path other = Files.createFile(unrelated.resolve("copy.pdf"));
        Path foreign = Files.createFile(root.resolve("other.response"));
        Path stage = new PrivateCache(root.toFile()).copy.toPath();
        Files.write(stage, new byte[]{1, 2, 3});
        Exchange abandoned = new Exchange(root.toFile());
        check(abandoned.send("request"));
        abandoned.answer("reply");
        PrivateCache.clean(root.toFile());
        check(!Files.exists(stage.getParent()));
        check(!Files.exists(root.resolve(abandoned.token + ".request")));
        check(!Files.exists(root.resolve(abandoned.token + ".response")));
        Files.delete(untouched);
        Files.delete(other);
        Files.delete(unrelated);
        Files.delete(foreign);
        Files.delete(root);
    }

    private static void preserveSymlinks() throws IOException {
        Path root = Files.createTempDirectory("private-cache");
        Path real = Files.createDirectory(root.resolve("other"));
        Path keep = Files.createFile(real.resolve("copy.pdf"));
        Path alias = root.resolve("pdf-123");
        try {
            Files.createSymbolicLink(alias, real);
            PrivateCache.clean(root.toFile());
            Files.delete(alias);
        } catch (UnsupportedOperationException e) {
            // This filesystem has no symbolic links.
        }
        Files.delete(keep);
        Files.delete(real);
        Files.delete(root);
    }

    public static void main(String[] args) throws IOException {
        interruptedTransfers();
        preserveSymlinks();
        permissions();
        fileNames();
        offeredDocument();
        copies();
        failures();
        stalledRead();
        System.out.println("Android transfers and command checks passed.");
    }
}
