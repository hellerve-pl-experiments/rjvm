public class Main {
    static int intOps(int a, int b) {
        int x = a / b;
        x = x % 7;
        x = -x;
        x = x << 2;
        x = x >> 1;
        x = x >>> 1;
        x = x & 0x3FF;
        x = x | 0x55;
        x = x ^ 0xAA;
        return x;
    }

    static int arrayOps() {
        byte[] bs = new byte[2];
        char[] cs = new char[2];
        short[] ss = new short[2];
        bs[0] = (byte) 11;
        cs[0] = (char) 65;
        ss[0] = (short) 300;
        return bs[0] + cs[0] + ss[0];
    }

    static int refOps() {
        Object a = null;
        Object b = null;
        Object c = "x";
        int s = 0;
        if (a == b) s += 1;
        if (a != c) s += 2;
        if (a == null) s += 4;
        if (c != null) s += 8;

        Object d0 = null;
        String d = (String) d0;
        if (d instanceof String) s += 16;

        try {
            throw null;
        } catch (NullPointerException ex) {
            s += 32;
        }

        return s;
    }

    static int compareOps(int a, int b) {
        int s = 0;
        if (a <= b) s += 1; // helps emit if_icmple
        return s;
    }

    static long lstore0() {
        long x = 0L;
        return x;
    }

    static long lstore2(int a, int b) {
        long x = 5L;
        return x + a + b;
    }

    static long lstore3(int a, int b, int c) {
        long x = 6L;
        return x + a + b + c;
    }

    static float fstore0() {
        float x = 0.0f;
        return x;
    }

    static float fstore1(int a) {
        float x = 1.0f;
        return x + a;
    }

    static double dstore0() {
        double x = 0.0d;
        return x;
    }

    static double dstore1(int a) {
        double x = 1.0d;
        return x + a;
    }

    static double dstore2(int a, int b) {
        double x = 2.0d;
        return x + a + b;
    }

    static double dstore3(int a, int b, int c) {
        double x = 3.0d;
        return x + a + b + c;
    }

    static long lload3(int a, int b, int c, long d) {
        return d;
    }

    static double dload1(int x, double a) {
        return a;
    }

    static double dload3(int a, int b, int c, double d) {
        return d;
    }

    static int localFormOps(long p0, long p1, long p2, long p3, double d0, double d1, double d2, double d3, float f0, float f1) {
        long l0 = p0;
        long l1 = p1;
        long l2 = p2;
        long l3 = p3;
        double x0 = d0;
        double x1 = d1;
        double x2 = d2;
        double x3 = d3;
        float y0 = f0;
        float y1 = f1;

        long t = l0 + l1 + l2 + l3;
        double u = x0 + x1 + x2 + x3;
        float v = y0 + y1;
        return (int) t + (int) u + (int) v;
    }

    public static void main(String[] args) {
        int out = 0;
        out += intOps(12345, 7);
        out += arrayOps();
        out += refOps();
        out += compareOps(3, 9);
        out += localFormOps(1L, 2L, 3L, 4L, 1.0d, 2.0d, 3.0d, 4.0d, 1.0f, 2.0f);
        out += (int) lstore0();
        out += (int) lstore2(1, 2);
        out += (int) lstore3(1, 2, 3);
        out += (int) fstore0();
        out += (int) fstore1(5);
        out += (int) dstore0();
        out += (int) dstore1(5);
        out += (int) dstore2(5, 6);
        out += (int) dstore3(5, 6, 7);
        out += (int) lload3(1, 2, 3, 7L);
        out += (int) dload1(1, 8.0d);
        out += (int) dload3(1, 2, 3, 10.0d);
        // Discard wide values to trigger pop2 forms.
        retLongDiscard();
        retDoubleDiscard();
        System.out.println(out);
    }

    static long retLongDiscard() {
        return 111L;
    }

    static double retDoubleDiscard() {
        return 2.0d;
    }
}
