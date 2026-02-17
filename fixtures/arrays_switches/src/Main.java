public class Main {
    int x;

    Main(int x) {
        this.x = x;
    }

    static int dense(int x) {
        switch (x) {
            case 1: return 10;
            case 2: return 20;
            default: return 30;
        }
    }

    static int sparse(int x) {
        switch (x) {
            case 7: return 3;
            case 100: return 4;
            default: return 5;
        }
    }

    public static int main() {
        int[] a = new int[3];
        a[0] = dense(2);
        a[1] = sparse(7);
        a[2] = a[0] + a[1];

        Main[] refs = new Main[2];
        refs[0] = new Main(8);
        refs[1] = null;

        int sum = a[2] + ((Main) refs[0]).x + refs.length;

        try {
            sum += a[5];
            sum += 100;
        } catch (ArrayIndexOutOfBoundsException ex) {
            sum += 9;
        }

        return sum; // 42
    }
}
