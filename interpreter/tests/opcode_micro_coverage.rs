use classfile::ClassFile;
use interpreter::{execute_main, InterpreterError};

fn push_u8(out: &mut Vec<u8>, v: u8) {
    out.push(v);
}
fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn push_utf8(out: &mut Vec<u8>, s: &str) {
    push_u8(out, 1);
    push_u16(out, s.len() as u16);
    out.extend_from_slice(s.as_bytes());
}

fn build_class_with_main_i(
    code: &[u8],
    max_stack: u16,
    max_locals: u16,
    extra_int: Option<i32>,
) -> Vec<u8> {
    let mut b = Vec::new();

    push_u32(&mut b, 0xCAFEBABE);
    push_u16(&mut b, 0);
    push_u16(&mut b, 51);

    let cp_count = if extra_int.is_some() { 13 } else { 12 };
    push_u16(&mut b, cp_count);

    push_u8(&mut b, 7);
    push_u16(&mut b, 2);
    push_utf8(&mut b, "Main");

    push_u8(&mut b, 7);
    push_u16(&mut b, 4);
    push_utf8(&mut b, "java/lang/Object");

    push_utf8(&mut b, "<init>");
    push_utf8(&mut b, "()V");
    push_utf8(&mut b, "Code");

    push_u8(&mut b, 10);
    push_u16(&mut b, 3);
    push_u16(&mut b, 9);

    push_u8(&mut b, 12);
    push_u16(&mut b, 5);
    push_u16(&mut b, 6);

    push_utf8(&mut b, "main");
    push_utf8(&mut b, "()I");

    if let Some(v) = extra_int {
        push_u8(&mut b, 3);
        push_u32(&mut b, v as u32);
    }

    push_u16(&mut b, 0x0021);
    push_u16(&mut b, 1);
    push_u16(&mut b, 3);

    push_u16(&mut b, 0);
    push_u16(&mut b, 0);

    push_u16(&mut b, 2);

    push_u16(&mut b, 0x0001);
    push_u16(&mut b, 5);
    push_u16(&mut b, 6);
    push_u16(&mut b, 1);
    push_u16(&mut b, 7);
    let init_code: [u8; 5] = [0x2a, 0xb7, 0x00, 0x08, 0xb1];
    let init_attr_len = 2 + 2 + 4 + init_code.len() as u32 + 2 + 2;
    push_u32(&mut b, init_attr_len);
    push_u16(&mut b, 1);
    push_u16(&mut b, 1);
    push_u32(&mut b, init_code.len() as u32);
    b.extend_from_slice(&init_code);
    push_u16(&mut b, 0);
    push_u16(&mut b, 0);

    push_u16(&mut b, 0x0009);
    push_u16(&mut b, 10);
    push_u16(&mut b, 11);
    push_u16(&mut b, 1);
    push_u16(&mut b, 7);
    let main_attr_len = 2 + 2 + 4 + code.len() as u32 + 2 + 2;
    push_u32(&mut b, main_attr_len);
    push_u16(&mut b, max_stack);
    push_u16(&mut b, max_locals);
    push_u32(&mut b, code.len() as u32);
    b.extend_from_slice(code);
    push_u16(&mut b, 0);
    push_u16(&mut b, 0);

    push_u16(&mut b, 0);

    b
}

fn run_main_i(code: &[u8], max_stack: u16, max_locals: u16, extra_int: Option<i32>) -> i32 {
    let bytes = build_class_with_main_i(code, max_stack, max_locals, extra_int);
    let class = ClassFile::parse(&bytes).expect("classfile parses");
    let result = execute_main(&class, &[]).expect("execute main");
    result.exit_code
}

