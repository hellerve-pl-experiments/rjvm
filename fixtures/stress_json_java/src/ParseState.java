final class ParseState {
    private final String src;
    private int pos;

    ParseState(String src) {
        this.src = src;
        this.pos = 0;
    }

    int peek() {
        if (pos < 0 || pos >= src.length()) {
            return -1;
        }
        return src.charAt(pos);
    }

    int next() {
        int ch = peek();
        if (ch != -1) {
            pos++;
        }
        return ch;
    }

    void skipWs() {
        while (true) {
            int ch = peek();
            if (ch == 32 || ch == 10 || ch == 13 || ch == 9) {
                pos++;
            } else {
                return;
            }
        }
    }

    boolean atEnd() {
        return pos == src.length();
    }

    void expect(int expected) {
        int ch = next();
        if (ch != expected) {
            pos = src.length();
        }
    }
}
