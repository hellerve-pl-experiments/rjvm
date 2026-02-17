final class JsonString extends JsonValue {
    private final int hash;

    JsonString(int hash) {
        this.hash = hash;
    }

    int hashValue() {
        return hash;
    }

    int checksum() {
        return hash;
    }

    void printTree(int indent) {
        JsonValue.printIndent(indent);
        System.out.print("string(hash=");
        System.out.print(hash);
        System.out.println(")");
    }
}
