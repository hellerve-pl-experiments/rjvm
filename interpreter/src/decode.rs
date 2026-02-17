use crate::InterpreterError;

/// Branch offsets in JVM bytecode are signed and relative to the opcode address.
pub(crate) fn branch_target(
    pc: usize,
    off: isize,
    code_len: usize,
) -> Result<usize, InterpreterError> {
    let target = pc as isize + off;
    if target < 0 || target as usize >= code_len {
        return Err(InterpreterError::InvalidBranch(target));
    }
    Ok(target as usize)
}

pub(crate) fn read_u8(code: &[u8], pos: usize) -> Result<u8, InterpreterError> {
    code.get(pos)
        .copied()
        .ok_or(InterpreterError::PcOutOfBounds)
}

pub(crate) fn read_u16(code: &[u8], pos: usize) -> Result<u16, InterpreterError> {
    let b1 = read_u8(code, pos)? as u16;
    let b2 = read_u8(code, pos + 1)? as u16;
    Ok((b1 << 8) | b2)
}

pub(crate) fn read_i8(code: &[u8], pos: usize) -> Result<i8, InterpreterError> {
    Ok(read_u8(code, pos)? as i8)
}

pub(crate) fn read_i16(code: &[u8], pos: usize) -> Result<i16, InterpreterError> {
    let b1 = read_u8(code, pos)? as i16;
    let b2 = read_u8(code, pos + 1)? as i16;
    Ok((b1 << 8) | b2)
}

pub(crate) fn read_i32(code: &[u8], pos: usize) -> Result<i32, InterpreterError> {
    let b1 = read_u8(code, pos)? as i32;
    let b2 = read_u8(code, pos + 1)? as i32;
    let b3 = read_u8(code, pos + 2)? as i32;
    let b4 = read_u8(code, pos + 3)? as i32;
    Ok((b1 << 24) | (b2 << 16) | (b3 << 8) | b4)
}

pub(crate) fn branch_target_i32(
    pc: usize,
    off: i32,
    code_len: usize,
) -> Result<usize, InterpreterError> {
    branch_target(pc, off as isize, code_len)
}

pub(crate) fn parse_tableswitch(
    code: &[u8],
    op_pc: usize,
) -> Result<(i32, i32, i32, Vec<i32>), InterpreterError> {
    let base = op_pc + 1;
    let pad = (4 - (base % 4)) % 4;
    let mut p = base + pad;
    let default_off = read_i32(code, p)?;
    p += 4;
    let low = read_i32(code, p)?;
    p += 4;
    let high = read_i32(code, p)?;
    p += 4;
    if high < low {
        return Err(InterpreterError::TypeMismatch);
    }
    let count = (high - low + 1) as usize;
    let mut jump = Vec::with_capacity(count);
    for _ in 0..count {
        jump.push(read_i32(code, p)?);
        p += 4;
    }
    Ok((default_off, low, high, jump))
}

pub(crate) fn parse_lookupswitch(
    code: &[u8],
    op_pc: usize,
) -> Result<(i32, Vec<(i32, i32)>), InterpreterError> {
    let base = op_pc + 1;
    let pad = (4 - (base % 4)) % 4;
    let mut p = base + pad;
    let default_off = read_i32(code, p)?;
    p += 4;
    let npairs = read_i32(code, p)?;
    p += 4;
    if npairs < 0 {
        return Err(InterpreterError::TypeMismatch);
    }
    let mut pairs = Vec::with_capacity(npairs as usize);
    for _ in 0..npairs {
        let key = read_i32(code, p)?;
        p += 4;
        let off = read_i32(code, p)?;
        p += 4;
        pairs.push((key, off));
    }
    Ok((default_off, pairs))
}
