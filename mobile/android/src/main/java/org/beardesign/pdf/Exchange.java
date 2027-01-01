// IPC carries a unique token. The bounded payloads use private cache files.
package org.beardesign.pdf;

import java.io.DataInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.StandardOpenOption;
import java.util.UUID;

import static java.nio.charset.StandardCharsets.UTF_8;

final class Exchange implements AutoCloseable {
    static final int REQUEST = 256 * 1024;
    static final int RESPONSE = 16 * 1024 * 1024;
    static final int PATH = 4096;
    static final String TOO_LARGE =
            "{\"ok\":false,\"error\":\"Too much data for this device.\"}";

    final String token;
    private final File request;
    private final File response;

    Exchange(File cache) {
        this(cache, UUID.randomUUID().toString());
    }

    Exchange(File cache, String token) {
        if (!UUID.fromString(token).toString().equals(token)) {
            throw new IllegalArgumentException("Invalid command token");
        }
        this.token = token;
        request = new File(cache, token + ".request");
        response = new File(cache, token + ".response");
    }

    static boolean admissible(String message) {
        return message != null && message.length() <= REQUEST
                && message.getBytes(UTF_8).length <= REQUEST;
    }

    private static String read(File file, int limit) throws IOException {
        long length = file.length();
        if (length <= 0 || length > limit) {
            throw new IOException("Invalid message size");
        }
        try (DataInputStream data =
                new DataInputStream(new FileInputStream(file))) {
            byte[] bytes = new byte[(int) length];
            data.readFully(bytes);
            if (data.read() != -1) {
                throw new IOException("Message changed while reading");
            }
            return new String(bytes, UTF_8);
        }
    }

    boolean send(String text) throws IOException {
        if (text.length() > REQUEST) return false;
        byte[] bytes = text.getBytes(UTF_8);
        if (bytes.length > REQUEST) return false;
        Files.write(request.toPath(), bytes, StandardOpenOption.CREATE_NEW);
        return true;
    }

    String command() throws IOException {
        return read(request, REQUEST);
    }

    void answer(String text) throws IOException {
        String bounded = text.length() > RESPONSE ? TOO_LARGE : text;
        byte[] bytes = bounded.getBytes(UTF_8);
        if (bytes.length > RESPONSE) bytes = TOO_LARGE.getBytes(UTF_8);
        Files.write(response.toPath(), bytes, StandardOpenOption.CREATE_NEW);
    }

    String result() throws IOException {
        return read(response, RESPONSE);
    }

    @Override
    public void close() {
        request.delete();
        response.delete();
    }
}
