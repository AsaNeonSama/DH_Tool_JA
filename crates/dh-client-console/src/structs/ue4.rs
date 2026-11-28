/// UE 4.26.1 `FStaticConstructObjectParameters` layout (verified against `0x13DD200` and `0x28E1C46`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct FStaticConstructObjectParameters {
    /// Target `UClass*` to instantiate (`+0x00`).
    pub class: usize,
    /// Owning `UObject*` outer (`+0x08`).
    pub outer: usize,
    /// Object `FName` (`+0x10`, `0` = `NAME_None`).
    pub name: u64,
    /// `EObjectFlags` bitmask (`+0x18`).
    pub set_flags: u32,
    /// `EInternalObjectFlags` bitmask (`+0x1C`).
    pub internal_set_flags: u32,
    /// `bCopyTransientsFromClassDefaults` (`+0x20`).
    pub b_copy_transients_from_class_defaults: u8,
    /// `bAssumeTemplateIsArchetype` (`+0x21`).
    pub b_assume_template_is_archetype: u8,
    /// Alignment padding to `+0x28`.
    pub padding: [u8; 6],
    /// Optional template `UObject*` (`+0x28`).
    pub template: usize,
    /// Optional `FObjectInstancingGraph*` (`+0x30`).
    pub instance_graph: usize,
    /// Optional external `UPackage*` (`+0x38`).
    pub external_package: usize,
}

/// UE 4.26.1 `TArray<T>` header layout (`16` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct UeTArray {
    /// Heap data pointer managed by `FMemory` (`+0x00`).
    pub data: usize,
    /// Number of active elements (`+0x08`).
    pub num: i32,
    /// Allocated element capacity (`+0x0C`).
    pub max: i32,
}

/// UE 4.26.1 `FKey` layout (`24` bytes, verified at `0x2D3DC77` and `0x2D42693`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct UeFKey {
    /// Key `FName` (`+0x00`, `8` bytes).
    pub key_name: u64,
    /// Lazily populated `TSharedPtr<FKeyDetails>::Object` (`+0x08`, `0` = unset).
    pub key_details_ptr: usize,
    /// Lazily populated `TSharedPtr<FKeyDetails>::SharedReferenceCount` (`+0x10`, `0` = unset).
    pub key_details_ref: usize,
}
