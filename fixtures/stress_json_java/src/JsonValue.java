abstract class JsonValue {
    abstract int checksum();
    abstract void printTree(int indent);

    static void printIndent(int indent) {
        int i = 0;
        while (i < indent) {
            System.out.print("  ");
            i++;
        }
    }
}
