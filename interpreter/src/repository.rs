use classfile::ClassFile;
use std::collections::HashMap;

use crate::InterpreterError;

/// Abstraction for resolving class definitions used by the interpreter.
pub trait ClassRepository {
    fn resolve(&self, binary_name: &str) -> Result<&ClassFile, InterpreterError>;
}

/// Minimal repository used by the current single-class execution model.
pub struct SingleClassRepository<'a> {
    class_name: &'a str,
    class: &'a ClassFile,
}

impl<'a> SingleClassRepository<'a> {
    pub fn new(class_name: &'a str, class: &'a ClassFile) -> Self {
        Self { class_name, class }
    }
}

impl ClassRepository for SingleClassRepository<'_> {
    fn resolve(&self, binary_name: &str) -> Result<&ClassFile, InterpreterError> {
        if binary_name == self.class_name {
            Ok(self.class)
        } else {
            Err(InterpreterError::UnsupportedTargetClass(
                binary_name.to_string(),
            ))
        }
    }
}

pub struct MapClassRepository {
    classes: HashMap<String, ClassFile>,
}

impl MapClassRepository {
    pub fn new(classes: HashMap<String, ClassFile>) -> Self {
        Self { classes }
    }
}

impl ClassRepository for MapClassRepository {
    fn resolve(&self, binary_name: &str) -> Result<&ClassFile, InterpreterError> {
        self.classes
            .get(binary_name)
            .ok_or_else(|| InterpreterError::UnsupportedTargetClass(binary_name.to_string()))
    }
}
