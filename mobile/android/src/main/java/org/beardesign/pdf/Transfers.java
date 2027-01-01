// Bounded copies for system document providers. No PDF parsing here.
package org.beardesign.pdf;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.Arrays;
import java.util.List;

final class Transfers {
    static final int IMPORT_LIMIT = 32 * 1024 * 1024;
    // Only native code can acknowledge a completed save.
    private static final List<String> PUBLIC = Arrays.asList(
            "open", "save", "close", "discard", "recover", "state", "displayed",
            "go", "render", "text", "search", "rotate", "move", "delete",
            "undo", "redo", "mark", "forms", "fill", "notes");

    private Transfers() {}

    static boolean allowed(String command, boolean started) {
        return started ? PUBLIC.contains(command) : "start".equals(command);
    }

    static void copy(InputStream source, OutputStream target, long limit)
            throws IOException {
        if (source == null || target == null) {
            throw new IOException("The file provider is unavailable.");
        }
        byte[] chunk = new byte[64 * 1024];
        int count;
        while ((count = source.read(chunk)) != -1) {
            if (count == 0) {
                throw new IOException("No data from the file provider.");
            }
            if (count > limit) {
                throw new TooLarge();
            }
            target.write(chunk, 0, count);
            limit -= count;
        }
    }

    static String copyName(String name) {
        int slash = Math.max(name.lastIndexOf('/'), name.lastIndexOf('\\'));
        String leaf = name.substring(slash + 1);
        if (leaf.isEmpty()) {
            return "Document.pdf";
        }
        if (!leaf.regionMatches(true, leaf.length() - 4, ".pdf", 0, 4)) {
            return leaf + ".pdf";
        }
        return leaf;
    }

    static final class TooLarge extends IOException {
        private static final long serialVersionUID = 1L;
    }
}
