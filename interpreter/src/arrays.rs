use runtime::{Array, Value};

#[derive(Debug, Clone, Copy)]
pub(crate) enum ArrayOpError {
    OutOfBounds,
    TypeMismatch,
}

pub(crate) fn array_len(arr: &Array) -> usize {
    match arr {
        Array::Int(v) => v.len(),
        Array::Long(v) => v.len(),
        Array::Float(v) => v.len(),
        Array::Double(v) => v.len(),
        Array::Ref { elements, .. } => elements.len(),
        Array::Byte(v) => v.len(),
        Array::Char(v) => v.len(),
        Array::Short(v) => v.len(),
    }
}

fn array_index_to_usize(index: i32, len: usize) -> Result<usize, ArrayOpError> {
    if index < 0 {
        return Err(ArrayOpError::OutOfBounds);
    }
    let i = index as usize;
    if i >= len {
        return Err(ArrayOpError::OutOfBounds);
    }
    Ok(i)
}

pub(crate) fn load_ialike(arr: &Array, index: i32) -> Result<i32, ArrayOpError> {
    match arr {
        Array::Int(v) => {
            let i = array_index_to_usize(index, v.len())?;
            Ok(v[i])
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn load_laload(arr: &Array, index: i32) -> Result<i64, ArrayOpError> {
    match arr {
        Array::Long(v) => {
            let i = array_index_to_usize(index, v.len())?;
            Ok(v[i])
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn load_faload(arr: &Array, index: i32) -> Result<f32, ArrayOpError> {
    match arr {
        Array::Float(v) => {
            let i = array_index_to_usize(index, v.len())?;
            Ok(v[i])
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn load_daload(arr: &Array, index: i32) -> Result<f64, ArrayOpError> {
    match arr {
        Array::Double(v) => {
            let i = array_index_to_usize(index, v.len())?;
            Ok(v[i])
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn load_aaload(arr: &Array, index: i32) -> Result<Value, ArrayOpError> {
    match arr {
        Array::Ref { elements, .. } => {
            let i = array_index_to_usize(index, elements.len())?;
            Ok(match elements[i] {
                Some(r) => Value::Ref(r),
                None => Value::Null,
            })
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn load_balike(arr: &Array, index: i32) -> Result<i32, ArrayOpError> {
    match arr {
        Array::Byte(v) => {
            let i = array_index_to_usize(index, v.len())?;
            Ok(v[i] as i32)
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn load_caload(arr: &Array, index: i32) -> Result<i32, ArrayOpError> {
    match arr {
        Array::Char(v) => {
            let i = array_index_to_usize(index, v.len())?;
            Ok(v[i] as i32)
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn load_saload(arr: &Array, index: i32) -> Result<i32, ArrayOpError> {
    match arr {
        Array::Short(v) => {
            let i = array_index_to_usize(index, v.len())?;
            Ok(v[i] as i32)
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn store_iastore(arr: &mut Array, index: i32, value: i32) -> Result<(), ArrayOpError> {
    match arr {
        Array::Int(v) => {
            let i = array_index_to_usize(index, v.len())?;
            v[i] = value;
            Ok(())
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn store_lastore(arr: &mut Array, index: i32, value: i64) -> Result<(), ArrayOpError> {
    match arr {
        Array::Long(v) => {
            let i = array_index_to_usize(index, v.len())?;
            v[i] = value;
            Ok(())
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn store_fastore(arr: &mut Array, index: i32, value: f32) -> Result<(), ArrayOpError> {
    match arr {
        Array::Float(v) => {
            let i = array_index_to_usize(index, v.len())?;
            v[i] = value;
            Ok(())
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn store_dastore(arr: &mut Array, index: i32, value: f64) -> Result<(), ArrayOpError> {
    match arr {
        Array::Double(v) => {
            let i = array_index_to_usize(index, v.len())?;
            v[i] = value;
            Ok(())
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn store_aastore(arr: &mut Array, index: i32, value: Value) -> Result<(), ArrayOpError> {
    match arr {
        Array::Ref { elements, .. } => {
            let i = array_index_to_usize(index, elements.len())?;
            match value {
                Value::Null => {
                    elements[i] = None;
                    Ok(())
                }
                Value::Ref(r) => {
                    elements[i] = Some(r);
                    Ok(())
                }
                _ => Err(ArrayOpError::TypeMismatch),
            }
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn store_bastore(arr: &mut Array, index: i32, value: i32) -> Result<(), ArrayOpError> {
    match arr {
        Array::Byte(v) => {
            let i = array_index_to_usize(index, v.len())?;
            v[i] = value as i8;
            Ok(())
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn store_castore(arr: &mut Array, index: i32, value: i32) -> Result<(), ArrayOpError> {
    match arr {
        Array::Char(v) => {
            let i = array_index_to_usize(index, v.len())?;
            v[i] = value as u16;
            Ok(())
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}

pub(crate) fn store_sastore(arr: &mut Array, index: i32, value: i32) -> Result<(), ArrayOpError> {
    match arr {
        Array::Short(v) => {
            let i = array_index_to_usize(index, v.len())?;
            v[i] = value as i16;
            Ok(())
        }
        _ => Err(ArrayOpError::TypeMismatch),
    }
}
