public class Main {
    static int base;
    int x;

    static {
        base = 7;
    }

    Main(int x) {
        this.x = x;
    }

    int add(int y) {
        return this.x + y;
    }

    public static int main() {
        Main m = new Main(35);
        return m.add(base); // 42
    }
}
