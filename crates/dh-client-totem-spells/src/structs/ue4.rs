/// Minimal UE 4.26 `FWeakObjectPtr` ABI layout (`8` bytes, `4`-byte aligned).
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UeFWeakObjectPtr {
    /// Index inside `GUObjectArray` (`-1` when unset).
    pub object_index: i32,
    /// Serial number checked against `FUObjectItem::SerialNumber` (`0` when unset).
    pub object_serial_number: i32,
}

/// UE4 `FString` memory layout (`TArray<TCHAR>` on Windows x64, 16 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UeFString {
    /// Pointer to NUL-terminated UTF-16LE buffer (`nullptr` when empty).
    pub data: usize,
    /// Active element count (`ArrayNum`, normally includes trailing NUL when non-empty).
    pub num: i32,
    /// Allocated element capacity (`ArrayMax`).
    pub max: i32,
}

/// UE4 `TArray<UClass*>` / `TArray<TSubclassOf<T>>` memory layout (16 bytes on Windows x64).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UeTArrayUsize {
    /// Heap buffer allocated via UE4 `FMemory::Malloc` (`nullptr` when empty).
    pub data: usize,
    /// Active element count (`ArrayNum`).
    pub num: i32,
    /// Allocated capacity (`ArrayMax`).
    pub max: i32,
}

/// UE4 `FStaticConstructObjectParameters` memory layout (`0x40` bytes on Windows x64).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct UeConstructObjectParams {
    /// Target `UClass*` (`+0x00`).
    pub class: usize,
    /// Owning `UObject*` outer (`+0x08`).
    pub outer: usize,
    /// `FName` (`+0x10`, `NAME_None = 0` for auto-generated unique object name).
    pub name: u64,
    /// `EObjectFlags` (`+0x18`).
    pub set_flags: u32,
    /// `EInternalObjectFlags` (`+0x1C`).
    pub internal_set_flags: u32,
    /// Copy transients / archetype flags (`+0x20`).
    pub flags_pad: [u8; 8],
    /// Optional template object (`+0x28`).
    pub template: usize,
    /// Optional subobject instancing graph (`+0x30`).
    pub instance_graph: usize,
    /// Optional external package (`+0x38`).
    pub external_package: usize,
}

/// UE4 `FText` memory layout (`24` bytes on Windows x64: `TSharedRef<ITextData>` + `uint32 Flags`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct UeFText {
    /// `ITextData*` object pointer (`+0x00`).
    pub text_data: usize,
    /// `FSharedReferencer` controller pointer (`+0x08`).
    pub shared_ref_controller: usize,
    /// `FText` flags (`+0x10`) plus 4-byte tail padding.
    pub flags: u32,
    /// Trailing alignment padding (`+0x14`).
    pub pad: u32,
}

/// UE4 `FLinearColor` memory layout (`16` bytes: `R, G, B, A`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UeLinearColor {
    /// Red channel (`0.0..=1.0`).
    pub r: f32,
    /// Green channel (`0.0..=1.0`).
    pub g: f32,
    /// Blue channel (`0.0..=1.0`).
    pub b: f32,
    /// Alpha channel (`0.0..=1.0`).
    pub a: f32,
}

/// UE4 `FSlateColor` memory layout (`0x28` bytes on Windows x64).
///
/// With `color_use_rule == 0` (`UseColor_Specified`) and `shared_ref_controller == 0`,
/// passing this by value into `UTextBlock::SetColorAndOpacity` requires no refcount decrement.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UeSlateColor {
    /// Explicit RGBA color (`+0x00`).
    pub specified_color: UeLinearColor,
    /// `ESlateColorStylingMode` (`+0x10`, `0 = UseColor_Specified`).
    pub color_use_rule: u8,
    /// Alignment padding (`+0x11..+0x18`).
    pub pad: [u8; 7],
    /// `TSharedPtr<FLinearColor>` raw object pointer (`+0x18`, must remain `0`).
    pub color_table_ptr: usize,
    /// `TSharedPtr` reference controller (`+0x20`, must remain `0`).
    pub color_table_ref_controller: usize,
}

