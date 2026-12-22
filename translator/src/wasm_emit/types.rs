#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum IntKind {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
}

impl IntKind {
    pub fn bits(self) -> u32 {
        match self {
            IntKind::I8 | IntKind::U8 => 8,
            IntKind::I16 | IntKind::U16 => 16,
            IntKind::I32 | IntKind::U32 => 32,
            IntKind::I64 | IntKind::U64 => 64,
        }
    }

    pub fn signed(self) -> bool {
        match self {
            IntKind::I8 | IntKind::I16 | IntKind::I32 | IntKind::I64 => true,
            IntKind::U8 | IntKind::U16 | IntKind::U32 | IntKind::U64 => false,
        }
    }

    pub fn is_wide(self) -> bool {
        self.bits() == 64
    }

    pub fn bytes(self) -> u32 {
        self.bits() / 8
    }

    pub fn promote(self) -> IntKind {
        if self.bits() < 32 { IntKind::I32 } else { self }
    }

    pub fn common(a: IntKind, b: IntKind) -> IntKind {
        let (a, b) = (a.promote(), b.promote());
        if a == b {
            return a;
        }
        if a.signed() == b.signed() {
            return if a.bits() >= b.bits() { a } else { b };
        }
        let (unsigned, signed) = if a.signed() { (b, a) } else { (a, b) };
        if unsigned.bits() >= signed.bits() {
            unsigned
        } else {
            signed
        }
    }

    pub fn normalize(self, value: i64) -> i64 {
        match self {
            IntKind::I8 => i64::from(value as i8),
            IntKind::U8 => i64::from(value as u8),
            IntKind::I16 => i64::from(value as i16),
            IntKind::U16 => i64::from(value as u16),
            IntKind::I32 => i64::from(value as i32),
            IntKind::U32 => i64::from(value as u32),
            IntKind::I64 | IntKind::U64 => value,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct StructId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CType {
    Void,
    Int(IntKind),
    Pointer(Box<CType>),
    Array(Box<CType>, Option<u32>),
    Struct(StructId),
    Function(Box<FuncType>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FuncType {
    pub ret: CType,
    pub params: Vec<CType>,
    pub variadic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Field {
    pub name: String,
    pub ty: CType,
    pub offset: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StructDef {
    pub name: String,
    pub fields: Option<Vec<Field>>,
    pub size: u32,
    pub align: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum VType {
    Void,
    Int(IntKind),
    Ptr,
}

impl VType {
    pub fn is_wide(self) -> bool {
        matches!(self, VType::Int(kind) if kind.is_wide())
    }
}

impl CType {
    pub fn int(&self) -> Option<IntKind> {
        if let CType::Int(kind) = self {
            Some(*kind)
        } else {
            None
        }
    }

    pub fn is_pointer_like(&self) -> bool {
        matches!(
            self,
            CType::Pointer(_) | CType::Array(..) | CType::Function(_)
        )
    }

    pub fn vtype(&self) -> VType {
        match self {
            CType::Void => VType::Void,
            CType::Int(kind) => VType::Int(*kind),
            CType::Pointer(_) | CType::Array(..) | CType::Function(_) | CType::Struct(_) => {
                VType::Ptr
            }
        }
    }
}

pub(crate) fn size_align(ty: &CType, structs: &[StructDef]) -> Option<(u32, u32)> {
    match ty {
        CType::Int(kind) => Some((kind.bytes(), kind.bytes())),
        CType::Pointer(_) => Some((4, 4)),
        CType::Array(element, Some(count)) => {
            let (size, align) = size_align(element, structs)?;
            Some((size.checked_mul(*count)?, align))
        }
        CType::Struct(id) => {
            let def = structs.get(usize::try_from(id.0).ok()?)?;
            def.fields.as_ref().map(|_| (def.size, def.align))
        }
        CType::Void | CType::Array(_, None) | CType::Function(_) => None,
    }
}

pub(crate) fn align_up(value: u32, align: u32) -> u32 {
    value.div_ceil(align) * align
}