fn build_class_with_invokedynamic_main() -> Vec<u8> {
    let mut b = Vec::new();

    push_u32(&mut b, 0xCAFEBABE);
    push_u16(&mut b, 0);
    push_u16(&mut b, 51);

    push_u16(&mut b, 15);

    push_u8(&mut b, 7);
    push_u16(&mut b, 2);
    push_utf8(&mut b, "Main");
    push_u8(&mut b, 7);
    push_u16(&mut b, 4);
    push_utf8(&mut b, "java/lang/Object");
    push_utf8(&mut b, "<init>");
    push_utf8(&mut b, "()V");
    push_utf8(&mut b, "Code");
    push_u8(&mut b, 10);
    push_u16(&mut b, 3);
    push_u16(&mut b, 9);
    push_u8(&mut b, 12);
    push_u16(&mut b, 5);
    push_u16(&mut b, 6);
    push_utf8(&mut b, "main");
    push_utf8(&mut b, "()I");
    push_u8(&mut b, 12);
    push_u16(&mut b, 13);
    push_u16(&mut b, 11);
    push_utf8(&mut b, "dyn");
    push_u8(&mut b, 18);
    push_u16(&mut b, 0);
    push_u16(&mut b, 12);

    push_u16(&mut b, 0x0021);
    push_u16(&mut b, 1);
    push_u16(&mut b, 3);
    push_u16(&mut b, 0);
    push_u16(&mut b, 0);
    push_u16(&mut b, 2);

    push_u16(&mut b, 0x0001);
    push_u16(&mut b, 5);
    push_u16(&mut b, 6);
    push_u16(&mut b, 1);
    push_u16(&mut b, 7);
    let init_code: [u8; 5] = [0x2a, 0xb7, 0x00, 0x08, 0xb1];
    let init_attr_len = 2 + 2 + 4 + init_code.len() as u32 + 2 + 2;
    push_u32(&mut b, init_attr_len);
    push_u16(&mut b, 1);
    push_u16(&mut b, 1);
    push_u32(&mut b, init_code.len() as u32);
    b.extend_from_slice(&init_code);
    push_u16(&mut b, 0);
    push_u16(&mut b, 0);

    push_u16(&mut b, 0x0009);
    push_u16(&mut b, 10);
    push_u16(&mut b, 11);
    push_u16(&mut b, 1);
    push_u16(&mut b, 7);
    let code: [u8; 6] = [0xba, 0x00, 0x0e, 0x00, 0x00, 0xac];
    let main_attr_len = 2 + 2 + 4 + code.len() as u32 + 2 + 2;
    push_u32(&mut b, main_attr_len);
    push_u16(&mut b, 1);
    push_u16(&mut b, 0);
    push_u32(&mut b, code.len() as u32);
    b.extend_from_slice(&code);
    push_u16(&mut b, 0);
    push_u16(&mut b, 0);

    push_u16(&mut b, 0);
    b
}

#[test]
fn covers_stack_manipulation_forms() {
    let code: Vec<u8> = vec![
        0x04, 0x05, 0x5a, 0x57, 0x57, 0x57, // dup_x1
        0x04, 0x05, 0x06, 0x5b, 0x57, 0x57, 0x57, 0x57, // dup_x2
        0x04, 0x05, 0x5c, 0x58, 0x58, // dup2 + pop2
        0x04, 0x05, 0x06, 0x5d, 0x57, 0x57, 0x57, 0x57, 0x57, // dup2_x1
        0x04, 0x05, 0x06, 0x07, 0x5e, 0x57, 0x57, 0x57, 0x57, 0x57, 0x57, // dup2_x2
        0x04, 0x05, 0x5f, 0x58, // swap
        0x03, 0xac,
    ];
    assert_eq!(run_main_i(&code, 8, 2, None), 0);
}

#[test]
fn covers_branch_and_nop_and_gotow_and_if_icmple() {
    let code: Vec<u8> = vec![
        0x04, 0x05, 0xa4, 0x00, 0x05, 0x03, 0xac, 0x00, 0xc8, 0x00, 0x00, 0x00, 0x07, 0x03, 0xac,
        0x04, 0xac,
    ];
    assert_eq!(run_main_i(&code, 2, 1, None), 1);
}

#[test]
fn covers_ldc_w() {
    let code: Vec<u8> = vec![0x13, 0x00, 0x0c, 0xac];
    assert_eq!(run_main_i(&code, 1, 1, Some(42)), 42);
}

#[test]
fn covers_jsr_and_ret() {
    let code: Vec<u8> = vec![0xa8, 0x00, 0x07, 0x10, 0x07, 0xac, 0x00, 0x4b, 0xa9, 0x00];
    assert_eq!(run_main_i(&code, 1, 1, None), 7);
}

#[test]
fn covers_jsr_w_and_wide_ret() {
    let code: Vec<u8> = vec![
        0xc9, 0x00, 0x00, 0x00, 0x09, 0x10, 0x09, 0xac, 0x00, 0x4b, 0xc4, 0xa9, 0x00, 0x00,
    ];
    assert_eq!(run_main_i(&code, 1, 1, None), 9);
}

#[test]
fn covers_invokedynamic_unsupported_path() {
    let bytes = build_class_with_invokedynamic_main();
    let class = ClassFile::parse(&bytes).expect("classfile parses");
    let err = execute_main(&class, &[]).expect_err("invokedynamic is unsupported");
    assert!(matches!(err, InterpreterError::UnsupportedOpcode(0xba, 0)));
}
