final class JsonNumber extends JsonValue {
    private final int value;

    JsonNumber(int value) {
        this.value = value;
    }

    int checksum() {
        return value;
    }

    void printTree(int indent) {
        JsonValue.printIndent(indent);
        System.out.print("number(");
        System.out.print(value);
        System.out.println(")");
    }
}
