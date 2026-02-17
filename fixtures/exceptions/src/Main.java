public class Main {
    static int mayThrow(int mode) {
        if (mode == 0) {
            Object o = null;
            o.toString();
        }
        return 7;
    }

    static int run() {
        int out = 0;
        try {
            out = mayThrow(0);
            out = out + 100;
        } catch (NullPointerException ex) {
            out = 55;
        }
        return out;
    }

    public static int main() {
        return run();
    }
}
