//! JVM interpreter core for the supported Java 7 subset.

mod arrays;
mod decode;
mod descriptors;
mod intrinsics;
mod repository;
mod stack;
mod typecheck;

use std::collections::HashMap;

use classfile::{ClassFile, CpInfo};
use runtime::{Array, FieldKey, Heap, Object, ObjectRef, Value};
use thiserror::Error;

use arrays::{
    array_len, load_aaload, load_balike, load_caload, load_daload, load_faload, load_ialike,
    load_laload, load_saload, store_aastore, store_bastore, store_castore, store_dastore,
    store_fastore, store_iastore, store_lastore, store_sastore, ArrayOpError,
};
use decode::{
    branch_target, branch_target_i32, parse_lookupswitch, parse_tableswitch, read_i16, read_i32,
    read_i8, read_u16, read_u8,
};
use descriptors::{
    arg_type_slot_width, default_value_for_descriptor, ensure_value_matches_descriptor,
    parse_method_descriptor, pop_typed,
};
use intrinsics::{DefaultIntrinsics, IntrinsicInvokeResult, IntrinsicProvider};
pub use repository::{ClassRepository, MapClassRepository, SingleClassRepository};
use stack::{pop_double, pop_float, pop_int, pop_long, pop_object_ref, pop_refish, PopRefError};
use typecheck::{is_assignable, is_exception_assignable};

const ACC_STATIC: u16 = 0x0008;
const MAIN_ARGS_DESC: &str = "([Ljava/lang/String;)V";
const MAIN_INT_DESC: &str = "()I";

#[derive(Debug, Error)]
pub enum InterpreterError {
    #[error("missing method: {0}{1}")]
    MissingMethod(String, String),
    #[error("method has no Code attribute")]
    MissingCode,
    #[error("unsupported opcode 0x{0:02x} at pc={1}")]
    UnsupportedOpcode(u8, usize),
    #[error("operand stack underflow")]
    StackUnderflow,
    #[error("type mismatch on operand stack")]
    TypeMismatch,
    #[error("local variable index out of bounds: {0}")]
    LocalOutOfBounds(usize),
    #[error("branch target out of bounds: {0}")]
    InvalidBranch(isize),
    #[error("pc out of bounds")]
    PcOutOfBounds,
    #[error("unsupported method descriptor: {0}")]
    UnsupportedDescriptor(String),
    #[error("unsupported target class: {0}")]
    UnsupportedTargetClass(String),
    #[error("uncaught Java exception: {0}")]
    UncaughtJavaException(String),
}

#[derive(Debug)]
pub struct ExecResult {
    pub exit_code: i32,
}

#[derive(Debug)]
struct Frame {
    class_name: String,
    method_index: usize,
    pc: usize,
    locals: Vec<Value>,
    stack: Vec<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InitState {
    Uninitialized,
    Initializing,
    Initialized,
}

pub fn execute_main(
    class: &ClassFile,
    app_args: &[String],
) -> Result<ExecResult, InterpreterError> {
    let class_name = class
        .class_name()
        .map_err(|_| InterpreterError::TypeMismatch)?
        .to_string();
    let repo = SingleClassRepository::new(&class_name, class);
    execute_main_with_repo(&class_name, &repo, app_args)
}

pub fn execute_main_with_repo(
    main_class_name: &str,
    repo: &dyn ClassRepository,
    app_args: &[String],
) -> Result<ExecResult, InterpreterError> {
    let main_class = repo.resolve(main_class_name)?;
    let mut vm = Vm::new(repo, Box::new(DefaultIntrinsics))?;
    vm.ensure_initialized_class(main_class_name)?;

    let main_args_idx = main_class
        .find_method_index("main", MAIN_ARGS_DESC)
        .map_err(|_| {
            InterpreterError::MissingMethod("main".to_string(), MAIN_ARGS_DESC.to_string())
        })?;
    if let Some(main_idx) = main_args_idx {
        let args_ref = vm.build_main_args_array(app_args);
        let ret = vm.execute_method(
            main_class_name.to_string(),
            main_idx,
            vec![Value::Ref(args_ref)],
        )?;
        if ret.is_some() {
            return Err(InterpreterError::TypeMismatch);
        }
        return Ok(ExecResult { exit_code: 0 });
    }

    let main_idx = main_class
        .find_method_index("main", MAIN_INT_DESC)
        .map_err(|_| {
            InterpreterError::MissingMethod("main".to_string(), MAIN_INT_DESC.to_string())
        })?
        .ok_or_else(|| {
            InterpreterError::MissingMethod("main".to_string(), MAIN_INT_DESC.to_string())
        })?;

    let ret = vm.execute_method(main_class_name.to_string(), main_idx, vec![])?;
    match ret {
        Some(Value::Int(v)) => Ok(ExecResult { exit_code: v }),
        Some(_) => Err(InterpreterError::TypeMismatch),
        None => Ok(ExecResult { exit_code: 0 }),
    }
}

struct Vm<'a> {
    repo: &'a dyn ClassRepository,
    heap: Heap,
    static_fields: HashMap<FieldKey, Value>,
    init_states: HashMap<String, InitState>,
    strings: HashMap<ObjectRef, String>,
    system_out: Option<ObjectRef>,
    gc_allocations_since_collect: usize,
    gc_threshold: usize,
    intrinsics: Box<dyn IntrinsicProvider>,
}

