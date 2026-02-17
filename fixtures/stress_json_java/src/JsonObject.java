final class JsonObject extends JsonValue {
    private JsonMember[] members;
    private int size;

    JsonObject() {
        this.members = new JsonMember[4];
        this.size = 0;
    }

    void addMember(JsonString key, JsonValue value) {
        if (size == members.length) {
            JsonMember[] next = new JsonMember[members.length * 2];
            int i = 0;
            while (i < members.length) {
                next[i] = members[i];
                i++;
            }
            members = next;
        }
        members[size] = new JsonMember(key, value);
        size++;
    }

    int checksum() {
        int sum = 31;
        int i = 0;
        while (i < size) {
            JsonMember member = members[i];
            sum = sum + member.key.checksum() * 3 + member.value.checksum() * 5;
            i++;
        }
        return sum;
    }

    void printTree(int indent) {
        JsonValue.printIndent(indent);
        System.out.println("object{");
        int i = 0;
        while (i < size) {
            JsonMember member = members[i];
            JsonValue.printIndent(indent + 1);
            System.out.print("keyHash=");
            System.out.print(member.key.hashValue());
            System.out.println(":");
            member.value.printTree(indent + 2);
            i++;
        }
        JsonValue.printIndent(indent);
        System.out.println("}");
    }
}
