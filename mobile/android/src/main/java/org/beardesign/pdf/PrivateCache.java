// Own only the staged copies and IPC files on the serial transfer queue.
package org.beardesign.pdf;

import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.util.regex.Pattern;

final class PrivateCache implements AutoCloseable {
    private static final Pattern STAGE = Pattern.compile("pdf-[0-9]{1,20}");
    private static final Pattern MESSAGE = Pattern.compile(
            "[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}[.](request|response)");
    private final File directory;
    final File copy;

    PrivateCache(File root) throws IOException {
        directory = Files.createTempDirectory(root.toPath(), "pdf-").toFile();
        copy = new File(directory, "copy.pdf");
    }

    @Override
    public void close() {
        remove(directory);
    }

    // Never walk a tree or a symbolic link. Drafts are outside this cache.
    // If Android is busy evicting a file, retry at the next startup.
    static void clean(File root) {
        File[] files = root.listFiles();
        if (files == null) return;
        for (File entry : files) {
            String name = entry.getName();
            if (STAGE.matcher(name).matches()) {
                remove(entry);
            } else if (MESSAGE.matcher(name).matches()) {
                removeFile(entry);
            }
        }
    }

    private static void remove(File directory) {
        if (!Files.isDirectory(directory.toPath(), LinkOption.NOFOLLOW_LINKS)) {
            return;
        }
        removeFile(new File(directory, "copy.pdf"));
        directory.delete();
    }

    private static void removeFile(File file) {
        if (Files.isRegularFile(file.toPath(), LinkOption.NOFOLLOW_LINKS)) {
            file.delete();
        }
    }
}
