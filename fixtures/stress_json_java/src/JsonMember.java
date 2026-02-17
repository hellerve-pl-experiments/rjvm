final class JsonMember {
    final JsonString key;
    final JsonValue value;

    JsonMember(JsonString key, JsonValue value) {
        this.key = key;
        this.value = value;
    }
}
