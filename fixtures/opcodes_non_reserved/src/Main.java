interface Counter {
    int inc(int x);
}

class Impl implements Counter {
    public int inc(int x) {
        return x + 1;
    }
}

public class Main {
    private static int syncAdd(Counter lock, int x) {
        synchronized (lock) {
            return x + 2;
        }
    }

    public static int main() {
        Counter c = new Impl();
        int viaInterface = c.inc(3);

        int[][] matrix = new int[2][2];
        matrix[1][1] = 4;

        long[] longs = new long[1];
        longs[0] = 5L;
        float[] floats = new float[1];
        floats[0] = 2.0f;
        double[] doubles = new double[1];
        doubles[0] = 1.0;

        int numeric = (int) longs[0] + (int) floats[0] + (int) doubles[0];
        return syncAdd(c, viaInterface) + matrix[1][1] + numeric;
    }
}
