pub(crate) fn is_assignable(actual: &str, target: &str) -> bool {
    if actual == target || target == "java/lang/Object" {
        return true;
    }
    if actual.starts_with('[') {
        return target == "java/lang/Object"
            || target == "java/lang/Cloneable"
            || target == "java/io/Serializable";
    }
    false
}

pub(crate) fn is_exception_assignable(actual: &str, target: &str) -> bool {
    actual == target
        || target == "java/lang/Throwable"
        || target == "java/lang/Exception"
        || (target == "java/lang/RuntimeException"
            && (actual == "java/lang/RuntimeException"
                || actual == "java/lang/NullPointerException"
                || actual == "java/lang/ClassCastException"
                || actual == "java/lang/ArithmeticException"
                || actual == "java/lang/ArrayIndexOutOfBoundsException"
                || actual == "java/lang/NegativeArraySizeException"
                || actual == "java/lang/ArrayStoreException"))
}

#[cfg(test)]
mod tests {
    use super::{is_assignable, is_exception_assignable};

    #[test]
    fn assignable_covers_exact_object_and_array_marker_interfaces() {
        assert!(is_assignable("java/lang/String", "java/lang/String"));
        assert!(is_assignable("java/lang/String", "java/lang/Object"));
        assert!(is_assignable("[I", "java/lang/Object"));
        assert!(is_assignable("[I", "java/lang/Cloneable"));
        assert!(is_assignable("[I", "java/io/Serializable"));
        assert!(!is_assignable("java/lang/String", "java/lang/Cloneable"));
    }

    #[test]
    fn exception_assignable_covers_runtime_subtypes() {
        assert!(is_exception_assignable(
            "java/lang/NullPointerException",
            "java/lang/RuntimeException"
        ));
        assert!(is_exception_assignable(
            "java/lang/ArrayStoreException",
            "java/lang/Exception"
        ));
        assert!(!is_exception_assignable(
            "java/lang/IllegalStateException",
            "java/lang/RuntimeException"
        ));
    }
}
