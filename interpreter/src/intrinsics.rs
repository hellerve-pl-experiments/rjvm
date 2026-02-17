use std::collections::HashMap;

use runtime::{Heap, ObjectRef, Value};

use crate::InterpreterError;

pub enum IntrinsicInvokeResult {
    NotHandled,
    HandledVoid,
    HandledReturn(Value),
}

pub trait IntrinsicProvider {
    fn getstatic(
        &self,
        owner: &str,
        name: &str,
        desc: &str,
        system_out: Option<ObjectRef>,
    ) -> Option<Value>;

    #[allow(clippy::too_many_arguments)]
    fn invokevirtual(
        &self,
        receiver_class: &str,
        name: &str,
        desc: &str,
        receiver: ObjectRef,
        args: &[Value],
        strings: &HashMap<ObjectRef, String>,
        heap: &Heap,
    ) -> Result<IntrinsicInvokeResult, InterpreterError>;
}

pub struct DefaultIntrinsics;

impl IntrinsicProvider for DefaultIntrinsics {
    fn getstatic(
        &self,
        owner: &str,
        name: &str,
        desc: &str,
        system_out: Option<ObjectRef>,
    ) -> Option<Value> {
        if owner == "java/lang/System" && name == "out" && desc == "Ljava/io/PrintStream;" {
            return system_out.map(Value::Ref);
        }
        None
    }

    fn invokevirtual(
        &self,
        receiver_class: &str,
        name: &str,
        desc: &str,
        receiver: ObjectRef,
        args: &[Value],
        strings: &HashMap<ObjectRef, String>,
        heap: &Heap,
    ) -> Result<IntrinsicInvokeResult, InterpreterError> {
        if receiver_class == "java/io/PrintStream" && (name == "println" || name == "print") {
            if desc == "(I)V" {
                let Value::Int(v) = args
                    .first()
                    .copied()
                    .ok_or(InterpreterError::TypeMismatch)?
                else {
                    return Err(InterpreterError::TypeMismatch);
                };
                if name == "println" {
                    println!("{v}");
                } else {
                    print!("{v}");
                }
                return Ok(IntrinsicInvokeResult::HandledVoid);
            }
            if desc == "(Ljava/lang/String;)V" {
                let arg = args
                    .first()
                    .copied()
                    .ok_or(InterpreterError::TypeMismatch)?;
                match arg {
                    Value::Null => {
                        if name == "println" {
                            println!("null");
                        } else {
                            print!("null");
                        }
                    }
                    Value::Ref(r) => {
                        if let Some(s) = strings.get(&r) {
                            if name == "println" {
                                println!("{s}");
                            } else {
                                print!("{s}");
                            }
                        } else {
                            let cls = heap
                                .class_name(r)
                                .unwrap_or_else(|| "<invalid-ref>".to_string());
                            if name == "println" {
                                println!("{cls}@{}", r.0);
                            } else {
                                print!("{cls}@{}", r.0);
                            }
                        }
                    }
                    _ => return Err(InterpreterError::TypeMismatch),
                }
                return Ok(IntrinsicInvokeResult::HandledVoid);
            }
        }
        if receiver_class == "java/lang/String" && name == "length" && desc == "()I" {
            let s = strings
                .get(&receiver)
                .ok_or(InterpreterError::TypeMismatch)?;
            return Ok(IntrinsicInvokeResult::HandledReturn(Value::Int(
                s.len() as i32
            )));
        }
        if receiver_class == "java/lang/String" && name == "charAt" && desc == "(I)C" {
            let s = strings
                .get(&receiver)
                .ok_or(InterpreterError::TypeMismatch)?;
            let idx = match args.first().copied() {
                Some(Value::Int(v)) => v,
                _ => return Err(InterpreterError::TypeMismatch),
            };
            if idx < 0 {
                return Err(InterpreterError::TypeMismatch);
            }
            let i = idx as usize;
            let mut chars = s.chars();
            let ch = chars.nth(i).ok_or(InterpreterError::TypeMismatch)? as u32;
            return Ok(IntrinsicInvokeResult::HandledReturn(Value::Int(ch as i32)));
        }
        Ok(IntrinsicInvokeResult::NotHandled)
    }
}
