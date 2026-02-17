use runtime::{ObjectRef, Value};

use crate::InterpreterError;

pub(crate) fn pop_int(stack: &mut Vec<Value>) -> Result<i32, InterpreterError> {
    match stack.pop().ok_or(InterpreterError::StackUnderflow)? {
        Value::Int(v) => Ok(v),
        _ => Err(InterpreterError::TypeMismatch),
    }
}

pub(crate) fn pop_long(stack: &mut Vec<Value>) -> Result<i64, InterpreterError> {
    match stack.pop().ok_or(InterpreterError::StackUnderflow)? {
        Value::Long(v) => Ok(v),
        _ => Err(InterpreterError::TypeMismatch),
    }
}

pub(crate) fn pop_float(stack: &mut Vec<Value>) -> Result<f32, InterpreterError> {
    match stack.pop().ok_or(InterpreterError::StackUnderflow)? {
        Value::Float(v) => Ok(v),
        _ => Err(InterpreterError::TypeMismatch),
    }
}

pub(crate) fn pop_double(stack: &mut Vec<Value>) -> Result<f64, InterpreterError> {
    match stack.pop().ok_or(InterpreterError::StackUnderflow)? {
        Value::Double(v) => Ok(v),
        _ => Err(InterpreterError::TypeMismatch),
    }
}

pub(crate) fn pop_refish(stack: &mut Vec<Value>) -> Result<Value, InterpreterError> {
    match stack.pop().ok_or(InterpreterError::StackUnderflow)? {
        v @ Value::Ref(_) | v @ Value::Null => Ok(v),
        _ => Err(InterpreterError::TypeMismatch),
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum PopRefError {
    StackUnderflow,
    TypeMismatch,
    NullPointer,
}

pub(crate) fn pop_object_ref(stack: &mut Vec<Value>) -> Result<ObjectRef, PopRefError> {
    let v = pop_refish(stack).map_err(|e| match e {
        InterpreterError::StackUnderflow => PopRefError::StackUnderflow,
        InterpreterError::TypeMismatch => PopRefError::TypeMismatch,
        _ => PopRefError::TypeMismatch,
    })?;
    match v {
        Value::Ref(r) => Ok(r),
        Value::Null => Err(PopRefError::NullPointer),
        _ => Err(PopRefError::TypeMismatch),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        pop_double, pop_float, pop_int, pop_long, pop_object_ref, pop_refish, PopRefError,
    };
    use runtime::{ObjectRef, Value};

    #[test]
    fn typed_pops_accept_matching_values() {
        let mut ints = vec![Value::Int(7)];
        assert_eq!(pop_int(&mut ints).expect("int pop"), 7);

        let mut longs = vec![Value::Long(9)];
        assert_eq!(pop_long(&mut longs).expect("long pop"), 9);

        let mut floats = vec![Value::Float(1.5)];
        assert_eq!(pop_float(&mut floats).expect("float pop"), 1.5);

        let mut doubles = vec![Value::Double(2.5)];
        assert_eq!(pop_double(&mut doubles).expect("double pop"), 2.5);
    }

    #[test]
    fn ref_pops_distinguish_ref_null_and_errors() {
        let r = ObjectRef(42);
        let mut refs = vec![Value::Ref(r)];
        assert_eq!(pop_refish(&mut refs).expect("refish pop"), Value::Ref(r));

        let mut nulls = vec![Value::Null];
        assert_eq!(
            pop_refish(&mut nulls).expect("null refish pop"),
            Value::Null
        );

        let mut bad = vec![Value::Int(1)];
        assert!(pop_refish(&mut bad).is_err());
    }

    #[test]
    fn pop_object_ref_maps_null_and_type_mismatch() {
        let mut refs = vec![Value::Ref(ObjectRef(7))];
        assert_eq!(pop_object_ref(&mut refs).expect("object ref"), ObjectRef(7));

        let mut nulls = vec![Value::Null];
        assert!(matches!(
            pop_object_ref(&mut nulls),
            Err(PopRefError::NullPointer)
        ));

        let mut bad = vec![Value::Int(3)];
        assert!(matches!(
            pop_object_ref(&mut bad),
            Err(PopRefError::TypeMismatch)
        ));
    }
}
