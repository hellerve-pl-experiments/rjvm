//! Runtime value model and heap for a minimal JVM.

use std::collections::HashMap;

pub mod json;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Ref(ObjectRef),
    Null,
    ReturnAddress(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjectRef(pub u32);

#[derive(Debug, Clone)]
pub struct Object {
    pub class_name: String,
    pub fields: HashMap<FieldKey, Value>,
}

#[derive(Debug, Clone)]
pub enum Array {
    Int(Vec<i32>),
    Long(Vec<i64>),
    Float(Vec<f32>),
    Double(Vec<f64>),
    Ref {
        component: String,
        elements: Vec<Option<ObjectRef>>,
    },
    Byte(Vec<i8>),
    Char(Vec<u16>),
    Short(Vec<i16>),
}

#[derive(Debug, Clone)]
pub enum HeapEntry {
    Object(Object),
    Array(Array),
}

#[derive(Debug, Clone)]
struct HeapSlot {
    entry: Option<HeapEntry>,
    marked: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct GcStats {
    pub live: usize,
    pub reclaimed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FieldKey {
    pub owner: String,
    pub name: String,
    pub desc: String,
}

#[derive(Debug, Default)]
pub struct Heap {
    slots: Vec<HeapSlot>,
    free_list: Vec<u32>,
}

impl Heap {
    /// Allocates a heap entry and returns a stable, non-moving handle.
    pub fn alloc_entry(&mut self, entry: HeapEntry) -> ObjectRef {
        if let Some(idx) = self.free_list.pop() {
            let slot = self
                .slots
                .get_mut(idx as usize)
                .expect("free list index must be in bounds");
            slot.entry = Some(entry);
            slot.marked = false;
            return ObjectRef(idx);
        }

        let idx = self.slots.len() as u32;
        self.slots.push(HeapSlot {
            entry: Some(entry),
            marked: false,
        });
        ObjectRef(idx)
    }

    /// Allocates an object and returns a stable, non-moving handle.
    pub fn alloc(&mut self, obj: Object) -> ObjectRef {
        self.alloc_entry(HeapEntry::Object(obj))
    }

    /// Allocates an array and returns a stable, non-moving handle.
    pub fn alloc_array(&mut self, arr: Array) -> ObjectRef {
        self.alloc_entry(HeapEntry::Array(arr))
    }

    pub fn object(&self, r: ObjectRef) -> Option<&Object> {
        match self.slots.get(r.0 as usize)?.entry.as_ref()? {
            HeapEntry::Object(o) => Some(o),
            _ => None,
        }
    }

    pub fn object_mut(&mut self, r: ObjectRef) -> Option<&mut Object> {
        match self.slots.get_mut(r.0 as usize)?.entry.as_mut()? {
            HeapEntry::Object(o) => Some(o),
            _ => None,
        }
    }

    pub fn array(&self, r: ObjectRef) -> Option<&Array> {
        match self.slots.get(r.0 as usize)?.entry.as_ref()? {
            HeapEntry::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn array_mut(&mut self, r: ObjectRef) -> Option<&mut Array> {
        match self.slots.get_mut(r.0 as usize)?.entry.as_mut()? {
            HeapEntry::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn class_name(&self, r: ObjectRef) -> Option<String> {
        match self.slots.get(r.0 as usize)?.entry.as_ref()? {
            HeapEntry::Object(o) => Some(o.class_name.clone()),
            HeapEntry::Array(Array::Int(_)) => Some("[I".to_string()),
            HeapEntry::Array(Array::Long(_)) => Some("[J".to_string()),
            HeapEntry::Array(Array::Float(_)) => Some("[F".to_string()),
            HeapEntry::Array(Array::Double(_)) => Some("[D".to_string()),
            HeapEntry::Array(Array::Byte(_)) => Some("[B".to_string()),
            HeapEntry::Array(Array::Char(_)) => Some("[C".to_string()),
            HeapEntry::Array(Array::Short(_)) => Some("[S".to_string()),
            HeapEntry::Array(Array::Ref { component, .. }) => Some(format!("[{component}")),
        }
    }

    pub fn contains(&self, r: ObjectRef) -> bool {
        self.slots
            .get(r.0 as usize)
            .and_then(|s| s.entry.as_ref())
            .is_some()
    }

    /// Mark-sweep collection with stable object handles.
    pub fn collect_garbage(&mut self, roots: &[ObjectRef]) -> GcStats {
        self.mark_from_roots(roots);
        self.sweep()
    }

    fn mark_from_roots(&mut self, roots: &[ObjectRef]) {
        let mut worklist = Vec::new();

        for &r in roots {
            if self.mark_slot(r) {
                worklist.push(r);
            }
        }

        while let Some(r) = worklist.pop() {
            for child in self.child_refs(r) {
                if self.mark_slot(child) {
                    worklist.push(child);
                }
            }
        }
    }

    fn mark_slot(&mut self, r: ObjectRef) -> bool {
        let Some(slot) = self.slots.get_mut(r.0 as usize) else {
            return false;
        };
        if slot.entry.is_none() || slot.marked {
            return false;
        }
        slot.marked = true;
        true
    }

    fn child_refs(&self, r: ObjectRef) -> Vec<ObjectRef> {
        let Some(slot) = self.slots.get(r.0 as usize) else {
            return vec![];
        };
        let Some(entry) = slot.entry.as_ref() else {
            return vec![];
        };

        match entry {
            HeapEntry::Object(obj) => obj
                .fields
                .values()
                .filter_map(|v| match v {
                    Value::Ref(r) => Some(*r),
                    _ => None,
                })
                .collect(),
            HeapEntry::Array(Array::Ref { elements, .. }) => {
                elements.iter().filter_map(|r| *r).collect()
            }
            HeapEntry::Array(_) => vec![],
        }
    }

    fn sweep(&mut self) -> GcStats {
        let mut reclaimed = 0usize;
        let mut live = 0usize;

        for (idx, slot) in self.slots.iter_mut().enumerate() {
            match (&slot.entry, slot.marked) {
                (Some(_), true) => {
                    slot.marked = false;
                    live += 1;
                }
                (Some(_), false) => {
                    slot.entry = None;
                    reclaimed += 1;
                    self.free_list.push(idx as u32);
                }
                (None, _) => {
                    slot.marked = false;
                }
            }
        }

        GcStats { live, reclaimed }
    }
}
