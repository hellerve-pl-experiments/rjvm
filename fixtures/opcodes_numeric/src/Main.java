public class Main {
    static long longOps(long a, long b) {
        long x = a + b;
        x = x - 3L;
        x = x * 2L;
        x = x / 3L;
        x = x % 97L;
        x = -x;
        x = x << 2;
        x = x >> 1;
        x = x >>> 1;
        x = x & 0xFFFFL;
        x = x | 0x1234L;
        x = x ^ 0x00FFL;
        return x;
    }

    static float floatOps(float a, float b) {
        float x = a + b;
        x = x - 1.5f;
        x = x * 2.0f;
        x = x / 3.0f;
        x = x % 5.0f;
        x = -x;
        return x;
    }

    static double doubleOps(double a, double b) {
        double x = a + b;
        x = x - 2.0d;
        x = x * 1.5d;
        x = x / 2.5d;
        x = x % 11.0d;
        x = -x;
        return x;
    }

    static int cmpOps(long l1, long l2, float f1, float f2, double d1, double d2) {
        int s = 0;

        if (l1 < l2) s += 1;
        if (l1 == l2) s += 2;
        if (l1 > l2) s += 4;

        if (f1 < f2) s += 8;
        if (f1 > f2) s += 16;

        float fn = 0.0f / 0.0f;
        if (!(fn < f1)) s += 32;
        if (!(fn > f1)) s += 64;

        if (d1 < d2) s += 128;
        if (d1 > d2) s += 256;

        double dn = 0.0d / 0.0d;
        if (!(dn < d1)) s += 512;
        if (!(dn > d1)) s += 1024;

        return s;
    }

    static int convOps(int i, long l, float f, double d) {
        int s = 0;

        s += (int) ((byte) i);
        s += (int) ((char) i);
        s += (int) ((short) i);

        long li = (long) i;
        float fi = (float) i;
        double di = (double) i;

        s += (int) li;
        s += (int) fi;
        s += (int) di;

        s += (int) ((float) l);
        s += (int) ((double) l);

        s += (int) ((long) f);
        s += (int) ((double) f);

        s += (int) ((long) d);
        s += (int) ((float) d);

        return s;
    }

    static long retLong() {
        return 1234567890123L;
    }

    static float retFloat() {
        return 12.75f;
    }

    static double retDouble() {
        return 98765.125d;
    }

    public static void main(String[] args) {
        long l = longOps(1234567890123L, 987654321L);
        float f = floatOps(7.25f, 1.5f);
        double d = doubleOps(1000.0d, 3.0d);

        int cmp = cmpOps(5L, 9L, 1.0f, 2.0f, 3.0d, 4.0d);
        int conv = convOps(513, l, f, d);

        long rl = retLong();
        float rf = retFloat();
        double rd = retDouble();

        int out = (int) (l ^ rl) + (int) f + (int) d + cmp + conv + (int) rf + (int) rd;
        System.out.println(out);
    }
}
