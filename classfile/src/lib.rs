//! Minimal Java 7 classfile parser for Milestone A.

use std::io::Read;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ClassfileError {
    #[error("unexpected EOF")]
    UnexpectedEof,
    #[error("invalid classfile magic: 0x{0:08x}")]
    InvalidMagic(u32),
    #[error("unsupported classfile version: {major}.{minor}")]
    UnsupportedVersion { major: u16, minor: u16 },
    #[error("invalid constant pool index: {0}")]
    InvalidCpIndex(u16),
    #[error("invalid modified UTF-8 in constant pool")]
    InvalidUtf8,
    #[error("unsupported constant pool tag: {0}")]
    UnsupportedConstantTag(u8),
    #[error("malformed classfile: {0}")]
    Malformed(&'static str),
}

#[derive(Debug, Clone)]
pub struct ClassFile {
    pub minor_version: u16,
    pub major_version: u16,
    pub constant_pool: ConstantPool,
    pub access_flags: u16,
    pub this_class: u16,
    pub super_class: u16,
    pub interfaces: Vec<u16>,
    pub fields: Vec<FieldInfo>,
    pub methods: Vec<MethodInfo>,
    pub attributes: Vec<AttributeInfo>,
}

impl ClassFile {
    pub fn parse(bytes: &[u8]) -> Result<Self, ClassfileError> {
        let mut r = Reader::new(bytes);
        let magic = r.u32()?;
        if magic != 0xCAFEBABE {
            return Err(ClassfileError::InvalidMagic(magic));
        }

        let minor_version = r.u16()?;
        let major_version = r.u16()?;
        if major_version != 51 {
            return Err(ClassfileError::UnsupportedVersion {
                major: major_version,
                minor: minor_version,
            });
        }

        let constant_pool = ConstantPool::parse(&mut r)?;
        let access_flags = r.u16()?;
        let this_class = r.u16()?;
        let super_class = r.u16()?;

        let interfaces_count = r.u16()? as usize;
        let mut interfaces = Vec::with_capacity(interfaces_count);
        for _ in 0..interfaces_count {
            interfaces.push(r.u16()?);
        }

        let fields = parse_fields(&mut r, &constant_pool)?;
        let methods = parse_methods(&mut r, &constant_pool)?;
        let attributes = parse_attributes(&mut r, &constant_pool)?;

        Ok(Self {
            minor_version,
            major_version,
            constant_pool,
            access_flags,
            this_class,
            super_class,
            interfaces,
            fields,
            methods,
            attributes,
        })
    }

    pub fn class_name(&self) -> Result<&str, ClassfileError> {
        let class = self.constant_pool.class_info(self.this_class)?;
        self.constant_pool.utf8(class.name_index)
    }

    pub fn find_method(
        &self,
        name: &str,
        descriptor: &str,
    ) -> Result<Option<&MethodInfo>, ClassfileError> {
        for method in &self.methods {
            let method_name = self.constant_pool.utf8(method.name_index)?;
            let method_desc = self.constant_pool.utf8(method.descriptor_index)?;
            if method_name == name && method_desc == descriptor {
                return Ok(Some(method));
            }
        }
        Ok(None)
    }

    pub fn find_method_index(
        &self,
        name: &str,
        descriptor: &str,
    ) -> Result<Option<usize>, ClassfileError> {
        for (idx, method) in self.methods.iter().enumerate() {
            let method_name = self.constant_pool.utf8(method.name_index)?;
            let method_desc = self.constant_pool.utf8(method.descriptor_index)?;
            if method_name == name && method_desc == descriptor {
                return Ok(Some(idx));
            }
        }
        Ok(None)
    }

    pub fn method_name_desc(&self, method: &MethodInfo) -> Result<(&str, &str), ClassfileError> {
        Ok((
            self.constant_pool.utf8(method.name_index)?,
            self.constant_pool.utf8(method.descriptor_index)?,
        ))
    }
}

#[derive(Debug, Clone)]
pub struct FieldInfo {
    pub access_flags: u16,
    pub name_index: u16,
    pub descriptor_index: u16,
    pub attributes: Vec<AttributeInfo>,
}

#[derive(Debug, Clone)]
pub struct MethodInfo {
    pub access_flags: u16,
    pub name_index: u16,
    pub descriptor_index: u16,
    pub attributes: Vec<AttributeInfo>,
    pub code: Option<CodeAttribute>,
}

#[derive(Debug, Clone)]
pub struct AttributeInfo {
    pub name_index: u16,
    pub info: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct CodeAttribute {
    pub max_stack: u16,
    pub max_locals: u16,
    pub code: Vec<u8>,
    pub exception_table: Vec<ExceptionTableEntry>,
}

#[derive(Debug, Clone, Copy)]
pub struct ExceptionTableEntry {
    pub start_pc: u16,
    pub end_pc: u16,
    pub handler_pc: u16,
    pub catch_type: u16,
}

#[derive(Debug, Clone)]
pub struct ConstantPool {
    entries: Vec<Option<CpInfo>>,
}

impl ConstantPool {
    fn parse(r: &mut Reader<'_>) -> Result<Self, ClassfileError> {
        let cp_count = r.u16()? as usize;
        if cp_count == 0 {
            return Err(ClassfileError::Malformed(
                "constant_pool_count must be >= 1",
            ));
        }
        let mut entries: Vec<Option<CpInfo>> = Vec::with_capacity(cp_count);
        entries.push(None);

        let mut i = 1;
        while i < cp_count {
            let tag = r.u8()?;
            let entry = match tag {
                1 => {
                    let len = r.u16()? as usize;
                    let bytes = r.bytes(len)?.to_vec();
                    let s = String::from_utf8(bytes).map_err(|_| ClassfileError::InvalidUtf8)?;
                    CpInfo::Utf8(s)
                }
                3 => CpInfo::Integer(r.u32()? as i32),
                4 => CpInfo::Float(f32::from_bits(r.u32()?)),
                5 => {
                    let high = r.u32()? as u64;
                    let low = r.u32()? as u64;
                    let bits = (high << 32) | low;
                    entries.push(Some(CpInfo::Long(bits as i64)));
                    entries.push(None);
                    i += 2;
                    continue;
                }
                6 => {
                    let high = r.u32()? as u64;
                    let low = r.u32()? as u64;
                    let bits = (high << 32) | low;
                    entries.push(Some(CpInfo::Double(f64::from_bits(bits))));
                    entries.push(None);
                    i += 2;
                    continue;
                }
                7 => CpInfo::Class(ClassInfo {
                    name_index: r.u16()?,
                }),
                8 => CpInfo::String(StringInfo {
                    string_index: r.u16()?,
                }),
                9 => CpInfo::Fieldref(MemberRefInfo {
                    class_index: r.u16()?,
                    name_and_type_index: r.u16()?,
                }),
                10 => CpInfo::Methodref(MemberRefInfo {
                    class_index: r.u16()?,
                    name_and_type_index: r.u16()?,
                }),
                11 => CpInfo::InterfaceMethodref(MemberRefInfo {
                    class_index: r.u16()?,
                    name_and_type_index: r.u16()?,
                }),
                12 => CpInfo::NameAndType(NameAndTypeInfo {
                    name_index: r.u16()?,
                    descriptor_index: r.u16()?,
                }),
                15 => CpInfo::MethodHandle {
                    reference_kind: r.u8()?,
                    reference_index: r.u16()?,
                },
                16 => CpInfo::MethodType {
                    descriptor_index: r.u16()?,
                },
                18 => CpInfo::InvokeDynamic {
                    bootstrap_method_attr_index: r.u16()?,
                    name_and_type_index: r.u16()?,
                },
                _ => return Err(ClassfileError::UnsupportedConstantTag(tag)),
            };
            entries.push(Some(entry));
            i += 1;
        }

        Ok(Self { entries })
    }

    pub fn get(&self, idx: u16) -> Result<&CpInfo, ClassfileError> {
        let idx = idx as usize;
        self.entries
            .get(idx)
            .and_then(Option::as_ref)
            .ok_or(ClassfileError::InvalidCpIndex(idx as u16))
    }

    pub fn utf8(&self, idx: u16) -> Result<&str, ClassfileError> {
        match self.get(idx)? {
            CpInfo::Utf8(s) => Ok(s),
            _ => Err(ClassfileError::Malformed("expected CONSTANT_Utf8")),
        }
    }

    pub fn class_info(&self, idx: u16) -> Result<&ClassInfo, ClassfileError> {
        match self.get(idx)? {
            CpInfo::Class(c) => Ok(c),
            _ => Err(ClassfileError::Malformed("expected CONSTANT_Class")),
        }
    }

    pub fn class_name(&self, class_index: u16) -> Result<&str, ClassfileError> {
        let c = self.class_info(class_index)?;
        self.utf8(c.name_index)
    }

    pub fn method_ref(&self, idx: u16) -> Result<&MemberRefInfo, ClassfileError> {
        match self.get(idx)? {
            CpInfo::Methodref(m) => Ok(m),
            _ => Err(ClassfileError::Malformed("expected CONSTANT_Methodref")),
        }
    }

    pub fn interface_method_ref(&self, idx: u16) -> Result<&MemberRefInfo, ClassfileError> {
        match self.get(idx)? {
            CpInfo::InterfaceMethodref(m) => Ok(m),
            _ => Err(ClassfileError::Malformed(
                "expected CONSTANT_InterfaceMethodref",
            )),
        }
    }

    pub fn invoke_dynamic(&self, idx: u16) -> Result<(u16, &NameAndTypeInfo), ClassfileError> {
        match self.get(idx)? {
            CpInfo::InvokeDynamic {
                bootstrap_method_attr_index,
                name_and_type_index,
            } => Ok((
                *bootstrap_method_attr_index,
                self.name_and_type(*name_and_type_index)?,
            )),
            _ => Err(ClassfileError::Malformed("expected CONSTANT_InvokeDynamic")),
        }
    }

    pub fn field_ref(&self, idx: u16) -> Result<&MemberRefInfo, ClassfileError> {
        match self.get(idx)? {
            CpInfo::Fieldref(f) => Ok(f),
            _ => Err(ClassfileError::Malformed("expected CONSTANT_Fieldref")),
        }
    }

    pub fn name_and_type(&self, idx: u16) -> Result<&NameAndTypeInfo, ClassfileError> {
        match self.get(idx)? {
            CpInfo::NameAndType(nt) => Ok(nt),
            _ => Err(ClassfileError::Malformed("expected CONSTANT_NameAndType")),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn is_occupied(&self, idx: usize) -> bool {
        self.entries.get(idx).map(|e| e.is_some()).unwrap_or(false)
    }
}

#[derive(Debug, Clone)]
pub enum CpInfo {
    Utf8(String),
    Integer(i32),
    Float(f32),
    Long(i64),
    Double(f64),
    Class(ClassInfo),
    String(StringInfo),
    Fieldref(MemberRefInfo),
    Methodref(MemberRefInfo),
    InterfaceMethodref(MemberRefInfo),
    NameAndType(NameAndTypeInfo),
    MethodHandle {
        reference_kind: u8,
        reference_index: u16,
    },
    MethodType {
        descriptor_index: u16,
    },
    InvokeDynamic {
        bootstrap_method_attr_index: u16,
        name_and_type_index: u16,
    },
}

#[derive(Debug, Clone)]
pub struct ClassInfo {
    pub name_index: u16,
}

#[derive(Debug, Clone)]
pub struct StringInfo {
    pub string_index: u16,
}

#[derive(Debug, Clone)]
pub struct MemberRefInfo {
    pub class_index: u16,
    pub name_and_type_index: u16,
}

#[derive(Debug, Clone)]
pub struct NameAndTypeInfo {
    pub name_index: u16,
    pub descriptor_index: u16,
}

fn parse_fields(r: &mut Reader<'_>, cp: &ConstantPool) -> Result<Vec<FieldInfo>, ClassfileError> {
    let fields_count = r.u16()? as usize;
    let mut fields = Vec::with_capacity(fields_count);
    for _ in 0..fields_count {
        fields.push(FieldInfo {
            access_flags: r.u16()?,
            name_index: r.u16()?,
            descriptor_index: r.u16()?,
            attributes: parse_attributes(r, cp)?,
        });
    }
    Ok(fields)
}

fn parse_methods(r: &mut Reader<'_>, cp: &ConstantPool) -> Result<Vec<MethodInfo>, ClassfileError> {
    let methods_count = r.u16()? as usize;
    let mut methods = Vec::with_capacity(methods_count);

    for _ in 0..methods_count {
        let access_flags = r.u16()?;
        let name_index = r.u16()?;
        let descriptor_index = r.u16()?;
        let attributes = parse_attributes(r, cp)?;
        let mut code = None;
        for attr in &attributes {
            let attr_name = cp.utf8(attr.name_index)?;
            if attr_name == "Code" {
                code = Some(parse_code_attribute(&attr.info)?);
                break;
            }
        }

        methods.push(MethodInfo {
            access_flags,
            name_index,
            descriptor_index,
            attributes,
            code,
        });
    }

    Ok(methods)
}

fn parse_attributes(
    r: &mut Reader<'_>,
    _cp: &ConstantPool,
) -> Result<Vec<AttributeInfo>, ClassfileError> {
    let attributes_count = r.u16()? as usize;
    let mut attributes = Vec::with_capacity(attributes_count);
    for _ in 0..attributes_count {
        let name_index = r.u16()?;
        let len = r.u32()? as usize;
        let info = r.bytes(len)?.to_vec();
        attributes.push(AttributeInfo { name_index, info });
    }
    Ok(attributes)
}

fn parse_code_attribute(info: &[u8]) -> Result<CodeAttribute, ClassfileError> {
    let mut r = Reader::new(info);
    // JVMS 7 Code attribute layout: stack/locals, bytecode, exception table, nested attributes.
    let max_stack = r.u16()?;
    let max_locals = r.u16()?;
    let code_len = r.u32()? as usize;
    let code = r.bytes(code_len)?.to_vec();

    let exception_table_len = r.u16()? as usize;
    let mut exception_table = Vec::with_capacity(exception_table_len);
    for _ in 0..exception_table_len {
        exception_table.push(ExceptionTableEntry {
            start_pc: r.u16()?,
            end_pc: r.u16()?,
            handler_pc: r.u16()?,
            catch_type: r.u16()?,
        });
    }

    let nested_attr_count = r.u16()? as usize;
    for _ in 0..nested_attr_count {
        let _name_index = r.u16()?;
        let attr_len = r.u32()? as usize;
        let _attr_info = r.bytes(attr_len)?;
    }

    Ok(CodeAttribute {
        max_stack,
        max_locals,
        code,
        exception_table,
    })
}

pub fn parse_from_reader(mut reader: impl Read) -> Result<ClassFile, ClassfileError> {
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|_| ClassfileError::UnexpectedEof)?;
    ClassFile::parse(&bytes)
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn u8(&mut self) -> Result<u8, ClassfileError> {
        if self.pos >= self.bytes.len() {
            return Err(ClassfileError::UnexpectedEof);
        }
        let b = self.bytes[self.pos];
        self.pos += 1;
        Ok(b)
    }

    fn u16(&mut self) -> Result<u16, ClassfileError> {
        let b1 = self.u8()? as u16;
        let b2 = self.u8()? as u16;
        Ok((b1 << 8) | b2)
    }

    fn u32(&mut self) -> Result<u32, ClassfileError> {
        let b1 = self.u8()? as u32;
        let b2 = self.u8()? as u32;
        let b3 = self.u8()? as u32;
        let b4 = self.u8()? as u32;
        Ok((b1 << 24) | (b2 << 16) | (b3 << 8) | b4)
    }

    fn bytes(&mut self, n: usize) -> Result<&'a [u8], ClassfileError> {
        if self.pos + n > self.bytes.len() {
            return Err(ClassfileError::UnexpectedEof);
        }
        let start = self.pos;
        self.pos += n;
        Ok(&self.bytes[start..self.pos])
    }
}

#[cfg(test)]
mod tests {
    use super::{ClassFile, ClassfileError};

    #[test]
    fn long_constant_occupies_two_entries() {
        // Minimal classfile containing a single CONSTANT_Long and no methods.
        let mut data: Vec<u8> = vec![];
        data.extend_from_slice(&0xCAFEBABEu32.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&51u16.to_be_bytes());

        // cp_count=7: #1 Class, #2 Utf8, #3 Class, #4 Utf8, #5 Long, #6 unusable
        data.extend_from_slice(&7u16.to_be_bytes());

        // #1 Class(name_index=2)
        data.push(7);
        data.extend_from_slice(&2u16.to_be_bytes());

        // #2 Utf8 "A"
        data.push(1);
        data.extend_from_slice(&1u16.to_be_bytes());
        data.extend_from_slice(b"A");

        // #3 Class(name_index=4)
        data.push(7);
        data.extend_from_slice(&4u16.to_be_bytes());

        // #4 Utf8 "java/lang/Object"
        data.push(1);
        data.extend_from_slice(&16u16.to_be_bytes());
        data.extend_from_slice(b"java/lang/Object");

        // #5 Long(1)
        data.push(5);
        data.extend_from_slice(&0u32.to_be_bytes());
        data.extend_from_slice(&1u32.to_be_bytes());

        // access,this,super
        data.extend_from_slice(&0x0021u16.to_be_bytes());
        data.extend_from_slice(&1u16.to_be_bytes());
        data.extend_from_slice(&3u16.to_be_bytes());

        // interfaces, fields, methods, attributes
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());

        let class = ClassFile::parse(&data).expect("classfile should parse");
        assert_eq!(class.constant_pool.len(), 7);
        assert!(class.constant_pool.is_occupied(5));
        assert!(!class.constant_pool.is_occupied(6));
    }

    #[test]
    fn rejects_wrong_major_version() {
        let mut data: Vec<u8> = vec![];
        data.extend_from_slice(&0xCAFEBABEu32.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&52u16.to_be_bytes());

        let err = ClassFile::parse(&data).expect_err("should fail version check");
        match err {
            ClassfileError::UnsupportedVersion { major, .. } => assert_eq!(major, 52),
            _ => panic!("unexpected error"),
        }
    }
}