/// UE4 `FAnchors` memory layout (`16` bytes: `Minimum.X/Y`, `Maximum.X/Y`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UeAnchors {
    /// Minimum anchor X (`0.0..=1.0`).
    pub min_x: f32,
    /// Minimum anchor Y (`0.0..=1.0`).
    pub min_y: f32,
    /// Maximum anchor X (`0.0..=1.0`).
    pub max_x: f32,
    /// Maximum anchor Y (`0.0..=1.0`).
    pub max_y: f32,
}

/// UE4 `FMargin` memory layout (`16` bytes: `Left, Top, Right, Bottom`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UeMargin {
    /// Left padding (`px`).
    pub left: f32,
    /// Top padding (`px`).
    pub top: f32,
    /// Right padding (`px`).
    pub right: f32,
    /// Bottom padding (`px`).
    pub bottom: f32,
}

/// UE4 `FBox2D` memory layout (`0x14` bytes: `Min`, `Max`, `bIsValid`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UeBox2D {
    /// Minimum UV corner `(X, Y)` (`+0x00`).
    pub min: [f32; 2],
    /// Maximum UV corner `(X, Y)` (`+0x08`).
    pub max: [f32; 2],
    /// Non-zero when explicit UV crop is active (`+0x10`; `0` = full `[0..1]` UV).
    pub is_valid: u8,
    /// Alignment padding (`+0x11..+0x14`).
    pub pad: [u8; 3],
}

/// UE4 `FSlateBrush` memory layout (`0x88` bytes on Windows x64).
///
/// With `tint_color.color_table_ref_controller == 0` and `resource_proxy_ref_controller == 0`,
/// passing this into `UButton::SetStyle` (`FSlateBrush::operator=`) cleanly releases any previous
/// default Slate brush handle and binds `resource_object` (`UTexture2D*`) without refcount hazards.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UeSlateBrush {
    /// C++ virtual table slot (`+0x00`, untouched by `FSlateBrush::operator=`).
    pub vtable: usize,
    /// Desired Slate image size `(Width, Height)` in logical pixels (`+0x08`).
    pub image_size: [f32; 2],
    /// 9-slice / border margin (`+0x10`).
    pub margin: UeMargin,
    /// Brush tint color (`+0x20`, `0x28` bytes).
    pub tint_color: UeSlateColor,
    /// Bound `UTexture2D*` / `UMaterialInterface*` `UPROPERTY` resource (`+0x48`).
    pub resource_object: usize,
    /// Legacy theme resource `FName` (`+0x50`, `NAME_None = 0`).
    pub resource_name: u64,
    /// Optional UV crop box (`+0x58`, `0x14` bytes).
    pub uv_region: UeBox2D,
    /// `ESlateBrushDrawType` (`+0x6C`, `3 = Image`).
    pub draw_as: u8,
    /// `ESlateBrushTileType` (`+0x6D`, `0 = NoTile`).
    pub tiling: u8,
    /// `ESlateBrushMirrorType` (`+0x6E`, `0 = NoMirror`).
    pub mirroring: u8,
    /// `ESlateBrushImageType` (`+0x6F`, `1 = FullColor`).
    pub image_type: u8,
    /// Cached `FSlateResourceHandle` `TSharedPtr` object pointer (`+0x70`, must remain `0`).
    pub resource_proxy_ptr: usize,
    /// Cached `FSlateResourceHandle` `TSharedPtr` ref controller (`+0x78`, must remain `0`).
    pub resource_proxy_ref_controller: usize,
    /// Bitfield (`+0x80`: bit 0 = `bIsDynamicallyLoaded`, bit 1 = `bHasUObject`).
    pub flags: u8,
    /// Tail padding (`+0x81..+0x88`).
    pub flags_pad: [u8; 7],
}

