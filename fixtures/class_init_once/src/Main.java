class InitProbe {
    static int counter = 0;

    static {
        counter = counter + 1;
        System.out.println("init");
    }

    static int read() {
        return counter;
    }
}

public class Main {
    public static void main(String[] args) {
        int a = InitProbe.read();
        int b = InitProbe.read();
        System.out.println(a + b);
    }
}