impl<'a> Vm<'a> {
    fn new(
        repo: &'a dyn ClassRepository,
        intrinsics: Box<dyn IntrinsicProvider>,
    ) -> Result<Self, InterpreterError> {
        let mut vm = Self {
            repo,
            heap: Heap::default(),
            static_fields: HashMap::new(),
            init_states: HashMap::new(),
            strings: HashMap::new(),
            system_out: None,
            gc_allocations_since_collect: 0,
            gc_threshold: std::env::var("RJVM_GC_THRESHOLD")
                .ok()
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|v| *v > 0)
                .unwrap_or(32),
            intrinsics,
        };
        vm.initialize_intrinsics();
        Ok(vm)
    }

    fn initialize_intrinsics(&mut self) {
        let out = self.alloc_object(Object {
            class_name: "java/io/PrintStream".to_string(),
            fields: HashMap::new(),
        });
        self.system_out = Some(out);
    }

    fn build_main_args_array(&mut self, app_args: &[String]) -> ObjectRef {
        let mut elements = Vec::with_capacity(app_args.len());
        for arg in app_args {
            elements.push(Some(self.alloc_string_literal(arg)));
        }
        self.alloc_array(Array::Ref {
            component: "Ljava/lang/String;".to_string(),
            elements,
        })
    }

    /// Initializes declared static fields to JVM default values before `<clinit>` runs.
    fn initialize_static_defaults_for_class(
        &mut self,
        class_name: &str,
    ) -> Result<(), InterpreterError> {
        let class = self.repo.resolve(class_name)?;
        let owner = class
            .class_name()
            .map_err(|_| InterpreterError::TypeMismatch)?
            .to_string();

        for f in &class.fields {
            if f.access_flags & ACC_STATIC == 0 {
                continue;
            }
            let name = class
                .constant_pool
                .utf8(f.name_index)
                .map_err(|_| InterpreterError::TypeMismatch)?
                .to_string();
            let desc = class
                .constant_pool
                .utf8(f.descriptor_index)
                .map_err(|_| InterpreterError::TypeMismatch)?
                .to_string();
            let key = FieldKey {
                owner: owner.clone(),
                name,
                desc: desc.clone(),
            };
            self.static_fields
                .entry(key)
                .or_insert_with(|| default_value_for_descriptor(&desc));
        }
        Ok(())
    }

    /// Runs class initialization once per class, invoking `<clinit>` if present.
    fn ensure_initialized_class(&mut self, class_name: &str) -> Result<(), InterpreterError> {
        let state = self
            .init_states
            .get(class_name)
            .copied()
            .unwrap_or(InitState::Uninitialized);
        match state {
            InitState::Initialized | InitState::Initializing => return Ok(()),
            InitState::Uninitialized => {}
        }

        self.initialize_static_defaults_for_class(class_name)?;
        self.init_states
            .insert(class_name.to_string(), InitState::Initializing);
        let clinit = self
            .repo
            .resolve(class_name)?
            .find_method_index("<clinit>", "()V")
            .map_err(|_| InterpreterError::TypeMismatch)?;
        if let Some(idx) = clinit {
            match self.execute_method(class_name.to_string(), idx, vec![]) {
                Ok(None) => {}
                Ok(Some(_)) => {
                    self.init_states
                        .insert(class_name.to_string(), InitState::Uninitialized);
                    return Err(InterpreterError::TypeMismatch);
                }
                Err(err) => {
                    self.init_states
                        .insert(class_name.to_string(), InitState::Uninitialized);
                    return Err(err);
                }
            }
        }
        self.init_states
            .insert(class_name.to_string(), InitState::Initialized);
        Ok(())
    }

    /// Executes one method invocation and returns the optional return value.
    fn execute_method(
        &mut self,
        entry_class_name: String,
        entry_method_index: usize,
        args: Vec<Value>,
    ) -> Result<Option<Value>, InterpreterError> {
        let mut frames = vec![self.new_frame(entry_class_name, entry_method_index, args)?];

        loop {
            if frames.is_empty() {
                return Ok(None);
            }
            self.maybe_collect_garbage(&frames);

            let fi = frames.len() - 1;
            let frame_class_name = frames[fi].class_name.clone();
            let method_index = frames[fi].method_index;
            let current_class = self.repo.resolve(&frame_class_name)?;
            let code = self.method_code(current_class, method_index)?.to_vec();
            let op_pc = frames[fi].pc;
            if op_pc >= code.len() {
                return Err(InterpreterError::PcOutOfBounds);
            }
            let op = code[op_pc];
            if self.handle_switch_op(op, &code, op_pc, &mut frames[fi])? {
                continue;
            }

            match op {
                0x00 => {
                    // nop
                    frames[fi].pc += 1;
                }
                0x01 => {
                    frames[fi].stack.push(Value::Null);
                    frames[fi].pc += 1;
                }
                0x02 => {
                    frames[fi].stack.push(Value::Int(-1));
                    frames[fi].pc += 1;
                }
                0x03..=0x08 => {
                    let v = (op as i32) - 0x03;
                    frames[fi].stack.push(Value::Int(v));
                    frames[fi].pc += 1;
                }
                0x09..=0x0a => {
                    let v = (op - 0x09) as i64;
                    frames[fi].stack.push(Value::Long(v));
                    frames[fi].pc += 1;
                }
                0x0b..=0x0d => {
                    let v = (op - 0x0b) as f32;
                    frames[fi].stack.push(Value::Float(v));
                    frames[fi].pc += 1;
                }
                0x0e..=0x0f => {
                    let v = (op - 0x0e) as f64;
                    frames[fi].stack.push(Value::Double(v));
                    frames[fi].pc += 1;
                }
                0x10 => {
                    let b = read_i8(&code, op_pc + 1)? as i32;
                    frames[fi].stack.push(Value::Int(b));
                    frames[fi].pc += 2;
                }
                0x11 => {
                    let s = read_i16(&code, op_pc + 1)? as i32;
                    frames[fi].stack.push(Value::Int(s));
                    frames[fi].pc += 3;
                }
                0x12 => {
                    // ldc: push int or string constant from constant pool.
                    let cp_index = read_u8(&code, op_pc + 1)? as u16;
                    let v = self.ldc_value(current_class, cp_index)?;
                    frames[fi].stack.push(v);
                    frames[fi].pc += 2;
                }
                0x13 => {
                    // ldc_w: wide index form of ldc.
                    let cp_index = read_u16(&code, op_pc + 1)?;
                    let v = self.ldc_value(current_class, cp_index)?;
                    frames[fi].stack.push(v);
                    frames[fi].pc += 3;
                }
                0x14 => {
                    // ldc2_w: load long/double constants.
                    let cp_index = read_u16(&code, op_pc + 1)?;
                    let v = self.ldc2_value(current_class, cp_index)?;
                    frames[fi].stack.push(v);
                    frames[fi].pc += 3;
                }
                0x15 => {
                    let idx = read_u8(&code, op_pc + 1)? as usize;
                    let v = *frames[fi]
                        .locals
                        .get(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    frames[fi].stack.push(v);
                    frames[fi].pc += 2;
                }
                0x16 => {
                    let idx = read_u8(&code, op_pc + 1)? as usize;
                    let v = *frames[fi]
                        .locals
                        .get(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    match v {
                        Value::Long(_) => frames[fi].stack.push(v),
                        _ => return Err(InterpreterError::TypeMismatch),
                    }
                    frames[fi].pc += 2;
                }
                0x17 => {
                    let idx = read_u8(&code, op_pc + 1)? as usize;
                    let v = *frames[fi]
                        .locals
                        .get(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    match v {
                        Value::Float(_) => frames[fi].stack.push(v),
                        _ => return Err(InterpreterError::TypeMismatch),
                    }
                    frames[fi].pc += 2;
                }
                0x18 => {
                    let idx = read_u8(&code, op_pc + 1)? as usize;
                    let v = *frames[fi]
                        .locals
                        .get(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    match v {
                        Value::Double(_) => frames[fi].stack.push(v),
                        _ => return Err(InterpreterError::TypeMismatch),
                    }
                    frames[fi].pc += 2;
                }
                0x19 => {
                    let idx = read_u8(&code, op_pc + 1)? as usize;
                    let v = *frames[fi]
                        .locals
                        .get(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    match v {
                        Value::Ref(_) | Value::Null | Value::ReturnAddress(_) => {
                            frames[fi].stack.push(v)
                        }
                        _ => return Err(InterpreterError::TypeMismatch),
                    }
                    frames[fi].pc += 2;
                }
                0x1a..=0x1d => {
                    let idx = (op - 0x1a) as usize;
                    let v = *frames[fi]
                        .locals
                        .get(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    frames[fi].stack.push(v);
                    frames[fi].pc += 1;
                }
                0x1e..=0x21 => {
                    let idx = (op - 0x1e) as usize;
                    let v = *frames[fi]
                        .locals
                        .get(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    match v {
                        Value::Long(_) => frames[fi].stack.push(v),
                        _ => return Err(InterpreterError::TypeMismatch),
                    }
                    frames[fi].pc += 1;
                }
                0x22..=0x25 => {
                    let idx = (op - 0x22) as usize;
                    let v = *frames[fi]
                        .locals
                        .get(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    match v {
                        Value::Float(_) => frames[fi].stack.push(v),
                        _ => return Err(InterpreterError::TypeMismatch),
                    }
                    frames[fi].pc += 1;
                }
                0x26..=0x29 => {
                    let idx = (op - 0x26) as usize;
                    let v = *frames[fi]
                        .locals
                        .get(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    match v {
                        Value::Double(_) => frames[fi].stack.push(v),
                        _ => return Err(InterpreterError::TypeMismatch),
                    }
                    frames[fi].pc += 1;
                }
                0x2a..=0x2d => {
                    let idx = (op - 0x2a) as usize;
                    let v = *frames[fi]
                        .locals
                        .get(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    match v {
                        Value::Ref(_) | Value::Null | Value::ReturnAddress(_) => {
                            frames[fi].stack.push(v)
                        }
                        _ => return Err(InterpreterError::TypeMismatch),
                    }
                    frames[fi].pc += 1;
                }
                0x36 => {
                    let idx = read_u8(&code, op_pc + 1)? as usize;
                    let v = pop_int(&mut frames[fi].stack)?;
                    let slot = frames[fi]
                        .locals
                        .get_mut(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    *slot = Value::Int(v);
                    frames[fi].pc += 2;
                }
                0x37 => {
                    let idx = read_u8(&code, op_pc + 1)? as usize;
                    let v = pop_long(&mut frames[fi].stack)?;
                    write_local_category2(&mut frames[fi].locals, idx, Value::Long(v))?;
                    frames[fi].pc += 2;
                }
                0x38 => {
                    let idx = read_u8(&code, op_pc + 1)? as usize;
                    let v = pop_float(&mut frames[fi].stack)?;
                    let slot = frames[fi]
                        .locals
                        .get_mut(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    *slot = Value::Float(v);
                    frames[fi].pc += 2;
                }
                0x39 => {
                    let idx = read_u8(&code, op_pc + 1)? as usize;
                    let v = pop_double(&mut frames[fi].stack)?;
                    write_local_category2(&mut frames[fi].locals, idx, Value::Double(v))?;
                    frames[fi].pc += 2;
                }
                0x3a => {
                    let idx = read_u8(&code, op_pc + 1)? as usize;
                    let v = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    match v {
                        Value::Ref(_) | Value::Null | Value::ReturnAddress(_) => {}
                        _ => return Err(InterpreterError::TypeMismatch),
                    }
                    let slot = frames[fi]
                        .locals
                        .get_mut(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    *slot = v;
                    frames[fi].pc += 2;
                }
                0x3b..=0x3e => {
                    let idx = (op - 0x3b) as usize;
                    let v = pop_int(&mut frames[fi].stack)?;
                    let slot = frames[fi]
                        .locals
                        .get_mut(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    *slot = Value::Int(v);
                    frames[fi].pc += 1;
                }
                0x3f..=0x42 => {
                    let idx = (op - 0x3f) as usize;
                    let v = pop_long(&mut frames[fi].stack)?;
                    write_local_category2(&mut frames[fi].locals, idx, Value::Long(v))?;
                    frames[fi].pc += 1;
                }
                0x43..=0x46 => {
                    let idx = (op - 0x43) as usize;
                    let v = pop_float(&mut frames[fi].stack)?;
                    let slot = frames[fi]
                        .locals
                        .get_mut(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    *slot = Value::Float(v);
                    frames[fi].pc += 1;
                }
                0x47..=0x4a => {
                    let idx = (op - 0x47) as usize;
                    let v = pop_double(&mut frames[fi].stack)?;
                    write_local_category2(&mut frames[fi].locals, idx, Value::Double(v))?;
                    frames[fi].pc += 1;
                }
                0x4b..=0x4e => {
                    let idx = (op - 0x4b) as usize;
                    let v = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    match v {
                        Value::Ref(_) | Value::Null | Value::ReturnAddress(_) => {}
                        _ => return Err(InterpreterError::TypeMismatch),
                    }
                    let slot = frames[fi]
                        .locals
                        .get_mut(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    *slot = v;
                    frames[fi].pc += 1;
                }
                0x57 => {
                    frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    frames[fi].pc += 1;
                }
                0x58 => {
                    // pop2: pop one category-2 value or two category-1 values.
                    let v1 = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    if !is_category2(&v1) {
                        frames[fi]
                            .stack
                            .pop()
                            .ok_or(InterpreterError::StackUnderflow)?;
                    }
                    frames[fi].pc += 1;
                }
                0x59 => {
                    let top = *frames[fi]
                        .stack
                        .last()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    frames[fi].stack.push(top);
                    frames[fi].pc += 1;
                }
                0x5a => {
                    // dup_x1: ..., v2, v1 -> ..., v1, v2, v1 (both category-1).
                    let v1 = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    let v2 = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    if is_category2(&v1) || is_category2(&v2) {
                        return Err(InterpreterError::TypeMismatch);
                    }
                    frames[fi].stack.push(v1);
                    frames[fi].stack.push(v2);
                    frames[fi].stack.push(v1);
                    frames[fi].pc += 1;
                }
                0x5b => {
                    // dup_x2 supports two forms depending on category width.
                    let v1 = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    let v2 = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    if is_category2(&v1) {
                        return Err(InterpreterError::TypeMismatch);
                    }
                    if is_category2(&v2) {
                        // ..., v2(cat2), v1(cat1) -> ..., v1, v2, v1
                        frames[fi].stack.push(v1);
                        frames[fi].stack.push(v2);
                        frames[fi].stack.push(v1);
                    } else {
                        // ..., v3, v2, v1 -> ..., v1, v3, v2, v1
                        let v3 = frames[fi]
                            .stack
                            .pop()
                            .ok_or(InterpreterError::StackUnderflow)?;
                        if is_category2(&v3) {
                            return Err(InterpreterError::TypeMismatch);
                        }
                        frames[fi].stack.push(v1);
                        frames[fi].stack.push(v3);
                        frames[fi].stack.push(v2);
                        frames[fi].stack.push(v1);
                    }
                    frames[fi].pc += 1;
                }
                0x5c => {
                    // dup2: duplicate top one category-2 value or two category-1 values.
                    let v1 = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    if is_category2(&v1) {
                        frames[fi].stack.push(v1);
                        frames[fi].stack.push(v1);
                    } else {
                        let v2 = frames[fi]
                            .stack
                            .pop()
                            .ok_or(InterpreterError::StackUnderflow)?;
                        if is_category2(&v2) {
                            return Err(InterpreterError::TypeMismatch);
                        }
                        frames[fi].stack.push(v2);
                        frames[fi].stack.push(v1);
                        frames[fi].stack.push(v2);
                        frames[fi].stack.push(v1);
                    }
                    frames[fi].pc += 1;
                }
                0x5d => {
                    // dup2_x1 supports two forms depending on category width.
                    let v1 = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    if is_category2(&v1) {
                        return Err(InterpreterError::TypeMismatch);
                    }
                    let v2 = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    if is_category2(&v2) {
                        // ..., v2(cat2), v1(cat1) -> ..., v1, v2, v1
                        frames[fi].stack.push(v1);
                        frames[fi].stack.push(v2);
                        frames[fi].stack.push(v1);
                    } else {
                        // ..., v3, v2, v1 -> ..., v2, v1, v3, v2, v1
                        let v3 = frames[fi]
                            .stack
                            .pop()
                            .ok_or(InterpreterError::StackUnderflow)?;
                        if is_category2(&v3) {
                            return Err(InterpreterError::TypeMismatch);
                        }
                        frames[fi].stack.push(v2);
                        frames[fi].stack.push(v1);
                        frames[fi].stack.push(v3);
                        frames[fi].stack.push(v2);
                        frames[fi].stack.push(v1);
                    }
                    frames[fi].pc += 1;
                }
                0x5e => {
                    // dup2_x2 with all four JVMS forms.
                    let v1 = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    if is_category2(&v1) {
                        // form 4: ..., v2(cat2), v1(cat2) -> ..., v1, v2, v1
                        let v2 = frames[fi]
                            .stack
                            .pop()
                            .ok_or(InterpreterError::StackUnderflow)?;
                        if !is_category2(&v2) {
                            return Err(InterpreterError::TypeMismatch);
                        }
                        frames[fi].stack.push(v1);
                        frames[fi].stack.push(v2);
                        frames[fi].stack.push(v1);
                    } else {
                        let v2 = frames[fi]
                            .stack
                            .pop()
                            .ok_or(InterpreterError::StackUnderflow)?;
                        if is_category2(&v2) {
                            // form 3: ..., v3(cat1), v2(cat2), v1(cat1) -> ..., v1, v3, v2, v1
                            let v3 = frames[fi]
                                .stack
                                .pop()
                                .ok_or(InterpreterError::StackUnderflow)?;
                            if is_category2(&v3) {
                                return Err(InterpreterError::TypeMismatch);
                            }
                            frames[fi].stack.push(v1);
                            frames[fi].stack.push(v3);
                            frames[fi].stack.push(v2);
                            frames[fi].stack.push(v1);
                        } else {
                            let v3 = frames[fi]
                                .stack
                                .pop()
                                .ok_or(InterpreterError::StackUnderflow)?;
                            if is_category2(&v3) {
                                // form 2: ..., v3(cat2), v2(cat1), v1(cat1) -> ..., v2, v1, v3, v2, v1
                                frames[fi].stack.push(v2);
                                frames[fi].stack.push(v1);
                                frames[fi].stack.push(v3);
                                frames[fi].stack.push(v2);
                                frames[fi].stack.push(v1);
                            } else {
                                // form 1: ..., v4, v3, v2, v1 -> ..., v2, v1, v4, v3, v2, v1
                                let v4 = frames[fi]
                                    .stack
                                    .pop()
                                    .ok_or(InterpreterError::StackUnderflow)?;
                                if is_category2(&v4) {
                                    return Err(InterpreterError::TypeMismatch);
                                }
                                frames[fi].stack.push(v2);
                                frames[fi].stack.push(v1);
                                frames[fi].stack.push(v4);
                                frames[fi].stack.push(v3);
                                frames[fi].stack.push(v2);
                                frames[fi].stack.push(v1);
                            }
                        }
                    }
                    frames[fi].pc += 1;
                }
                0x5f => {
                    let a = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    let b = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    frames[fi].stack.push(a);
                    frames[fi].stack.push(b);
                    frames[fi].pc += 1;
                }
                0x60 => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_int(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Int(l.wrapping_add(r)));
                    frames[fi].pc += 1;
                }
                0x61 => {
                    let r = pop_long(&mut frames[fi].stack)?;
                    let l = pop_long(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Long(l.wrapping_add(r)));
                    frames[fi].pc += 1;
                }
                0x62 => {
                    let r = pop_float(&mut frames[fi].stack)?;
                    let l = pop_float(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Float(l + r));
                    frames[fi].pc += 1;
                }
                0x63 => {
                    let r = pop_double(&mut frames[fi].stack)?;
                    let l = pop_double(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Double(l + r));
                    frames[fi].pc += 1;
                }
                0x64 => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_int(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Int(l.wrapping_sub(r)));
                    frames[fi].pc += 1;
                }
                0x65 => {
                    let r = pop_long(&mut frames[fi].stack)?;
                    let l = pop_long(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Long(l.wrapping_sub(r)));
                    frames[fi].pc += 1;
                }
                0x66 => {
                    let r = pop_float(&mut frames[fi].stack)?;
                    let l = pop_float(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Float(l - r));
                    frames[fi].pc += 1;
                }
                0x67 => {
                    let r = pop_double(&mut frames[fi].stack)?;
                    let l = pop_double(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Double(l - r));
                    frames[fi].pc += 1;
                }
                0x68 => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_int(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Int(l.wrapping_mul(r)));
                    frames[fi].pc += 1;
                }
                0x69 => {
                    let r = pop_long(&mut frames[fi].stack)?;
                    let l = pop_long(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Long(l.wrapping_mul(r)));
                    frames[fi].pc += 1;
                }
                0x6a => {
                    let r = pop_float(&mut frames[fi].stack)?;
                    let l = pop_float(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Float(l * r));
                    frames[fi].pc += 1;
                }
                0x6b => {
                    let r = pop_double(&mut frames[fi].stack)?;
                    let l = pop_double(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Double(l * r));
                    frames[fi].pc += 1;
                }
                0x6c => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_int(&mut frames[fi].stack)?;
                    if r == 0 {
                        let ex = self.alloc_exception("java/lang/ArithmeticException");
                        self.throw_exception(&mut frames, ex, op_pc)?;
                        continue;
                    }
                    frames[fi].stack.push(Value::Int(l.wrapping_div(r)));
                    frames[fi].pc += 1;
                }
                0x6d => {
                    let r = pop_long(&mut frames[fi].stack)?;
                    let l = pop_long(&mut frames[fi].stack)?;
                    if r == 0 {
                        let ex = self.alloc_exception("java/lang/ArithmeticException");
                        self.throw_exception(&mut frames, ex, op_pc)?;
                        continue;
                    }
                    frames[fi].stack.push(Value::Long(l.wrapping_div(r)));
                    frames[fi].pc += 1;
                }
                0x6e => {
                    let r = pop_float(&mut frames[fi].stack)?;
                    let l = pop_float(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Float(l / r));
                    frames[fi].pc += 1;
                }
                0x6f => {
                    let r = pop_double(&mut frames[fi].stack)?;
                    let l = pop_double(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Double(l / r));
                    frames[fi].pc += 1;
                }
                0x70 => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_int(&mut frames[fi].stack)?;
                    if r == 0 {
                        let ex = self.alloc_exception("java/lang/ArithmeticException");
                        self.throw_exception(&mut frames, ex, op_pc)?;
                        continue;
                    }
                    frames[fi].stack.push(Value::Int(l.wrapping_rem(r)));
                    frames[fi].pc += 1;
                }
                0x71 => {
                    let r = pop_long(&mut frames[fi].stack)?;
                    let l = pop_long(&mut frames[fi].stack)?;
                    if r == 0 {
                        let ex = self.alloc_exception("java/lang/ArithmeticException");
                        self.throw_exception(&mut frames, ex, op_pc)?;
                        continue;
                    }
                    frames[fi].stack.push(Value::Long(l.wrapping_rem(r)));
                    frames[fi].pc += 1;
                }
                0x72 => {
                    let r = pop_float(&mut frames[fi].stack)?;
                    let l = pop_float(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Float(l % r));
                    frames[fi].pc += 1;
                }
                0x73 => {
                    let r = pop_double(&mut frames[fi].stack)?;
                    let l = pop_double(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Double(l % r));
                    frames[fi].pc += 1;
                }
                0x74 => {
                    let v = pop_int(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Int(v.wrapping_neg()));
                    frames[fi].pc += 1;
                }
                0x75 => {
                    let v = pop_long(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Long(v.wrapping_neg()));
                    frames[fi].pc += 1;
                }
                0x76 => {
                    let v = pop_float(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Float(-v));
                    frames[fi].pc += 1;
                }
                0x77 => {
                    let v = pop_double(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Double(-v));
                    frames[fi].pc += 1;
                }
                0x78 => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_int(&mut frames[fi].stack)?;
                    frames[fi]
                        .stack
                        .push(Value::Int(l.wrapping_shl((r & 0x1f) as u32)));
                    frames[fi].pc += 1;
                }
                0x79 => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_long(&mut frames[fi].stack)?;
                    frames[fi]
                        .stack
                        .push(Value::Long(l.wrapping_shl((r & 0x3f) as u32)));
                    frames[fi].pc += 1;
                }
                0x7a => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_int(&mut frames[fi].stack)?;
                    frames[fi]
                        .stack
                        .push(Value::Int(l.wrapping_shr((r & 0x1f) as u32)));
                    frames[fi].pc += 1;
                }
                0x7b => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_long(&mut frames[fi].stack)?;
                    frames[fi]
                        .stack
                        .push(Value::Long(l.wrapping_shr((r & 0x3f) as u32)));
                    frames[fi].pc += 1;
                }
                0x7c => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_int(&mut frames[fi].stack)?;
                    frames[fi]
                        .stack
                        .push(Value::Int(((l as u32) >> (r & 0x1f)) as i32));
                    frames[fi].pc += 1;
                }
                0x7d => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_long(&mut frames[fi].stack)?;
                    frames[fi]
                        .stack
                        .push(Value::Long(((l as u64) >> (r & 0x3f)) as i64));
                    frames[fi].pc += 1;
                }
                0x7e => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_int(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Int(l & r));
                    frames[fi].pc += 1;
                }
                0x7f => {
                    let r = pop_long(&mut frames[fi].stack)?;
                    let l = pop_long(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Long(l & r));
                    frames[fi].pc += 1;
                }
                0x80 => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_int(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Int(l | r));
                    frames[fi].pc += 1;
                }
                0x81 => {
                    let r = pop_long(&mut frames[fi].stack)?;
                    let l = pop_long(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Long(l | r));
                    frames[fi].pc += 1;
                }
                0x82 => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_int(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Int(l ^ r));
                    frames[fi].pc += 1;
                }
                0x83 => {
                    let r = pop_long(&mut frames[fi].stack)?;
                    let l = pop_long(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Long(l ^ r));
                    frames[fi].pc += 1;
                }
                0x84 => {
                    let idx = read_u8(&code, op_pc + 1)? as usize;
                    let c = read_i8(&code, op_pc + 2)? as i32;
                    let slot = frames[fi]
                        .locals
                        .get_mut(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    let base = match slot {
                        Value::Int(v) => *v,
                        _ => return Err(InterpreterError::TypeMismatch),
                    };
                    *slot = Value::Int(base.wrapping_add(c));
                    frames[fi].pc += 3;
                }
                0x85 => {
                    let v = pop_int(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Long(v as i64));
                    frames[fi].pc += 1;
                }
                0x86 => {
                    let v = pop_int(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Float(v as f32));
                    frames[fi].pc += 1;
                }
                0x87 => {
                    let v = pop_int(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Double(v as f64));
                    frames[fi].pc += 1;
                }
                0x88 => {
                    let v = pop_long(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Int(v as i32));
                    frames[fi].pc += 1;
                }
                0x89 => {
                    let v = pop_long(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Float(v as f32));
                    frames[fi].pc += 1;
                }
                0x8a => {
                    let v = pop_long(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Double(v as f64));
                    frames[fi].pc += 1;
                }
                0x8b => {
                    let v = pop_float(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Int(v as i32));
                    frames[fi].pc += 1;
                }
                0x8c => {
                    let v = pop_float(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Long(v as i64));
                    frames[fi].pc += 1;
                }
                0x8d => {
                    let v = pop_float(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Double(v as f64));
                    frames[fi].pc += 1;
                }
                0x8e => {
                    let v = pop_double(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Int(v as i32));
                    frames[fi].pc += 1;
                }
                0x8f => {
                    let v = pop_double(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Long(v as i64));
                    frames[fi].pc += 1;
                }
                0x90 => {
                    let v = pop_double(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Float(v as f32));
                    frames[fi].pc += 1;
                }
                0x91 => {
                    let v = pop_int(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Int((v as i8) as i32));
                    frames[fi].pc += 1;
                }
                0x92 => {
                    let v = pop_int(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Int((v as u16) as i32));
                    frames[fi].pc += 1;
                }
                0x93 => {
                    let v = pop_int(&mut frames[fi].stack)?;
                    frames[fi].stack.push(Value::Int((v as i16) as i32));
                    frames[fi].pc += 1;
                }
                0x94 => {
                    let r = pop_long(&mut frames[fi].stack)?;
                    let l = pop_long(&mut frames[fi].stack)?;
                    let out = if l < r {
                        -1
                    } else if l == r {
                        0
                    } else {
                        1
                    };
                    frames[fi].stack.push(Value::Int(out));
                    frames[fi].pc += 1;
                }
                0x95..=0x96 => {
                    let r = pop_float(&mut frames[fi].stack)?;
                    let l = pop_float(&mut frames[fi].stack)?;
                    let out = if l.is_nan() || r.is_nan() {
                        if op == 0x95 {
                            -1
                        } else {
                            1
                        }
                    } else if l < r {
                        -1
                    } else if l == r {
                        0
                    } else {
                        1
                    };
                    frames[fi].stack.push(Value::Int(out));
                    frames[fi].pc += 1;
                }
                0x97..=0x98 => {
                    let r = pop_double(&mut frames[fi].stack)?;
                    let l = pop_double(&mut frames[fi].stack)?;
                    let out = if l.is_nan() || r.is_nan() {
                        if op == 0x97 {
                            -1
                        } else {
                            1
                        }
                    } else if l < r {
                        -1
                    } else if l == r {
                        0
                    } else {
                        1
                    };
                    frames[fi].stack.push(Value::Int(out));
                    frames[fi].pc += 1;
                }
                0x99..=0x9e => {
                    let v = pop_int(&mut frames[fi].stack)?;
                    let off = read_i16(&code, op_pc + 1)? as isize;
                    let cond = match op {
                        0x99 => v == 0,
                        0x9a => v != 0,
                        0x9b => v < 0,
                        0x9c => v >= 0,
                        0x9d => v > 0,
                        0x9e => v <= 0,
                        _ => unreachable!(),
                    };
                    if cond {
                        frames[fi].pc = branch_target(op_pc, off, code.len())?;
                    } else {
                        frames[fi].pc += 3;
                    }
                }
                0x9f..=0xa4 => {
                    let r = pop_int(&mut frames[fi].stack)?;
                    let l = pop_int(&mut frames[fi].stack)?;
                    let off = read_i16(&code, op_pc + 1)? as isize;
                    let cond = match op {
                        0x9f => l == r,
                        0xa0 => l != r,
                        0xa1 => l < r,
                        0xa2 => l >= r,
                        0xa3 => l > r,
                        0xa4 => l <= r,
                        _ => unreachable!(),
                    };
                    if cond {
                        frames[fi].pc = branch_target(op_pc, off, code.len())?;
                    } else {
                        frames[fi].pc += 3;
                    }
                }
                0xa5..=0xa6 => {
                    // if_acmpeq / if_acmpne: compare two refs (or nulls) for identity equality.
                    let off = read_i16(&code, op_pc + 1)? as isize;
                    let r = pop_refish(&mut frames[fi].stack)?;
                    let l = pop_refish(&mut frames[fi].stack)?;
                    let eq = match (l, r) {
                        (Value::Null, Value::Null) => true,
                        (Value::Ref(a), Value::Ref(b)) => a == b,
                        (Value::Null, Value::Ref(_)) | (Value::Ref(_), Value::Null) => false,
                        _ => return Err(InterpreterError::TypeMismatch),
                    };
                    let cond = if op == 0xa5 { eq } else { !eq };
                    if cond {
                        frames[fi].pc = branch_target(op_pc, off, code.len())?;
                    } else {
                        frames[fi].pc += 3;
                    }
                }
                0xa7 => {
                    let off = read_i16(&code, op_pc + 1)? as isize;
                    frames[fi].pc = branch_target(op_pc, off, code.len())?;
                }
                0xa8 => {
                    // jsr: push returnAddress of following instruction, then jump.
                    let off = read_i16(&code, op_pc + 1)? as isize;
                    frames[fi]
                        .stack
                        .push(Value::ReturnAddress((op_pc + 3) as u32));
                    frames[fi].pc = branch_target(op_pc, off, code.len())?;
                }
                0xa9 => {
                    // ret: jump to address stored in local variable.
                    let idx = read_u8(&code, op_pc + 1)? as usize;
                    let addr = *frames[fi]
                        .locals
                        .get(idx)
                        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                    let Value::ReturnAddress(target) = addr else {
                        return Err(InterpreterError::TypeMismatch);
                    };
                    if target as usize >= code.len() {
                        return Err(InterpreterError::PcOutOfBounds);
                    }
                    frames[fi].pc = target as usize;
                }
                0xac => {
                    let ret = Value::Int(pop_int(&mut frames[fi].stack)?);
                    frames.pop();
                    if let Some(caller) = frames.last_mut() {
                        caller.stack.push(ret);
                    } else {
                        return Ok(Some(ret));
                    }
                }
                0xad => {
                    let ret = Value::Long(pop_long(&mut frames[fi].stack)?);
                    frames.pop();
                    if let Some(caller) = frames.last_mut() {
                        caller.stack.push(ret);
                    } else {
                        return Ok(Some(ret));
                    }
                }
                0xae => {
                    let ret = Value::Float(pop_float(&mut frames[fi].stack)?);
                    frames.pop();
                    if let Some(caller) = frames.last_mut() {
                        caller.stack.push(ret);
                    } else {
                        return Ok(Some(ret));
                    }
                }
                0xaf => {
                    let ret = Value::Double(pop_double(&mut frames[fi].stack)?);
                    frames.pop();
                    if let Some(caller) = frames.last_mut() {
                        caller.stack.push(ret);
                    } else {
                        return Ok(Some(ret));
                    }
                }
                0xb0 => {
                    let ret = pop_refish(&mut frames[fi].stack)?;
                    frames.pop();
                    if let Some(caller) = frames.last_mut() {
                        caller.stack.push(ret);
                    } else {
                        return Ok(Some(ret));
                    }
                }
                0xb1 => {
                    frames.pop();
                    if frames.is_empty() {
                        return Ok(None);
                    }
                }
                0xb2 => {
                    // getstatic: trigger class init then read static field value.
                    let cp_index = read_u16(&code, op_pc + 1)?;
                    let (owner, name, desc) =
                        self.resolve_field_ref_parts(current_class, cp_index)?;
                    if let Some(v) =
                        self.intrinsics
                            .getstatic(&owner, &name, &desc, self.system_out)
                    {
                        frames[fi].stack.push(v);
                        frames[fi].pc += 3;
                        continue;
                    }
                    self.ensure_initialized_class(&owner)?;
                    let key = self.resolve_field_key(current_class, cp_index)?;
                    let value = self
                        .static_fields
                        .get(&key)
                        .copied()
                        .unwrap_or_else(|| default_value_for_descriptor(&key.desc));
                    frames[fi].stack.push(value);
                    frames[fi].pc += 3;
                }
                0xb3 => {
                    // putstatic: trigger class init then write static field value.
                    let cp_index = read_u16(&code, op_pc + 1)?;
                    let (owner, _, _) = self.resolve_field_ref_parts(current_class, cp_index)?;
                    self.ensure_initialized_class(&owner)?;
                    let key = self.resolve_field_key(current_class, cp_index)?;
                    let value = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    ensure_value_matches_descriptor(value, &key.desc)?;
                    self.static_fields.insert(key, value);
                    frames[fi].pc += 3;
                }
                0xb4 => {
                    // getfield: null-check receiver and read instance field.
                    let cp_index = read_u16(&code, op_pc + 1)?;
                    let key = self.resolve_field_key(current_class, cp_index)?;
                    let r = match pop_object_ref(&mut frames[fi].stack) {
                        Ok(r) => r,
                        Err(PopRefError::NullPointer) => {
                            let ex = self.alloc_exception("java/lang/NullPointerException");
                            self.throw_exception(&mut frames, ex, op_pc)?;
                            continue;
                        }
                        Err(PopRefError::TypeMismatch) => {
                            return Err(InterpreterError::TypeMismatch)
                        }
                        Err(PopRefError::StackUnderflow) => {
                            return Err(InterpreterError::StackUnderflow)
                        }
                    };
                    let obj = self.heap.object(r).ok_or(InterpreterError::TypeMismatch)?;
                    let value = obj
                        .fields
                        .get(&key)
                        .copied()
                        .unwrap_or_else(|| default_value_for_descriptor(&key.desc));
                    frames[fi].stack.push(value);
                    frames[fi].pc += 3;
                }
                0xb5 => {
                    // putfield: value is popped before objectref per JVM operand order.
                    let cp_index = read_u16(&code, op_pc + 1)?;
                    let key = self.resolve_field_key(current_class, cp_index)?;
                    let value = frames[fi]
                        .stack
                        .pop()
                        .ok_or(InterpreterError::StackUnderflow)?;
                    ensure_value_matches_descriptor(value, &key.desc)?;
                    let r = match pop_object_ref(&mut frames[fi].stack) {
                        Ok(r) => r,
                        Err(PopRefError::NullPointer) => {
                            let ex = self.alloc_exception("java/lang/NullPointerException");
                            self.throw_exception(&mut frames, ex, op_pc)?;
                            continue;
                        }
                        Err(PopRefError::TypeMismatch) => {
                            return Err(InterpreterError::TypeMismatch)
                        }
                        Err(PopRefError::StackUnderflow) => {
                            return Err(InterpreterError::StackUnderflow)
                        }
                    };
                    let obj = self
                        .heap
                        .object_mut(r)
                        .ok_or(InterpreterError::TypeMismatch)?;
                    obj.fields.insert(key, value);
                    frames[fi].pc += 3;
                }
                0xb6 => {
                    // invokevirtual: dispatch on receiver runtime class (single-class model).
                    let cp_index = read_u16(&code, op_pc + 1)?;
                    let method_ref = current_class
                        .constant_pool
                        .method_ref(cp_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?;
                    let nt = current_class
                        .constant_pool
                        .name_and_type(method_ref.name_and_type_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?;
                    let name = current_class
                        .constant_pool
                        .utf8(nt.name_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .to_string();
                    let desc = current_class
                        .constant_pool
                        .utf8(nt.descriptor_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .to_string();
                    let (arg_types, _) = parse_method_descriptor(&desc)?;

                    let mut args = Vec::with_capacity(arg_types.len());
                    for ty in arg_types.iter().rev() {
                        args.push(pop_typed(&mut frames[fi].stack, *ty)?);
                    }
                    args.reverse();
                    let receiver = match pop_object_ref(&mut frames[fi].stack) {
                        Ok(r) => r,
                        Err(PopRefError::NullPointer) => {
                            let ex = self.alloc_exception("java/lang/NullPointerException");
                            self.throw_exception(&mut frames, ex, op_pc)?;
                            continue;
                        }
                        Err(PopRefError::TypeMismatch) => {
                            return Err(InterpreterError::TypeMismatch)
                        }
                        Err(PopRefError::StackUnderflow) => {
                            return Err(InterpreterError::StackUnderflow)
                        }
                    };
                    let receiver_class = self
                        .heap
                        .class_name(receiver)
                        .ok_or(InterpreterError::TypeMismatch)?
                        .to_string();

                    match self.intrinsics.invokevirtual(
                        &receiver_class,
                        &name,
                        &desc,
                        receiver,
                        &args,
                        &self.strings,
                        &self.heap,
                    )? {
                        IntrinsicInvokeResult::HandledVoid => {
                            frames[fi].pc += 3;
                            continue;
                        }
                        IntrinsicInvokeResult::HandledReturn(v) => {
                            frames[fi].stack.push(v);
                            frames[fi].pc += 3;
                            continue;
                        }
                        IntrinsicInvokeResult::NotHandled => {}
                    }

                    self.repo.resolve(&receiver_class)?;

                    let target_class_file = self.repo.resolve(&receiver_class)?;
                    let method_index = target_class_file
                        .find_method_index(&name, &desc)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .ok_or_else(|| {
                            InterpreterError::MissingMethod(name.clone(), desc.clone())
                        })?;

                    frames[fi].pc += 3;
                    let mut call_args = vec![Value::Ref(receiver)];
                    call_args.extend(args);
                    frames.push(self.new_frame(receiver_class, method_index, call_args)?);
                }
                0xb7 => {
                    // invokespecial: used for `<init>` and special invocations.
                    let cp_index = read_u16(&code, op_pc + 1)?;
                    let method_ref = current_class
                        .constant_pool
                        .method_ref(cp_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?;
                    let owner = current_class
                        .constant_pool
                        .class_name(method_ref.class_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .to_string();
                    let nt = current_class
                        .constant_pool
                        .name_and_type(method_ref.name_and_type_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?;
                    let name = current_class
                        .constant_pool
                        .utf8(nt.name_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .to_string();
                    let desc = current_class
                        .constant_pool
                        .utf8(nt.descriptor_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .to_string();
                    let (arg_types, _) = parse_method_descriptor(&desc)?;

                    let mut args = Vec::with_capacity(arg_types.len());
                    for ty in arg_types.iter().rev() {
                        args.push(pop_typed(&mut frames[fi].stack, *ty)?);
                    }
                    args.reverse();
                    let receiver = match pop_object_ref(&mut frames[fi].stack) {
                        Ok(r) => r,
                        Err(PopRefError::NullPointer) => {
                            let ex = self.alloc_exception("java/lang/NullPointerException");
                            self.throw_exception(&mut frames, ex, op_pc)?;
                            continue;
                        }
                        Err(PopRefError::TypeMismatch) => {
                            return Err(InterpreterError::TypeMismatch)
                        }
                        Err(PopRefError::StackUnderflow) => {
                            return Err(InterpreterError::StackUnderflow)
                        }
                    };

                    if owner == "java/lang/Object" && name == "<init>" && desc == "()V" {
                        frames[fi].pc += 3;
                        continue;
                    }

                    self.repo.resolve(&owner)?;

                    let owner_class = self.repo.resolve(&owner)?;
                    let method_index = owner_class
                        .find_method_index(&name, &desc)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .ok_or_else(|| {
                            InterpreterError::MissingMethod(name.clone(), desc.clone())
                        })?;

                    frames[fi].pc += 3;
                    let mut call_args = vec![Value::Ref(receiver)];
                    call_args.extend(args);
                    frames.push(self.new_frame(owner, method_index, call_args)?);
                }
                0xb8 => {
                    // invokestatic: resolve target and invoke with explicit argument passing.
                    let cp_index = read_u16(&code, op_pc + 1)?;
                    let method_ref = current_class
                        .constant_pool
                        .method_ref(cp_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?;
                    let target_class = current_class
                        .constant_pool
                        .class_name(method_ref.class_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .to_string();
                    self.repo.resolve(&target_class)?;
                    self.ensure_initialized_class(&target_class)?;

                    let nt = current_class
                        .constant_pool
                        .name_and_type(method_ref.name_and_type_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?;
                    let name = current_class
                        .constant_pool
                        .utf8(nt.name_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .to_string();
                    let desc = current_class
                        .constant_pool
                        .utf8(nt.descriptor_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .to_string();

                    let target_class_file = self.repo.resolve(&target_class)?;
                    let method_index = target_class_file
                        .find_method_index(&name, &desc)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .ok_or_else(|| {
                            InterpreterError::MissingMethod(name.clone(), desc.clone())
                        })?;

                    let method = target_class_file
                        .methods
                        .get(method_index)
                        .ok_or(InterpreterError::PcOutOfBounds)?;
                    if method.access_flags & ACC_STATIC == 0 {
                        return Err(InterpreterError::TypeMismatch);
                    }

                    let (arg_types, _) = parse_method_descriptor(&desc)?;
                    let mut args = Vec::with_capacity(arg_types.len());
                    for ty in arg_types.iter().rev() {
                        args.push(pop_typed(&mut frames[fi].stack, *ty)?);
                    }
                    args.reverse();

                    frames[fi].pc += 3;
                    frames.push(self.new_frame(target_class, method_index, args)?);
                }
                0xb9 => {
                    // invokeinterface: resolve by name/descriptor, dispatch on receiver class.
                    let cp_index = read_u16(&code, op_pc + 1)?;
                    let _count = read_u8(&code, op_pc + 3)?;
                    let _zero = read_u8(&code, op_pc + 4)?;
                    let method_ref = current_class
                        .constant_pool
                        .interface_method_ref(cp_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?;
                    let nt = current_class
                        .constant_pool
                        .name_and_type(method_ref.name_and_type_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?;
                    let name = current_class
                        .constant_pool
                        .utf8(nt.name_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .to_string();
                    let desc = current_class
                        .constant_pool
                        .utf8(nt.descriptor_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .to_string();
                    let (arg_types, _) = parse_method_descriptor(&desc)?;

                    let mut args = Vec::with_capacity(arg_types.len());
                    for ty in arg_types.iter().rev() {
                        args.push(pop_typed(&mut frames[fi].stack, *ty)?);
                    }
                    args.reverse();
                    let receiver = match pop_object_ref(&mut frames[fi].stack) {
                        Ok(r) => r,
                        Err(PopRefError::NullPointer) => {
                            let ex = self.alloc_exception("java/lang/NullPointerException");
                            self.throw_exception(&mut frames, ex, op_pc)?;
                            continue;
                        }
                        Err(PopRefError::TypeMismatch) => {
                            return Err(InterpreterError::TypeMismatch)
                        }
                        Err(PopRefError::StackUnderflow) => {
                            return Err(InterpreterError::StackUnderflow)
                        }
                    };
                    let receiver_class = self
                        .heap
                        .class_name(receiver)
                        .ok_or(InterpreterError::TypeMismatch)?
                        .to_string();

                    match self.intrinsics.invokevirtual(
                        &receiver_class,
                        &name,
                        &desc,
                        receiver,
                        &args,
                        &self.strings,
                        &self.heap,
                    )? {
                        IntrinsicInvokeResult::HandledVoid => {
                            frames[fi].pc += 5;
                            continue;
                        }
                        IntrinsicInvokeResult::HandledReturn(v) => {
                            frames[fi].stack.push(v);
                            frames[fi].pc += 5;
                            continue;
                        }
                        IntrinsicInvokeResult::NotHandled => {}
                    }

                    self.repo.resolve(&receiver_class)?;
                    let target_class_file = self.repo.resolve(&receiver_class)?;
                    let method_index = target_class_file
                        .find_method_index(&name, &desc)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .ok_or_else(|| {
                            InterpreterError::MissingMethod(name.clone(), desc.clone())
                        })?;

                    frames[fi].pc += 5;
                    let mut call_args = vec![Value::Ref(receiver)];
                    call_args.extend(args);
                    frames.push(self.new_frame(receiver_class, method_index, call_args)?);
                }
                0xba => {
                    // invokedynamic is intentionally unsupported in this JVM subset.
                    let _cp_index = read_u16(&code, op_pc + 1)?;
                    let _zero0 = read_u8(&code, op_pc + 3)?;
                    let _zero1 = read_u8(&code, op_pc + 4)?;
                    return Err(InterpreterError::UnsupportedOpcode(op, op_pc));
                }
                0xbb => {
                    // new: allocate object with default instance field values.
                    let class_index = read_u16(&code, op_pc + 1)?;
                    let class_name = current_class
                        .constant_pool
                        .class_name(class_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .to_string();
                    self.repo.resolve(&class_name)?;
                    self.ensure_initialized_class(&class_name)?;

                    let fields = self.default_instance_fields(&class_name)?;
                    let r = self.alloc_object(Object { class_name, fields });
                    frames[fi].stack.push(Value::Ref(r));
                    frames[fi].pc += 3;
                }
                0xbc => {
                    // newarray: allocate primitive array with zero defaults.
                    let atype = read_u8(&code, op_pc + 1)?;
                    let count = pop_int(&mut frames[fi].stack)?;
                    if count < 0 {
                        let ex = self.alloc_exception("java/lang/NegativeArraySizeException");
                        self.throw_exception(&mut frames, ex, op_pc)?;
                        continue;
                    }
                    let len = count as usize;
                    let arr = match atype {
                        4 => Array::Byte(vec![0; len]), // boolean as byte
                        5 => Array::Char(vec![0; len]),
                        6 => Array::Float(vec![0.0; len]),
                        7 => Array::Double(vec![0.0; len]),
                        8 => Array::Byte(vec![0; len]),
                        9 => Array::Short(vec![0; len]),
                        10 => Array::Int(vec![0; len]),
                        11 => Array::Long(vec![0; len]),
                        _ => return Err(InterpreterError::TypeMismatch),
                    };
                    let r = self.alloc_array(arr);
                    frames[fi].stack.push(Value::Ref(r));
                    frames[fi].pc += 2;
                }
                0xbd => {
                    // anewarray: allocate reference array for component class.
                    let class_index = read_u16(&code, op_pc + 1)?;
                    let component = current_class
                        .constant_pool
                        .class_name(class_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?
                        .to_string();
                    let count = pop_int(&mut frames[fi].stack)?;
                    if count < 0 {
                        let ex = self.alloc_exception("java/lang/NegativeArraySizeException");
                        self.throw_exception(&mut frames, ex, op_pc)?;
                        continue;
                    }
                    let len = count as usize;
                    let component_desc = if component.starts_with('[') {
                        component
                    } else {
                        format!("L{component};")
                    };
                    let r = self.alloc_array(Array::Ref {
                        component: component_desc,
                        elements: vec![None; len],
                    });
                    frames[fi].stack.push(Value::Ref(r));
                    frames[fi].pc += 3;
                }
                0xbe => {
                    // arraylength: null-check then push length.
                    let r = match pop_object_ref(&mut frames[fi].stack) {
                        Ok(r) => r,
                        Err(PopRefError::NullPointer) => {
                            let ex = self.alloc_exception("java/lang/NullPointerException");
                            self.throw_exception(&mut frames, ex, op_pc)?;
                            continue;
                        }
                        Err(PopRefError::TypeMismatch) => {
                            return Err(InterpreterError::TypeMismatch);
                        }
                        Err(PopRefError::StackUnderflow) => {
                            return Err(InterpreterError::StackUnderflow);
                        }
                    };
                    let len = array_len(self.heap.array(r).ok_or(InterpreterError::TypeMismatch)?);
                    frames[fi].stack.push(Value::Int(len as i32));
                    frames[fi].pc += 1;
                }
                0x2e => {
                    // iaload
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self.heap.array(r).ok_or(InterpreterError::TypeMismatch)?;
                    let v = match load_ialike(arr, index) {
                        Ok(v) => v,
                        Err(e) => {
                            self.handle_array_op_error(&mut frames, op_pc, e)?;
                            continue;
                        }
                    };
                    frames[fi].stack.push(Value::Int(v));
                    frames[fi].pc += 1;
                }
                0x2f => {
                    // laload
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self.heap.array(r).ok_or(InterpreterError::TypeMismatch)?;
                    let v = match load_laload(arr, index) {
                        Ok(v) => v,
                        Err(e) => {
                            self.handle_array_op_error(&mut frames, op_pc, e)?;
                            continue;
                        }
                    };
                    frames[fi].stack.push(Value::Long(v));
                    frames[fi].pc += 1;
                }
                0x30 => {
                    // faload
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self.heap.array(r).ok_or(InterpreterError::TypeMismatch)?;
                    let v = match load_faload(arr, index) {
                        Ok(v) => v,
                        Err(e) => {
                            self.handle_array_op_error(&mut frames, op_pc, e)?;
                            continue;
                        }
                    };
                    frames[fi].stack.push(Value::Float(v));
                    frames[fi].pc += 1;
                }
                0x31 => {
                    // daload
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self.heap.array(r).ok_or(InterpreterError::TypeMismatch)?;
                    let v = match load_daload(arr, index) {
                        Ok(v) => v,
                        Err(e) => {
                            self.handle_array_op_error(&mut frames, op_pc, e)?;
                            continue;
                        }
                    };
                    frames[fi].stack.push(Value::Double(v));
                    frames[fi].pc += 1;
                }
                0x32 => {
                    // aaload
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self.heap.array(r).ok_or(InterpreterError::TypeMismatch)?;
                    let v = match load_aaload(arr, index) {
                        Ok(v) => v,
                        Err(e) => {
                            self.handle_array_op_error(&mut frames, op_pc, e)?;
                            continue;
                        }
                    };
                    frames[fi].stack.push(v);
                    frames[fi].pc += 1;
                }
                0x33 => {
                    // baload
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self.heap.array(r).ok_or(InterpreterError::TypeMismatch)?;
                    let v = match load_balike(arr, index) {
                        Ok(v) => v,
                        Err(e) => {
                            self.handle_array_op_error(&mut frames, op_pc, e)?;
                            continue;
                        }
                    };
                    frames[fi].stack.push(Value::Int(v));
                    frames[fi].pc += 1;
                }
                0x34 => {
                    // caload
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self.heap.array(r).ok_or(InterpreterError::TypeMismatch)?;
                    let v = match load_caload(arr, index) {
                        Ok(v) => v,
                        Err(e) => {
                            self.handle_array_op_error(&mut frames, op_pc, e)?;
                            continue;
                        }
                    };
                    frames[fi].stack.push(Value::Int(v));
                    frames[fi].pc += 1;
                }
                0x35 => {
                    // saload
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self.heap.array(r).ok_or(InterpreterError::TypeMismatch)?;
                    let v = match load_saload(arr, index) {
                        Ok(v) => v,
                        Err(e) => {
                            self.handle_array_op_error(&mut frames, op_pc, e)?;
                            continue;
                        }
                    };
                    frames[fi].stack.push(Value::Int(v));
                    frames[fi].pc += 1;
                }
                0x4f => {
                    // iastore
                    let value = pop_int(&mut frames[fi].stack)?;
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self
                        .heap
                        .array_mut(r)
                        .ok_or(InterpreterError::TypeMismatch)?;
                    if let Err(e) = store_iastore(arr, index, value) {
                        self.handle_array_op_error(&mut frames, op_pc, e)?;
                        continue;
                    }
                    frames[fi].pc += 1;
                }
                0x50 => {
                    // lastore
                    let value = pop_long(&mut frames[fi].stack)?;
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self
                        .heap
                        .array_mut(r)
                        .ok_or(InterpreterError::TypeMismatch)?;
                    if let Err(e) = store_lastore(arr, index, value) {
                        self.handle_array_op_error(&mut frames, op_pc, e)?;
                        continue;
                    }
                    frames[fi].pc += 1;
                }
                0x51 => {
                    // fastore
                    let value = pop_float(&mut frames[fi].stack)?;
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self
                        .heap
                        .array_mut(r)
                        .ok_or(InterpreterError::TypeMismatch)?;
                    if let Err(e) = store_fastore(arr, index, value) {
                        self.handle_array_op_error(&mut frames, op_pc, e)?;
                        continue;
                    }
                    frames[fi].pc += 1;
                }
                0x52 => {
                    // dastore
                    let value = pop_double(&mut frames[fi].stack)?;
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self
                        .heap
                        .array_mut(r)
                        .ok_or(InterpreterError::TypeMismatch)?;
                    if let Err(e) = store_dastore(arr, index, value) {
                        self.handle_array_op_error(&mut frames, op_pc, e)?;
                        continue;
                    }
                    frames[fi].pc += 1;
                }
                0x53 => {
                    // aastore
                    let value = pop_refish(&mut frames[fi].stack)?;
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self
                        .heap
                        .array_mut(r)
                        .ok_or(InterpreterError::TypeMismatch)?;
                    if let Err(e) = store_aastore(arr, index, value) {
                        self.handle_array_op_error(&mut frames, op_pc, e)?;
                        continue;
                    }
                    frames[fi].pc += 1;
                }
                0x54 => {
                    // bastore
                    let value = pop_int(&mut frames[fi].stack)?;
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self
                        .heap
                        .array_mut(r)
                        .ok_or(InterpreterError::TypeMismatch)?;
                    if let Err(e) = store_bastore(arr, index, value) {
                        self.handle_array_op_error(&mut frames, op_pc, e)?;
                        continue;
                    }
                    frames[fi].pc += 1;
                }
                0x55 => {
                    // castore
                    let value = pop_int(&mut frames[fi].stack)?;
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self
                        .heap
                        .array_mut(r)
                        .ok_or(InterpreterError::TypeMismatch)?;
                    if let Err(e) = store_castore(arr, index, value) {
                        self.handle_array_op_error(&mut frames, op_pc, e)?;
                        continue;
                    }
                    frames[fi].pc += 1;
                }
                0x56 => {
                    // sastore
                    let value = pop_int(&mut frames[fi].stack)?;
                    let index = pop_int(&mut frames[fi].stack)?;
                    let Some(r) = pop_array_ref_or_throw(self, &mut frames, fi, op_pc)? else {
                        continue;
                    };
                    let arr = self
                        .heap
                        .array_mut(r)
                        .ok_or(InterpreterError::TypeMismatch)?;
                    if let Err(e) = store_sastore(arr, index, value) {
                        self.handle_array_op_error(&mut frames, op_pc, e)?;
                        continue;
                    }
                    frames[fi].pc += 1;
                }
                0xc0 => {
                    // checkcast: keep null unchanged; fail if runtime type is incompatible.
                    let class_index = read_u16(&code, op_pc + 1)?;
                    let target = current_class
                        .constant_pool
                        .class_name(class_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?;
                    let value = pop_refish(&mut frames[fi].stack)?;
                    match value {
                        Value::Null => frames[fi].stack.push(Value::Null),
                        Value::Ref(r) => {
                            let actual = self
                                .heap
                                .class_name(r)
                                .ok_or(InterpreterError::TypeMismatch)?;
                            if !self.is_assignable_runtime(&actual, target) {
                                let ex = self.alloc_exception("java/lang/ClassCastException");
                                self.throw_exception(&mut frames, ex, op_pc)?;
                                continue;
                            }
                            frames[fi].stack.push(Value::Ref(r));
                        }
                        _ => return Err(InterpreterError::TypeMismatch),
                    }
                    frames[fi].pc += 3;
                }
                0xc1 => {
                    // instanceof: null -> 0, compatible ref -> 1, else 0.
                    let class_index = read_u16(&code, op_pc + 1)?;
                    let target = current_class
                        .constant_pool
                        .class_name(class_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?;
                    let value = pop_refish(&mut frames[fi].stack)?;
                    let out = match value {
                        Value::Null => 0,
                        Value::Ref(r) => {
                            let actual = self
                                .heap
                                .class_name(r)
                                .ok_or(InterpreterError::TypeMismatch)?;
                            if self.is_assignable_runtime(&actual, target) {
                                1
                            } else {
                                0
                            }
                        }
                        _ => return Err(InterpreterError::TypeMismatch),
                    };
                    frames[fi].stack.push(Value::Int(out));
                    frames[fi].pc += 3;
                }
                0xc2 => {
                    // monitorenter: single-threaded VM, enforce only null-check.
                    match pop_object_ref(&mut frames[fi].stack) {
                        Ok(_r) => {
                            frames[fi].pc += 1;
                        }
                        Err(PopRefError::NullPointer) => {
                            let ex = self.alloc_exception("java/lang/NullPointerException");
                            self.throw_exception(&mut frames, ex, op_pc)?;
                            continue;
                        }
                        Err(PopRefError::TypeMismatch) => {
                            return Err(InterpreterError::TypeMismatch)
                        }
                        Err(PopRefError::StackUnderflow) => {
                            return Err(InterpreterError::StackUnderflow)
                        }
                    }
                }
                0xc3 => {
                    // monitorexit: single-threaded VM, enforce only null-check.
                    match pop_object_ref(&mut frames[fi].stack) {
                        Ok(_r) => {
                            frames[fi].pc += 1;
                        }
                        Err(PopRefError::NullPointer) => {
                            let ex = self.alloc_exception("java/lang/NullPointerException");
                            self.throw_exception(&mut frames, ex, op_pc)?;
                            continue;
                        }
                        Err(PopRefError::TypeMismatch) => {
                            return Err(InterpreterError::TypeMismatch)
                        }
                        Err(PopRefError::StackUnderflow) => {
                            return Err(InterpreterError::StackUnderflow)
                        }
                    }
                }
                0xc4 => {
                    // wide: extend local variable index width (and iinc constant width).
                    let sub = read_u8(&code, op_pc + 1)?;
                    let idx = read_u16(&code, op_pc + 2)? as usize;
                    match sub {
                        0x15 => {
                            let v = *frames[fi]
                                .locals
                                .get(idx)
                                .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                            frames[fi].stack.push(v);
                            frames[fi].pc += 4;
                        }
                        0x16 => {
                            let v = *frames[fi]
                                .locals
                                .get(idx)
                                .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                            match v {
                                Value::Long(_) => frames[fi].stack.push(v),
                                _ => return Err(InterpreterError::TypeMismatch),
                            }
                            frames[fi].pc += 4;
                        }
                        0x17 => {
                            let v = *frames[fi]
                                .locals
                                .get(idx)
                                .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                            match v {
                                Value::Float(_) => frames[fi].stack.push(v),
                                _ => return Err(InterpreterError::TypeMismatch),
                            }
                            frames[fi].pc += 4;
                        }
                        0x18 => {
                            let v = *frames[fi]
                                .locals
                                .get(idx)
                                .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                            match v {
                                Value::Double(_) => frames[fi].stack.push(v),
                                _ => return Err(InterpreterError::TypeMismatch),
                            }
                            frames[fi].pc += 4;
                        }
                        0x19 => {
                            let v = *frames[fi]
                                .locals
                                .get(idx)
                                .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                            match v {
                                Value::Ref(_) | Value::Null | Value::ReturnAddress(_) => {
                                    frames[fi].stack.push(v)
                                }
                                _ => return Err(InterpreterError::TypeMismatch),
                            }
                            frames[fi].pc += 4;
                        }
                        0x36 => {
                            let v = pop_int(&mut frames[fi].stack)?;
                            let slot = frames[fi]
                                .locals
                                .get_mut(idx)
                                .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                            *slot = Value::Int(v);
                            frames[fi].pc += 4;
                        }
                        0x37 => {
                            let v = pop_long(&mut frames[fi].stack)?;
                            write_local_category2(&mut frames[fi].locals, idx, Value::Long(v))?;
                            frames[fi].pc += 4;
                        }
                        0x38 => {
                            let v = pop_float(&mut frames[fi].stack)?;
                            let slot = frames[fi]
                                .locals
                                .get_mut(idx)
                                .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                            *slot = Value::Float(v);
                            frames[fi].pc += 4;
                        }
                        0x39 => {
                            let v = pop_double(&mut frames[fi].stack)?;
                            write_local_category2(&mut frames[fi].locals, idx, Value::Double(v))?;
                            frames[fi].pc += 4;
                        }
                        0x3a => {
                            let v = frames[fi]
                                .stack
                                .pop()
                                .ok_or(InterpreterError::StackUnderflow)?;
                            match v {
                                Value::Ref(_) | Value::Null | Value::ReturnAddress(_) => {}
                                _ => return Err(InterpreterError::TypeMismatch),
                            }
                            let slot = frames[fi]
                                .locals
                                .get_mut(idx)
                                .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                            *slot = v;
                            frames[fi].pc += 4;
                        }
                        0x84 => {
                            let c = read_i16(&code, op_pc + 4)? as i32;
                            let slot = frames[fi]
                                .locals
                                .get_mut(idx)
                                .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                            let base = match slot {
                                Value::Int(v) => *v,
                                _ => return Err(InterpreterError::TypeMismatch),
                            };
                            *slot = Value::Int(base.wrapping_add(c));
                            frames[fi].pc += 6;
                        }
                        0xa9 => {
                            let addr = *frames[fi]
                                .locals
                                .get(idx)
                                .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
                            let Value::ReturnAddress(target) = addr else {
                                return Err(InterpreterError::TypeMismatch);
                            };
                            if target as usize >= code.len() {
                                return Err(InterpreterError::PcOutOfBounds);
                            }
                            frames[fi].pc = target as usize;
                        }
                        _ => return Err(InterpreterError::UnsupportedOpcode(sub, op_pc)),
                    }
                }
                0xc5 => {
                    // multianewarray: allocate first N dimensions recursively.
                    let class_index = read_u16(&code, op_pc + 1)?;
                    let dims = read_u8(&code, op_pc + 3)? as usize;
                    if dims == 0 {
                        return Err(InterpreterError::TypeMismatch);
                    }
                    let array_desc = current_class
                        .constant_pool
                        .class_name(class_index)
                        .map_err(|_| InterpreterError::TypeMismatch)?;
                    let mut counts = vec![0i32; dims];
                    for i in (0..dims).rev() {
                        counts[i] = pop_int(&mut frames[fi].stack)?;
                    }
                    if counts.iter().any(|c| *c < 0) {
                        let ex = self.alloc_exception("java/lang/NegativeArraySizeException");
                        self.throw_exception(&mut frames, ex, op_pc)?;
                        continue;
                    }
                    let r = self.alloc_multi_array(array_desc, &counts)?;
                    frames[fi].stack.push(Value::Ref(r));
                    frames[fi].pc += 4;
                }
                0xc6..=0xc7 => {
                    // ifnull / ifnonnull branch on nullness.
                    let off = read_i16(&code, op_pc + 1)? as isize;
                    let v = pop_refish(&mut frames[fi].stack)?;
                    let is_null = matches!(v, Value::Null);
                    let cond = if op == 0xc6 { is_null } else { !is_null };
                    if cond {
                        frames[fi].pc = branch_target(op_pc, off, code.len())?;
                    } else {
                        frames[fi].pc += 3;
                    }
                }
                0xc8 => {
                    // goto_w: 32-bit signed branch offset.
                    let off = read_i32(&code, op_pc + 1)? as isize;
                    frames[fi].pc = branch_target(op_pc, off, code.len())?;
                }
                0xc9 => {
                    // jsr_w: wide subroutine jump with 32-bit signed offset.
                    let off = read_i32(&code, op_pc + 1)? as isize;
                    frames[fi]
                        .stack
                        .push(Value::ReturnAddress((op_pc + 5) as u32));
                    frames[fi].pc = branch_target(op_pc, off, code.len())?;
                }
                0xbf => {
                    // athrow: throw objectref from operand stack, or NPE if null.
                    let ex = match pop_refish(&mut frames[fi].stack)? {
                        Value::Ref(r) => r,
                        Value::Null => self.alloc_exception("java/lang/NullPointerException"),
                        _ => return Err(InterpreterError::TypeMismatch),
                    };
                    self.throw_exception(&mut frames, ex, op_pc)?;
                }
                _ => return Err(InterpreterError::UnsupportedOpcode(op, op_pc)),
            }
        }
    }

    fn method_code<'b>(
        &self,
        class: &'b ClassFile,
        method_index: usize,
    ) -> Result<&'b [u8], InterpreterError> {
        let method = class
            .methods
            .get(method_index)
            .ok_or(InterpreterError::PcOutOfBounds)?;
        let code = method.code.as_ref().ok_or(InterpreterError::MissingCode)?;
        Ok(&code.code)
    }

    fn handle_switch_op(
        &mut self,
        op: u8,
        code: &[u8],
        op_pc: usize,
        frame: &mut Frame,
    ) -> Result<bool, InterpreterError> {
        match op {
            0xaa => {
                // tableswitch: 4-byte aligned jump table over dense int range.
                let v = pop_int(&mut frame.stack)?;
                let (default_off, low, high, jump) = parse_tableswitch(code, op_pc)?;
                let next_pc = if v < low || v > high {
                    branch_target_i32(op_pc, default_off, code.len())?
                } else {
                    let idx = (v - low) as usize;
                    branch_target_i32(op_pc, jump[idx], code.len())?
                };
                frame.pc = next_pc;
                Ok(true)
            }
            0xab => {
                // lookupswitch: sparse key->offset mapping.
                let v = pop_int(&mut frame.stack)?;
                let (default_off, pairs) = parse_lookupswitch(code, op_pc)?;
                let mut off = default_off;
                for (k, o) in pairs {
                    if k == v {
                        off = o;
                        break;
                    }
                }
                frame.pc = branch_target_i32(op_pc, off, code.len())?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn method_exception_table<'b>(
        &self,
        class: &'b ClassFile,
        method_index: usize,
    ) -> Result<&'b [classfile::ExceptionTableEntry], InterpreterError> {
        let method = class
            .methods
            .get(method_index)
            .ok_or(InterpreterError::PcOutOfBounds)?;
        let code = method.code.as_ref().ok_or(InterpreterError::MissingCode)?;
        Ok(&code.exception_table)
    }

    fn new_frame(
        &self,
        class_name: String,
        method_index: usize,
        args: Vec<Value>,
    ) -> Result<Frame, InterpreterError> {
        let class = self.repo.resolve(&class_name)?;
        let method = class
            .methods
            .get(method_index)
            .ok_or(InterpreterError::PcOutOfBounds)?;
        let code = method.code.as_ref().ok_or(InterpreterError::MissingCode)?;
        let desc = class
            .constant_pool
            .utf8(method.descriptor_index)
            .map_err(|_| InterpreterError::TypeMismatch)?;
        let (arg_types, _) = parse_method_descriptor(desc)?;
        let mut locals = vec![Value::Int(0); code.max_locals as usize];
        let mut slot = 0usize;
        let mut arg_i = 0usize;

        if method.access_flags & ACC_STATIC == 0 {
            let receiver = *args.get(arg_i).ok_or(InterpreterError::TypeMismatch)?;
            let dst = locals
                .get_mut(slot)
                .ok_or(InterpreterError::LocalOutOfBounds(slot))?;
            *dst = receiver;
            slot += 1;
            arg_i += 1;
        }

        for ty in arg_types {
            let value = *args.get(arg_i).ok_or(InterpreterError::TypeMismatch)?;
            let dst = locals
                .get_mut(slot)
                .ok_or(InterpreterError::LocalOutOfBounds(slot))?;
            *dst = value;
            if arg_type_slot_width(ty) == 2 {
                let high = slot + 1;
                let marker = locals
                    .get_mut(high)
                    .ok_or(InterpreterError::LocalOutOfBounds(high))?;
                *marker = Value::Int(0);
            }
            slot += arg_type_slot_width(ty);
            arg_i += 1;
        }
        if arg_i != args.len() {
            return Err(InterpreterError::TypeMismatch);
        }
        Ok(Frame {
            class_name,
            method_index,
            pc: 0,
            locals,
            stack: Vec::with_capacity(code.max_stack as usize),
        })
    }

    fn resolve_field_key(
        &self,
        class: &ClassFile,
        cp_index: u16,
    ) -> Result<FieldKey, InterpreterError> {
        let field_ref = class
            .constant_pool
            .field_ref(cp_index)
            .map_err(|_| InterpreterError::TypeMismatch)?;
        let owner = class
            .constant_pool
            .class_name(field_ref.class_index)
            .map_err(|_| InterpreterError::TypeMismatch)?
            .to_string();
        let nt = class
            .constant_pool
            .name_and_type(field_ref.name_and_type_index)
            .map_err(|_| InterpreterError::TypeMismatch)?;
        let name = class
            .constant_pool
            .utf8(nt.name_index)
            .map_err(|_| InterpreterError::TypeMismatch)?
            .to_string();
        let desc = class
            .constant_pool
            .utf8(nt.descriptor_index)
            .map_err(|_| InterpreterError::TypeMismatch)?
            .to_string();
        Ok(FieldKey { owner, name, desc })
    }

    fn resolve_field_ref_parts(
        &self,
        class: &ClassFile,
        cp_index: u16,
    ) -> Result<(String, String, String), InterpreterError> {
        let field_ref = class
            .constant_pool
            .field_ref(cp_index)
            .map_err(|_| InterpreterError::TypeMismatch)?;
        let owner = class
            .constant_pool
            .class_name(field_ref.class_index)
            .map_err(|_| InterpreterError::TypeMismatch)?
            .to_string();
        let nt = class
            .constant_pool
            .name_and_type(field_ref.name_and_type_index)
            .map_err(|_| InterpreterError::TypeMismatch)?;
        let name = class
            .constant_pool
            .utf8(nt.name_index)
            .map_err(|_| InterpreterError::TypeMismatch)?
            .to_string();
        let desc = class
            .constant_pool
            .utf8(nt.descriptor_index)
            .map_err(|_| InterpreterError::TypeMismatch)?
            .to_string();
        Ok((owner, name, desc))
    }

    fn default_instance_fields(
        &self,
        class_name: &str,
    ) -> Result<HashMap<FieldKey, Value>, InterpreterError> {
        let class = self.repo.resolve(class_name)?;
        let owner = class_name.to_string();
        let mut fields = HashMap::new();
        for f in &class.fields {
            if f.access_flags & ACC_STATIC != 0 {
                continue;
            }
            let name = class
                .constant_pool
                .utf8(f.name_index)
                .map_err(|_| InterpreterError::TypeMismatch)?
                .to_string();
            let desc = class
                .constant_pool
                .utf8(f.descriptor_index)
                .map_err(|_| InterpreterError::TypeMismatch)?
                .to_string();
            let key = FieldKey {
                owner: owner.clone(),
                name,
                desc: desc.clone(),
            };
            fields.insert(key, default_value_for_descriptor(&desc));
        }
        Ok(fields)
    }

    fn alloc_object(&mut self, obj: Object) -> ObjectRef {
        self.gc_allocations_since_collect += 1;
        self.heap.alloc(obj)
    }

    fn alloc_array(&mut self, arr: Array) -> ObjectRef {
        self.gc_allocations_since_collect += 1;
        self.heap.alloc_array(arr)
    }

    fn alloc_single_array(
        &mut self,
        desc: &str,
        len: usize,
    ) -> Result<ObjectRef, InterpreterError> {
        let arr = if let Some(component) = desc.strip_prefix('[') {
            match component {
                "I" => Array::Int(vec![0; len]),
                "J" => Array::Long(vec![0; len]),
                "F" => Array::Float(vec![0.0; len]),
                "D" => Array::Double(vec![0.0; len]),
                "B" | "Z" => Array::Byte(vec![0; len]),
                "C" => Array::Char(vec![0; len]),
                "S" => Array::Short(vec![0; len]),
                _ => Array::Ref {
                    component: component.to_string(),
                    elements: vec![None; len],
                },
            }
        } else if desc == "I" {
            Array::Int(vec![0; len])
        } else if desc == "J" {
            Array::Long(vec![0; len])
        } else if desc == "F" {
            Array::Float(vec![0.0; len])
        } else if desc == "D" {
            Array::Double(vec![0.0; len])
        } else if desc == "B" || desc == "Z" {
            Array::Byte(vec![0; len])
        } else if desc == "C" {
            Array::Char(vec![0; len])
        } else if desc == "S" {
            Array::Short(vec![0; len])
        } else if desc.starts_with('L') && desc.ends_with(';') {
            Array::Ref {
                component: desc.to_string(),
                elements: vec![None; len],
            }
        } else {
            return Err(InterpreterError::TypeMismatch);
        };
        Ok(self.alloc_array(arr))
    }

    fn alloc_multi_array(
        &mut self,
        array_desc: &str,
        counts: &[i32],
    ) -> Result<ObjectRef, InterpreterError> {
        if !array_desc.starts_with('[') || counts.is_empty() {
            return Err(InterpreterError::TypeMismatch);
        }
        let len = counts[0] as usize;
        if counts.len() == 1 {
            return self.alloc_single_array(array_desc, len);
        }

        let Some(component_desc) = array_desc.strip_prefix('[') else {
            return Err(InterpreterError::TypeMismatch);
        };
        let mut elements = Vec::with_capacity(len);
        for _ in 0..len {
            let child = self.alloc_multi_array(component_desc, &counts[1..])?;
            elements.push(Some(child));
        }
        Ok(self.alloc_array(Array::Ref {
            component: component_desc.to_string(),
            elements,
        }))
    }

    /// Runtime assignability used by `checkcast`/`instanceof` for loaded classes.
    fn is_assignable_runtime(&self, actual: &str, target: &str) -> bool {
        if is_assignable(actual, target) {
            return true;
        }
        if actual.starts_with('[') || target.starts_with('[') {
            return false;
        }

        let mut cur = actual.to_string();
        loop {
            let Ok(class) = self.repo.resolve(&cur) else {
                return false;
            };
            if class.super_class == 0 {
                return false;
            }
            let Ok(super_name) = class.constant_pool.class_name(class.super_class) else {
                return false;
            };
            if super_name == target {
                return true;
            }
            cur = super_name.to_string();
        }
    }

    fn maybe_collect_garbage(&mut self, frames: &[Frame]) {
        if self.gc_allocations_since_collect < self.gc_threshold {
            return;
        }

        let mut roots = Vec::new();
        for frame in frames {
            for v in &frame.locals {
                if let Value::Ref(r) = v {
                    roots.push(*r);
                }
            }
            for v in &frame.stack {
                if let Value::Ref(r) = v {
                    roots.push(*r);
                }
            }
        }
        for v in self.static_fields.values() {
            if let Value::Ref(r) = v {
                roots.push(*r);
            }
        }
        for r in self.strings.keys() {
            roots.push(*r);
        }
        if let Some(r) = self.system_out {
            roots.push(r);
        }

        let _stats = self.heap.collect_garbage(&roots);
        self.gc_allocations_since_collect = 0;
        self.strings.retain(|r, _| self.heap.contains(*r));
        if let Some(r) = self.system_out {
            if !self.heap.contains(r) {
                self.system_out = None;
            }
        }
    }

    /// Allocates a VM-created exception object with the given runtime class name.
    fn alloc_exception(&mut self, class_name: &str) -> ObjectRef {
        self.alloc_object(Object {
            class_name: class_name.to_string(),
            fields: HashMap::new(),
        })
    }

    fn alloc_string_literal(&mut self, s: &str) -> ObjectRef {
        let r = self.alloc_object(Object {
            class_name: "java/lang/String".to_string(),
            fields: HashMap::new(),
        });
        self.strings.insert(r, s.to_string());
        r
    }

    fn ldc_value(&mut self, class: &ClassFile, cp_index: u16) -> Result<Value, InterpreterError> {
        match class
            .constant_pool
            .get(cp_index)
            .map_err(|_| InterpreterError::TypeMismatch)?
        {
            CpInfo::Integer(v) => Ok(Value::Int(*v)),
            CpInfo::Float(v) => Ok(Value::Float(*v)),
            CpInfo::String(s) => {
                let text = class
                    .constant_pool
                    .utf8(s.string_index)
                    .map_err(|_| InterpreterError::TypeMismatch)?
                    .to_string();
                Ok(Value::Ref(self.alloc_string_literal(&text)))
            }
            _ => Err(InterpreterError::TypeMismatch),
        }
    }

    fn ldc2_value(&mut self, class: &ClassFile, cp_index: u16) -> Result<Value, InterpreterError> {
        match class
            .constant_pool
            .get(cp_index)
            .map_err(|_| InterpreterError::TypeMismatch)?
        {
            CpInfo::Long(v) => Ok(Value::Long(*v)),
            CpInfo::Double(v) => Ok(Value::Double(*v)),
            _ => Err(InterpreterError::TypeMismatch),
        }
    }

    fn handle_array_op_error(
        &mut self,
        frames: &mut Vec<Frame>,
        op_pc: usize,
        err: ArrayOpError,
    ) -> Result<(), InterpreterError> {
        match err {
            ArrayOpError::OutOfBounds => {
                let ex = self.alloc_exception("java/lang/ArrayIndexOutOfBoundsException");
                self.throw_exception(frames, ex, op_pc)?;
                Ok(())
            }
            ArrayOpError::TypeMismatch => Err(InterpreterError::TypeMismatch),
        }
    }

    /// Unwinds frames until a matching exception handler is found.
    fn throw_exception(
        &mut self,
        frames: &mut Vec<Frame>,
        ex: ObjectRef,
        throw_pc: usize,
    ) -> Result<(), InterpreterError> {
        let ex_class = self
            .heap
            .object(ex)
            .ok_or(InterpreterError::TypeMismatch)?
            .class_name
            .clone();

        let mut search_pc = throw_pc;
        loop {
            if frames.is_empty() {
                return Err(InterpreterError::UncaughtJavaException(ex_class));
            }

            let fi = frames.len() - 1;
            let frame_class = self.repo.resolve(&frames[fi].class_name)?;
            let method_index = frames[fi].method_index;
            let table = self.method_exception_table(frame_class, method_index)?;
            let mut handler_pc: Option<usize> = None;
            for h in table {
                let start = h.start_pc as usize;
                let end = h.end_pc as usize;
                if search_pc < start || search_pc >= end {
                    continue;
                }
                if h.catch_type == 0 {
                    handler_pc = Some(h.handler_pc as usize);
                    break;
                }
                let catch_name = frame_class
                    .constant_pool
                    .class_name(h.catch_type)
                    .map_err(|_| InterpreterError::TypeMismatch)?;
                if is_exception_assignable(&ex_class, catch_name) {
                    handler_pc = Some(h.handler_pc as usize);
                    break;
                }
            }

            if let Some(pc) = handler_pc {
                let frame = &mut frames[fi];
                frame.stack.clear();
                frame.stack.push(Value::Ref(ex));
                frame.pc = pc;
                return Ok(());
            }

            frames.pop();
            if let Some(caller) = frames.last() {
                search_pc = caller.pc.saturating_sub(3);
            }
        }
    }
}

fn pop_array_ref_or_throw(
    vm: &mut Vm<'_>,
    frames: &mut Vec<Frame>,
    fi: usize,
    op_pc: usize,
) -> Result<Option<ObjectRef>, InterpreterError> {
    match pop_object_ref(&mut frames[fi].stack) {
        Ok(r) => Ok(Some(r)),
        Err(PopRefError::NullPointer) => {
            let ex = vm.alloc_exception("java/lang/NullPointerException");
            vm.throw_exception(frames, ex, op_pc)?;
            Ok(None)
        }
        Err(PopRefError::TypeMismatch) => Err(InterpreterError::TypeMismatch),
        Err(PopRefError::StackUnderflow) => Err(InterpreterError::StackUnderflow),
    }
}

fn is_category2(v: &Value) -> bool {
    matches!(v, Value::Long(_) | Value::Double(_))
}

fn write_local_category2(
    locals: &mut [Value],
    idx: usize,
    value: Value,
) -> Result<(), InterpreterError> {
    if !is_category2(&value) {
        return Err(InterpreterError::TypeMismatch);
    }
    let slot = locals
        .get_mut(idx)
        .ok_or(InterpreterError::LocalOutOfBounds(idx))?;
    *slot = value;
    let hi = idx + 1;
    let marker = locals
        .get_mut(hi)
        .ok_or(InterpreterError::LocalOutOfBounds(hi))?;
    *marker = Value::Int(0);
    Ok(())
}