/// UE4 `FSlateSound` memory layout (`0x18` bytes on Windows x64).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UeSlateSound {
    /// Optional `USoundBase*` asset (`+0x00`).
    pub resource_object: usize,
    /// Legacy deprecated sound metadata padding (`+0x08..+0x18`).
    pub legacy_pad: [u8; 16],
}

/// UE4 `FButtonStyle` memory layout (`0x278` bytes on Windows x64).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UeButtonStyle {
    /// `FSlateWidgetStyle` vtable slot (`+0x00`, untouched by `FButtonStyle::operator=`).
    pub vtable: usize,
    /// Brush drawn in default idle state (`+0x08`).
    pub normal: UeSlateBrush,
    /// Brush drawn while cursor hovers the button (`+0x90`).
    pub hovered: UeSlateBrush,
    /// Brush drawn while button is held down (`+0x118`).
    pub pressed: UeSlateBrush,
    /// Brush drawn while `bIsEnabled == false` (`+0x1A0`).
    pub disabled: UeSlateBrush,
    /// Inner content padding in normal/hovered states (`+0x228`).
    pub normal_padding: UeMargin,
    /// Inner content padding while pressed (`+0x238`).
    pub pressed_padding: UeMargin,
    /// Optional sound played when clicked (`+0x248`).
    pub pressed_slate_sound: UeSlateSound,
    /// Optional sound played when hovered (`+0x260`).
    pub hovered_slate_sound: UeSlateSound,
}

/// UE4 `FFontOutlineSettings` memory layout (`0x20` bytes on Windows x64).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UeFontOutlineSettings {
    /// Outline stroke thickness in Slate units (`+0x00`).
    pub outline_size: i32,
    /// Whether fill alpha is kept separate from outline alpha (`+0x04`).
    pub separate_fill_alpha: u8,
    /// Whether outline also applies to drop shadow (`+0x05`).
    pub apply_outline_to_drop_shadows: u8,
    /// Alignment padding (`+0x06..+0x08`).
    pub pad: [u8; 2],
    /// Optional outline material `UObject*` (`+0x08`).
    pub outline_material: usize,
    /// Outline color (`+0x10`, `FLinearColor`).
    pub outline_color: UeLinearColor,
}

/// UE4 `FSlateFontInfo` memory layout (`0x58` bytes on Windows x64).
///
/// Always keep `composite_font_ptr == 0` and `composite_font_ref_controller == 0` when passing
/// by value to `UTextBlock::SetFont` (`0x2459F70`), which decrements the caller copy's
/// `TSharedPtr` refcount on exit.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UeSlateFontInfo {
    /// Primary `UFont*` asset (`+0x00`).
    pub font_object: usize,
    /// Optional font material `UObject*` (`+0x08`).
    pub font_material: usize,
    /// Outline configuration (`+0x10`, `0x20` bytes).
    pub outline_settings: UeFontOutlineSettings,
    /// Non-UPROPERTY `TSharedPtr<const FCompositeFont>` data pointer (`+0x30`, keep `0`).
    pub composite_font_ptr: usize,
    /// Non-UPROPERTY `TSharedPtr` reference controller (`+0x38`, keep `0`).
    pub composite_font_ref_controller: usize,
    /// Named typeface entry inside `FontObject` (`+0x40`, `NAME_None = 0` uses default face).
    pub typeface_font_name: u64,
    /// Font size in Slate points (`+0x48`).
    pub size: i32,
    /// Uniform letter spacing in 1/1000 em units (`+0x4C`).
    pub letter_spacing: i32,
    /// `EFontFallback` policy (`+0x50`).
    pub font_fallback: u8,
    /// Tail alignment padding (`+0x51..+0x58`).
    pub pad: [u8; 7],
}

/// Client-side custom totem spell targeting filter matched from `UDH_TotemSpell::OnlineCode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomSpellTargetRule {
    /// `TS_Transfer_C` (`OnlineCode == "Transfer"`): living Thrall teammates only (excluding caster).
    TransferThrallTeammate,
}
