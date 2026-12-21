//! C types on wasm32 (ILP32: `int`, `long` and pointers are 32 bits, `char` is signed).

/// An integer type, by width and signedness.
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

    /// The integer promotion: every type narrower than `int` becomes `int`.
    pub fn promote(self) -> IntKind {
        if self.bits() < 32 { IntKind::I32 } else { self }
    }

    /// The common type of the usual arithmetic conversions.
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

    /// Reduces a value to this type's range, the way a C conversion does.
    ///
    /// Values are kept as `i64`: types up to 32 bits sign- or zero-extended, 64-bit types as
    /// their bit pattern.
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

/// A struct type's index in the translation unit's struct table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct StructId(pub u32);

/// A C type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CType {
    Void,
    Int(IntKind),
    Pointer(Box<CType>),
    Array(Box<CType>, Option<u32>),
    Struct(StructId),
    Function(Box<FuncType>),
}

/// A function type: the return type, the parameter types, and whether more arguments may
/// follow them (`...`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FuncType {
    pub ret: CType,
    pub params: Vec<CType>,
    pub variadic: bool,
}

/// A struct member and its byte offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Field {
    pub name: String,
    pub ty: CType,
    pub offset: u32,
}

/// A struct definition; `fields` is `None` until the definition is complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StructDef {
    pub name: String,
    pub fields: Option<Vec<Field>>,
    pub size: u32,
    pub align: u32,
}

/// How a value of a C type is held by the code generator.
///
/// The value of a narrow integer type is always kept in its range in an `i32`, so an
/// integer promotion costs nothing.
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
        match self {
            CType::Int(kind) => Some(*kind),
            _ => None,
        }
    }

    pub fn is_pointer_like(&self) -> bool {
        matches!(
            self,
            CType::Pointer(_) | CType::Array(..) | CType::Function(_)
        )
    }

    /// The value type after array and function decay.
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

/// Size and alignment of a complete object type, given the unit's struct table.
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

/// Rounds `value` up to a multiple of `align` (a power of two).
pub(crate) fn align_up(value: u32, align: u32) -> u32 {
    value.div_ceil(align) * align
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promotions_and_common_types() {
        assert_eq!(IntKind::U8.promote(), IntKind::I32);
        assert_eq!(IntKind::common(IntKind::U16, IntKind::U8), IntKind::I32);
        assert_eq!(IntKind::common(IntKind::I32, IntKind::U32), IntKind::U32);
        assert_eq!(IntKind::common(IntKind::U32, IntKind::I64), IntKind::I64);
        assert_eq!(IntKind::common(IntKind::U64, IntKind::I32), IntKind::U64);
        assert_eq!(IntKind::common(IntKind::I64, IntKind::U64), IntKind::U64);
    }

    #[test]
    fn normalize_wraps_like_a_conversion() {
        assert_eq!(IntKind::U8.normalize(0x1FF), 0xFF);
        assert_eq!(IntKind::I8.normalize(0xFF), -1);
        assert_eq!(IntKind::I16.normalize(0x8000), -0x8000);
        assert_eq!(IntKind::U32.normalize(-1), 0xFFFF_FFFF);
        assert_eq!(IntKind::U64.normalize(-1), -1);
    }

    #[test]
    fn sizes_of_arrays_and_structs() {
        let structs = vec![StructDef {
            name: "s".into(),
            fields: Some(Vec::new()),
            size: 8,
            align: 4,
        }];
        let array = CType::Array(Box::new(CType::Struct(StructId(0))), Some(3));

        assert_eq!(size_align(&array, &structs), Some((24, 4)));
        assert_eq!(
            size_align(&CType::Array(Box::new(CType::Void), None), &structs),
            None
        );
        assert_eq!(align_up(13, 8), 16);
        assert_eq!(CType::Int(IntKind::U64).vtype(), VType::Int(IntKind::U64));
        assert!(CType::Int(IntKind::I64).vtype().is_wide());
    }
}
