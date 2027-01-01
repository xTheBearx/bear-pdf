// JVM regressions for the Android picker and native acknowledgement boundary.
package org.beardesign.pdf;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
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

    private static void fileNames() {
        check("paper.PDF".equals(Transfers.copyName("/docs/paper.PDF")));
        check("paper.pdf".equals(Transfers.copyName("C:\\docs\\paper")));
        check("Document.pdf".equals(Transfers.copyName("")));
    }

    private static void copies() throws IOException {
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

    public static void main(String[] args) throws IOException {
        permissions();
        fileNames();
        copies();
        failures();
        stalledRead();
        System.out.println("Android transfers and command checks passed.");
    }
}
