public class Main {
    public static void main(String[] args) {
        if (args.length < 1) {
            System.out.println(-1);
            return;
        }

        JsonValue root = JsonParser.parse(args[0]);
        root.printTree(0);
    }
}
