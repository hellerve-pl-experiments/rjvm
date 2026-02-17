public class Main {
    int x;

    Main(int x) {
        this.x = x;
    }

    static int churn(int n) {
        int sum = 0;
        for (int i = 0; i < n; i++) {
            Main m = new Main(i);
            int[] arr = new int[4];
            arr[0] = m.x;
            arr[1] = i;
            sum += arr[0] + arr[1];
        }
        return sum;
    }

    public static void main(String[] args) {
        System.out.println(churn(16));
    }
}
