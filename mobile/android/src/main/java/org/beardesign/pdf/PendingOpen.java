// Hold at most one offered document in memory until the reader can switch.
package org.beardesign.pdf;

import java.util.UUID;

final class PendingOpen<T> {
    private String token;
    private T document;

    String token() {
        return token;
    }

    void offer(T value) {
        token = UUID.randomUUID().toString();
        document = value;
    }

    T take(String offered) {
        if (token == null || !token.equals(offered)) return null;
        T result = document;
        document = null;
        token = null;
        return result;
    }
}
