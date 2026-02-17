final class JsonNull extends JsonValue {
    static final JsonNull INSTANCE = new JsonNull();

    private JsonNull() {}

    int checksum() {
        return 23;
    }

    void printTree(int indent) {
        JsonValue.printIndent(indent);
        System.out.println("null");
    }
}
