public class Main {
    static int sumTo(int n) {
        int s = 0;
        for (int i = 1; i <= n; i++) {
            s += i;
        }
        return s;
    }

    public static void main(String[] args) {
        System.out.println(sumTo(10));
        System.out.println("done");
    }
}
