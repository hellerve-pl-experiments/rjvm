final class JsonBoolean extends JsonValue {
    private final boolean value;

    JsonBoolean(boolean value) {
        this.value = value;
    }

    int checksum() {
        return value ? 17 : 19;
    }

    void printTree(int indent) {
        JsonValue.printIndent(indent);
        if (value) {
            System.out.println("true");
        } else {
            System.out.println("false");
        }
    }
}
