use runtime::Value;

use crate::{
    stack::{pop_double, pop_float, pop_int, pop_long, pop_refish},
    InterpreterError,
};

pub(crate) fn default_value_for_descriptor(desc: &str) -> Value {
    match desc.as_bytes().first().copied() {
        Some(b'I') | Some(b'Z') | Some(b'B') | Some(b'S') | Some(b'C') => Value::Int(0),
        Some(b'J') => Value::Long(0),
        Some(b'F') => Value::Float(0.0),
        Some(b'D') => Value::Double(0.0),
        Some(b'L') | Some(b'[') => Value::Null,
        _ => Value::Int(0),
    }
}

pub(crate) fn ensure_value_matches_descriptor(
    value: Value,
    desc: &str,
) -> Result<(), InterpreterError> {
    match desc.as_bytes().first().copied() {
        Some(b'I') | Some(b'Z') | Some(b'B') | Some(b'S') | Some(b'C') => match value {
            Value::Int(_) => Ok(()),
            _ => Err(InterpreterError::TypeMismatch),
        },
        Some(b'J') => match value {
            Value::Long(_) => Ok(()),
            _ => Err(InterpreterError::TypeMismatch),
        },
        Some(b'F') => match value {
            Value::Float(_) => Ok(()),
            _ => Err(InterpreterError::TypeMismatch),
        },
        Some(b'D') => match value {
            Value::Double(_) => Ok(()),
            _ => Err(InterpreterError::TypeMismatch),
        },
        Some(b'L') | Some(b'[') => match value {
            Value::Ref(_) | Value::Null => Ok(()),
            _ => Err(InterpreterError::TypeMismatch),
        },
        _ => Err(InterpreterError::UnsupportedDescriptor(desc.to_string())),
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum ArgType {
    Int,
    Long,
    Float,
    Double,
    Ref,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum RetType {
    Int,
    Long,
    Float,
    Double,
    Ref,
    Void,
}

/// Parses method descriptors for the currently supported argument/return types.
pub(crate) fn parse_method_descriptor(
    desc: &str,
) -> Result<(Vec<ArgType>, RetType), InterpreterError> {
    let bytes = desc.as_bytes();
    if bytes.first() != Some(&b'(') {
        return Err(InterpreterError::UnsupportedDescriptor(desc.to_string()));
    }

    let mut i = 1usize;
    let mut args = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b')' => {
                i += 1;
                break;
            }
            b'I' | b'Z' | b'B' | b'S' | b'C' => {
                args.push(ArgType::Int);
                i += 1;
            }
            b'J' => {
                args.push(ArgType::Long);
                i += 1;
            }
            b'F' => {
                args.push(ArgType::Float);
                i += 1;
            }
            b'D' => {
                args.push(ArgType::Double);
                i += 1;
            }
            b'L' => {
                while i < bytes.len() && bytes[i] != b';' {
                    i += 1;
                }
                if i >= bytes.len() {
                    return Err(InterpreterError::UnsupportedDescriptor(desc.to_string()));
                }
                i += 1;
                args.push(ArgType::Ref);
            }
            b'[' => {
                i += 1;
                while i < bytes.len() && bytes[i] == b'[' {
                    i += 1;
                }
                if i >= bytes.len() {
                    return Err(InterpreterError::UnsupportedDescriptor(desc.to_string()));
                }
                if bytes[i] == b'L' {
                    while i < bytes.len() && bytes[i] != b';' {
                        i += 1;
                    }
                    if i >= bytes.len() {
                        return Err(InterpreterError::UnsupportedDescriptor(desc.to_string()));
                    }
                    i += 1;
                } else {
                    i += 1;
                }
                args.push(ArgType::Ref);
            }
            _ => return Err(InterpreterError::UnsupportedDescriptor(desc.to_string())),
        }
    }

    if i >= bytes.len() {
        return Err(InterpreterError::UnsupportedDescriptor(desc.to_string()));
    }

    let ret = match bytes[i] {
        b'V' => RetType::Void,
        b'I' | b'Z' | b'B' | b'S' | b'C' => RetType::Int,
        b'J' => RetType::Long,
        b'F' => RetType::Float,
        b'D' => RetType::Double,
        b'L' | b'[' => RetType::Ref,
        _ => return Err(InterpreterError::UnsupportedDescriptor(desc.to_string())),
    };

    Ok((args, ret))
}

pub(crate) fn pop_typed(stack: &mut Vec<Value>, ty: ArgType) -> Result<Value, InterpreterError> {
    match ty {
        ArgType::Int => Ok(Value::Int(pop_int(stack)?)),
        ArgType::Long => Ok(Value::Long(pop_long(stack)?)),
        ArgType::Float => Ok(Value::Float(pop_float(stack)?)),
        ArgType::Double => Ok(Value::Double(pop_double(stack)?)),
        ArgType::Ref => pop_refish(stack),
    }
}

pub(crate) fn arg_type_slot_width(ty: ArgType) -> usize {
    match ty {
        ArgType::Long | ArgType::Double => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_method_descriptor, ArgType, RetType};

    #[test]
    fn parses_ref_and_int_descriptor_arguments() {
        let (args, ret) =
            parse_method_descriptor("(ILjava/lang/String;[I)I").expect("descriptor should parse");
        assert_eq!(args.len(), 3);
        assert!(matches!(args[0], ArgType::Int));
        assert!(matches!(args[1], ArgType::Ref));
        assert!(matches!(args[2], ArgType::Ref));
        assert!(matches!(ret, RetType::Int));
    }

    #[test]
    fn parses_void_descriptor() {
        let (_, ret) = parse_method_descriptor("()V").expect("descriptor should parse");
        assert!(matches!(ret, RetType::Void));
    }
}
