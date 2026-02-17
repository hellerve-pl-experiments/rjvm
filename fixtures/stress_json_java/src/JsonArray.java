final class JsonArray extends JsonValue {
    private JsonValue[] values;
    private int size;

    JsonArray() {
        this.values = new JsonValue[4];
        this.size = 0;
    }

    void add(JsonValue value) {
        if (size == values.length) {
            JsonValue[] next = new JsonValue[values.length * 2];
            int i = 0;
            while (i < values.length) {
                next[i] = values[i];
                i++;
            }
            values = next;
        }
        values[size] = value;
        size++;
    }

    int checksum() {
        int sum = 37;
        int i = 0;
        while (i < size) {
            sum = sum + values[i].checksum() * 7;
            i++;
        }
        return sum;
    }

    void printTree(int indent) {
        JsonValue.printIndent(indent);
        System.out.println("array[");
        int i = 0;
        while (i < size) {
            JsonValue.printIndent(indent + 1);
            System.out.print("item ");
            System.out.print(i);
            System.out.println(":");
            values[i].printTree(indent + 2);
            i++;
        }
        JsonValue.printIndent(indent);
        System.out.println("]");
    }
}
