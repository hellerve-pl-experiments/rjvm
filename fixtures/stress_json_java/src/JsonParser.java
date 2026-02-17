final class JsonParser {
    static JsonValue parse(String input) {
        ParseState st = new ParseState(input);
        JsonValue value = parseValue(st);
        st.skipWs();
        if (!st.atEnd()) {
            return new JsonNumber(-9999);
        }
        return value;
    }

    private static JsonValue parseValue(ParseState st) {
        st.skipWs();
        int ch = st.peek();
        switch (ch) {
            case 123: return parseObject(st); // {
            case 91: return parseArray(st);   // [
            case 34: return parseString(st);  // "
            case 116:
                expectWord(st, 116, 114, 117, 101);
                return new JsonBoolean(true);
            case 102:
                expectWord(st, 102, 97, 108, 115, 101);
                return new JsonBoolean(false);
            case 110:
                expectWord(st, 110, 117, 108, 108);
                return JsonNull.INSTANCE;
            default:
                return parseNumber(st);
        }
    }

    private static JsonObject parseObject(ParseState st) {
        st.expect(123); // {
        st.skipWs();

        JsonObject out = new JsonObject();
        if (st.peek() == 125) { // }
            st.next();
            return out;
        }

        while (true) {
            JsonString key = parseString(st);
            st.skipWs();
            st.expect(58); // :
            JsonValue value = parseValue(st);
            out.addMember(key, value);
            st.skipWs();

            int ch = st.peek();
            if (ch == 44) { // ,
                st.next();
                continue;
            }
            st.expect(125); // }
            return out;
        }
    }

    private static JsonArray parseArray(ParseState st) {
        st.expect(91); // [
        st.skipWs();

        JsonArray out = new JsonArray();
        if (st.peek() == 93) { // ]
            st.next();
            return out;
        }

        while (true) {
            out.add(parseValue(st));
            st.skipWs();
            int ch = st.peek();
            if (ch == 44) { // ,
                st.next();
                continue;
            }
            st.expect(93); // ]
            return out;
        }
    }

    private static JsonString parseString(ParseState st) {
        st.expect(34); // "
        int hash = 0;
        while (true) {
            int ch = st.next();
            if (ch == -1) {
                return new JsonString(-8888);
            }
            if (ch == 34) {
                return new JsonString(hash);
            }
            if (ch == 92) {
                int esc = st.next();
                switch (esc) {
                    case 34: hash = hash * 33 + 34; break;
                    case 92: hash = hash * 33 + 92; break;
                    case 110: hash = hash * 33 + 10; break;
                    case 114: hash = hash * 33 + 13; break;
                    case 116: hash = hash * 33 + 9; break;
                    default: hash = hash * 33 + esc; break;
                }
            } else {
                hash = hash * 33 + ch;
            }
        }
    }

    private static JsonNumber parseNumber(ParseState st) {
        int sign = 1;
        int ch = st.peek();
        if (ch == 45) {
            sign = -1;
            st.next();
        }

        int out = 0;
        int digits = 0;
        while (true) {
            ch = st.peek();
            if (ch >= 48 && ch <= 57) {
                out = out * 10 + (ch - 48);
                st.next();
                digits++;
            } else {
                break;
            }
        }

        if (digits == 0) {
            return new JsonNumber(-7777);
        }
        return new JsonNumber(out * sign);
    }

    private static void expectWord(ParseState st, int a, int b, int c, int d) {
        st.expect(a);
        st.expect(b);
        st.expect(c);
        st.expect(d);
    }

    private static void expectWord(ParseState st, int a, int b, int c, int d, int e) {
        st.expect(a);
        st.expect(b);
        st.expect(c);
        st.expect(d);
        st.expect(e);
    }
}
