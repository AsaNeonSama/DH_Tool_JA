use crate::structs::grimoire::HelperSignatureSpec;
use crate::structs::patch::DetourSpec;

/// Fixed number of selectable spells displayed per Grimoire radial page,
/// preserving Dread Hunger's vanilla 5-slot pentagram symmetry.
pub const GRIMOIRE_SPELLS_PER_PAGE: usize = 5;

/// Defensive upper bound on spell entries accepted from `UDH_SpellListWidget::PopulateSpells`.
pub const MAX_GRIMOIRE_SPELLS: usize = 128;

/// Maximum parent-chain hops walked from `SpellList` when locating a host `UCanvasPanel`/`UOverlay`.
pub const MAX_HOST_PANEL_WALK_DEPTH: usize = 8;

/// `FMemory::Malloc` alignment used for `TArray<TSubclassOf<UDH_TotemSpell>>` buffers (pointer-aligned).
pub const UE_PTR_ARRAY_ALIGNMENT: u32 = 8;

/// `EObjectFlags::RF_Transactional` (`0x0000_0008`), matching standard UMG runtime widget construction.
pub const UE_RF_TRANSACTIONAL: u32 = 0x0000_0008;

/// `ESlateVisibility::Visible` (`0`).
pub const UE_VISIBILITY_VISIBLE: u8 = 0;
/// `ESlateVisibility::Collapsed` (`1`).
pub const UE_VISIBILITY_COLLAPSED: u8 = 1;
/// `ESlateVisibility::HitTestInvisible` (`3`, visible but completely non-interactive).
pub const UE_VISIBILITY_HIT_TEST_INVISIBLE: u8 = 3;
/// `ESlateVisibility::SelfHitTestInvisible` (`4`).
pub const UE_VISIBILITY_SELF_HIT_TEST_INVISIBLE: u8 = 4;

/// `EHorizontalAlignment::HAlign_Fill` (`0`).
///
/// Required for `Auto`-sized `UHorizontalBoxSlot` children with asymmetric horizontal padding:
/// UE 4.26's `ArrangeChildrenInStack<Orient_Horizontal>` (`0x1414CAE75`) computes
/// `(SlotWidth - ChildW) * 0.5 + Left - Right = Left + 0.5 * (Left - Right)` for `HAlign_Center`,
/// pushing asymmetric-padding slots by `+0.5 * (Left - Right)` into adjacent sibling slots.
/// `HAlign_Fill` (`0`) places each `Auto` slot cleanly at exact `Offset = Padding.Left`.
pub const UE_HALIGN_FILL: u8 = 0;
/// `EHorizontalAlignment::HAlign_Center` (`2`).
pub const UE_HALIGN_CENTER: u8 = 2;
/// `EVerticalAlignment::VAlign_Center` (`2`).
pub const UE_VALIGN_CENTER: u8 = 2;
/// `EVerticalAlignment::VAlign_Bottom` (`3`).
pub const UE_VALIGN_BOTTOM: u8 = 3;

/// `ETextJustify::Center` (`1`).
pub const UE_TEXT_JUSTIFY_CENTER: u8 = 1;

/// Pagination bar font size (`pt`) applied to the regular-weight `X` / `Y` page numerals and fallback glyphs.
///
/// Follows the established `+3 pt / step` sizing history (`18 -> 24 (+2) -> 33 (+3) -> 45 (+4) -> 48 (+5)`).
pub const PAGER_FONT_SIZE: i32 = 48;
/// Fallback slash separator font size (`pt`) used only if transient weathered `/` texture creation fails.
pub const PAGER_SLASH_FONT_SIZE: i32 = 28;
/// Minimum desired width (`px`) for each individual `48 pt` page numeral `UTextBlock` (`current` / `total`).
///
/// Comfortably exceeds every single-digit `Otto_Font` numeral (`"1"`..`"9"`, widest `"3"` ~`21.6 px`)
/// for zero horizontal jitter across page flips while auto-expanding cleanly for `"10"`.
pub const PAGER_PAGE_NUM_MIN_WIDTH: f32 = 26.0;
/// Outer horizontal padding (`px`) between `<`/`>` arrows and the split page numerals.
///
/// Preserves the exact `256.0 px` `<`-to-`>` center-to-center span (`2 * (24 + 8 + 60 + 26 + 0 + 0 + 10)`).
pub const PAGER_PAGE_NUM_OUTER_PADDING: f32 = 60.0;
/// Inner horizontal padding (`px`) between each page numeral and the centered weathered slash widget.
///
/// With bug-free `HAlign_Fill` and the `20 px` weathered `/` canvas (which already includes `~4.8 px`
/// transparent side margins on each side of the italic stroke), `0.0 px` yields exact `±23.0 px`
/// numeral centers (`12.3..15.7 px` minimum ink clearance for `48 pt` `3 / 3`, zero overlap even for `10 / 10`).
pub const PAGER_PAGE_NUM_INNER_PADDING: f32 = 0.0;
/// Bottom padding (`px`) on the `60 px`-tall arrow (`48x60`) and weathered `/` (`20x60`) slots.
///
/// Paired with `UE_VALIGN_BOTTOM` (`Y = AllottedH - ChildH - Bottom`), this locks `<`, `/`, and `>`
/// at exact `18.0 + 5.0 = 23.0 px` above the screen bottom (`/` ink bottom at `5.0 + 11.0 = 16.0 px`
/// above `HBox` bottom), matching the original `45 pt` centered height (`(70.0 - 60.0) * 0.5 = 5.0 px`)
/// with zero upward drift regardless of numeral font size or `AllottedH`.
pub const PAGER_ICON_BOTTOM_PADDING: f32 = 5.0;
/// Top padding (`px`) on each `48 pt` page numeral `UHorizontalBoxSlot`.
///
/// Paired with [`PAGER_PAGE_NUM_BOTTOM_PADDING`] (`-6.0 px`) so `Top + Bottom = 0.0` (zero extra
/// `UHorizontalBox` height growth and zero `min(AllottedH - (Top + Bottom), ChildH)` clamping).
pub const PAGER_PAGE_NUM_TOP_PADDING: f32 = 6.0;
/// Bottom padding (`px`) on each `48 pt` page numeral `UHorizontalBoxSlot` under `UE_VALIGN_BOTTOM`.
///
/// `UHorizontalBoxSlot::SetPadding` (`0x14245DF20`) stores signed `FMargin` without clamping, and
/// `ArrangeChildrenInStack<Orient_Horizontal>` (`0x1414CAEEB`) places `VAlign_Bottom` children at
/// `Y_bot = AllottedH - Bottom`. With `Otto_Font` `48 pt` (`GetMaxHeight = 70 px`, `~22.0 px` empty
/// descender space below `'3'` ink), `bottom = -6.0` places numeral ink bottoms at
/// `-6.0 + 22.0 = 16.0 px` above the `HBox` bottom — flush with the weathered `/` tip (`5.0 + 11.0 = 16.0 px`)
/// while keeping visible ink & drop shadow (`>= 13.5 px`) comfortably inside the `HBox`.
pub const PAGER_PAGE_NUM_BOTTOM_PADDING: f32 = -6.0;
/// Left and right horizontal padding (`px`) around the centered weathered slash widget.
pub const PAGER_SLASH_SIDE_PADDING: f32 = 0.0;
/// Static slash separator glyph displayed in fallback text mode if texture upload fails.
pub const PAGER_SLASH_TEXT: &str = "/";
/// Serif letter spacing (`1/1000 em`) giving regular-weight `X / Y` folio glyphs clean breathing room.
pub const PAGER_FONT_LETTER_SPACING: i32 = 55;
/// Subtle dark hairline contrast outline thickness (`px`) preserving true Regular stroke weight
/// on Dread Hunger's single-weight Grimoire fonts (`Otto_Font`/`ESCOPO_Font`) without faux-bold bloat.
pub const PAGER_FONT_OUTLINE_SIZE: i32 = 1;
/// Minimum desired width (`px`) for fallback text-only `<` and `>` button labels.
pub const PAGER_BUTTON_MIN_WIDTH: f32 = 48.0;
/// Reference nominal width (`px`) for the centered `48 pt` regular `X / Y` page indicator group
/// (accommodates `"1 / 3"` through `"10 / 10"` with balanced spacing and zero clipping).
pub const PAGER_LABEL_MIN_WIDTH: f32 = 184.0;
/// Bottom inset (`px`) positioning the pagination bar cleanly beneath the Grimoire radial ring.
pub const PAGER_BOTTOM_OFFSET: f32 = 18.0;
/// Canvas Z-Order placing the pagination bar above Grimoire background and radial layers.
pub const PAGER_CANVAS_Z_ORDER: i32 = 50;

/// Procedural weathered `<` / `>` arrow texture pixel width (`2x` supersampled for `48x60` draw size).
pub const PAGER_ARROW_TEX_WIDTH: u16 = 96;
/// Procedural weathered `<` / `>` arrow texture pixel height (`2x` supersampled for `48x60` draw size).
pub const PAGER_ARROW_TEX_HEIGHT: u16 = 120;
/// Logical Slate size `(Width, Height)` of each borderless slender weathered `<` / `>` button.
///
/// Stepped `+2` in height from `48 px` (`42 -> 48 -> 60 px`, `+6 px / step`) with a `48x60`
/// tall rectangular box matching the `96x120` `2x` supersampled texture at exact `1:1` texel density.
/// Bound directly to childless `UButton::WidgetStyle` (`SButton::ComputeDesiredSize` returns
/// `GetBorder()->ImageSize`), giving a generous `48x60` clickable hitbox with zero stretching.
pub const PAGER_ARROW_DRAW_SIZE: [f32; 2] = [48.0, 60.0];

/// Procedural weathered italic `/` separator texture pixel width (`2x` supersampled for `20x60` draw size).
pub const PAGER_SLASH_TEX_WIDTH: u16 = 40;
/// Procedural weathered italic `/` separator texture pixel height (`2x` supersampled for `20x60` draw size).
pub const PAGER_SLASH_TEX_HEIGHT: u16 = 120;
/// Logical Slate size `(Width, Height)` of the non-interactive weathered `/` separator widget.
///
/// Matches the `60 px` vertical box of the `<` / `>` arrows so the arrow and slash slots share
/// uniform `{ top: 2.0, bottom: PAGER_ICON_BOTTOM_PADDING }` padding under `UE_VALIGN_BOTTOM`,
/// locking `/` at its exact original vertical height (`y = [22..49]` inside the `60 px` box,
/// clearing the overhanging circular spell icon above while sitting bottom-flush with the `48 pt` numerals).
pub const PAGER_SLASH_DRAW_SIZE: [f32; 2] = [20.0, 60.0];

/// Fallback previous-page ASCII label used only if transient `UTexture2D` creation fails.
pub const PAGER_PREV_LABEL: &str = " < ";
/// Fallback next-page ASCII label used only if transient `UTexture2D` creation fails.
pub const PAGER_NEXT_LABEL: &str = " > ";

/// Neutral white `UButton::BackgroundColor` so `FButtonStyle` brush state tints drive appearance directly.
pub const PAGER_BUTTON_NEUTRAL_BG_RGBA: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
/// Weathered bone-ash idle tint (`FButtonStyle::Normal`) applied directly to the borderless `<` / `>` icon.
pub const PAGER_ARROW_NORMAL_TINT_RGBA: [f32; 4] = [0.86, 0.87, 0.86, 0.92];
/// Crisp pale-parchment hover highlight (`FButtonStyle::Hovered`) on the weathered `<` / `>` icon.
pub const PAGER_ARROW_HOVERED_TINT_RGBA: [f32; 4] = [1.0, 0.98, 0.92, 1.0];
/// Dark sunken charcoal-ash tint (`FButtonStyle::Pressed`) on click.
pub const PAGER_ARROW_PRESSED_TINT_RGBA: [f32; 4] = [0.48, 0.49, 0.52, 0.94];
/// Dim misty ghost-ash tint (`FButtonStyle::Disabled`) when on the first or last page.
pub const PAGER_ARROW_DISABLED_TINT_RGBA: [f32; 4] = [0.46, 0.47, 0.49, 0.26];

/// Enabled fallback text content tint (`UButton::SetColorAndOpacity`).
pub const PAGER_CONTENT_ENABLED_RGBA: [f32; 4] = [0.92, 0.92, 0.91, 0.94];
/// Disabled fallback text content tint fading glyphs softly into the Grimoire backdrop.
pub const PAGER_CONTENT_DISABLED_RGBA: [f32; 4] = [0.44, 0.45, 0.47, 0.30];

/// Weathered tarnished-ash page indicator text color (`FLinearColor` RGBA) matching Dread Hunger's dark UI.
pub const PAGER_TEXT_RGBA: [f32; 4] = [0.69, 0.70, 0.69, 0.95];
/// Subtle dark charcoal edge-definition outline (`FFontOutlineSettings::OutlineColor`) keeping
/// regular-weight `X / Y` numerals crisp over parchment/wood without thickening stroke weight.
pub const PAGER_TEXT_OUTLINE_RGBA: [f32; 4] = [0.03, 0.03, 0.04, 0.82];
/// Drop shadow offset (`FVector2D`) for clean contrast behind the regular `X / Y` indicator.
pub const PAGER_TEXT_SHADOW_OFFSET: [f32; 2] = [2.0, 2.0];
/// Drop shadow color (`FLinearColor` RGBA).
pub const PAGER_TEXT_SHADOW_RGBA: [f32; 4] = [0.01, 0.01, 0.02, 0.88];

/// Maximum widgets inspected per `UWidgetTree` when cloning the Grimoire's in-game `FSlateFontInfo`.
pub const MAX_FONT_SEARCH_WIDGETS: usize = 64;
/// Primary fallback Dread Hunger weathered serif font asset path (`UFont`).
pub const DH_PRIMARY_FONT_ASSET_PATH: &str = "/Game/Fonts/Otto_Font.Otto_Font";
/// Secondary fallback Dread Hunger antique serif font asset path (`UFont`).
pub const DH_SECONDARY_FONT_ASSET_PATH: &str = "/Game/Fonts/ESCOPO_Font.ESCOPO_Font";

/// `EPixelFormat::PF_B8G8R8A8` (`2`) verified against `GPixelFormats` (`0x486F3E0`, `blockBytes = 4`).
pub const UE_PF_B8G8R8A8: u8 = 2;
/// `FBulkDataBase::Lock` `LOCK_READ_WRITE` (`2`) flag verified in `UTexture2D::CreateTransient`.
pub const UE_BULKDATA_LOCK_READ_WRITE: u32 = 2;
/// `TextureFilter::TF_Bilinear` (`1`).
pub const UE_TEXTURE_FILTER_BILINEAR: u8 = 1;
/// `TextureGroup::TEXTUREGROUP_UI` (`16`).
pub const UE_TEXTURE_GROUP_UI: u8 = 16;
/// `TextureAddress::TA_Clamp` (`1`).
pub const UE_TEXTURE_ADDRESS_CLAMP: u8 = 1;
/// `UStreamableRenderAsset` non-streaming flags (`0x18`) set by `UImage::SetBrushFromTexture` (`0x2457D9B`).
pub const UE_TEXTURE_NON_STREAMING_FLAGS: u8 = 0x18;
/// `UTexture::SRGB` bitmask (`0x01`) inside byte `+0x85`.
pub const UE_TEXTURE_SRGB_BIT: u8 = 0x01;
/// `ESlateBrushDrawType::NoDrawType` (`0`, hides button box in borderless fallback mode).
pub const UE_SLATE_BRUSH_DRAW_NONE: u8 = 0;
/// `ESlateBrushDrawType::Image` (`3`).
pub const UE_SLATE_BRUSH_DRAW_IMAGE: u8 = 3;
/// `ESlateBrushImageType::FullColor` (`1`).
pub const UE_SLATE_BRUSH_IMAGE_FULL_COLOR: u8 = 1;
/// `FSlateBrush::bHasUObject` bit (`0x02`) inside byte `+0x80`.
pub const UE_SLATE_BRUSH_FLAG_HAS_UOBJECT: u8 = 0x02;

// ---------------------------------------------------------------------------
// Verified UE4 struct offsets in `DreadHunger-Win64-Shipping.exe`
// ---------------------------------------------------------------------------

/// `UObject::ClassPrivate` (`UClass*`) offset.
pub const OFFSET_UOBJECT_CLASS_PRIVATE: usize = 0x10;
/// `UObject::OuterPrivate` (`UObject*`) offset verified in `UWidgetTree::GetWorld` (`0x2423996`).
pub const OFFSET_UOBJECT_OUTER_PRIVATE: usize = 0x20;
/// `UStruct::ChainArray` (`FStructBaseChain**`) offset used by client `IsA`.
pub const OFFSET_USTRUCT_CHAIN_ARRAY: usize = 0x30;
/// `UStruct::ChainDepth` (`i32`) offset used by client `IsA`.
pub const OFFSET_USTRUCT_CHAIN_DEPTH: usize = 0x38;
/// `UClass::ClassDefaultObject` (`UObject*`) offset.
pub const OFFSET_UCLASS_CDO: usize = 0x118;

/// `UDH_TotemSpell::bDefault` (`bool`) offset checked by `UDH_TotemSpell::IsAvailable`.
pub const OFFSET_TOTEM_SPELL_IS_DEFAULT: usize = 0x120;
/// `UDH_TotemSpell::bReleased` (`bool`) offset checked by `UDH_TotemSpell::IsAvailable`.
pub const OFFSET_TOTEM_SPELL_IS_RELEASED: usize = 0x121;

/// `UWidget::Slot` (`UPanelSlot*`) offset.
pub const OFFSET_UWIDGET_SLOT: usize = 0x28;
/// `UPanelSlot::Parent` (`UPanelWidget*`) offset.
pub const OFFSET_UPANELSLOT_PARENT: usize = 0x28;
/// `UUserWidget::WidgetTree` (`UWidgetTree*`) offset.
pub const OFFSET_UUSERWIDGET_WIDGET_TREE: usize = 0x1D8;
/// `UWidgetTree::RootWidget` (`UWidget*`) offset.
pub const OFFSET_UWIDGETTREE_ROOT_WIDGET: usize = 0x28;

/// `UDH_GrimoirePageWidget::OpenSound` (`USoundBase*`) offset.
pub const OFFSET_GRIMOIRE_PAGE_OPEN_SOUND: usize = 0x2E8;
/// `UDH_GrimoirePageWidget::CloseButton` (`UButton*`) offset.
pub const OFFSET_GRIMOIRE_PAGE_CLOSE_BUTTON: usize = 0x2F8;
/// `UDH_GrimoireSpellsPage::SpellList` (`UDH_SpellListWidget*`) offset.
pub const OFFSET_GRIMOIRE_SPELLS_PAGE_SPELL_LIST: usize = 0x310;
/// `UDH_GrimoireSpellsPage::SpellDragEndSound` (`USoundBase*`) offset.
pub const OFFSET_GRIMOIRE_SPELLS_PAGE_DRAG_END_SOUND: usize = 0x330;

/// `UButton::WidgetStyle` (`FButtonStyle`) offset verified in `UButton::SetStyle` (`0x245FE0D`).
pub const OFFSET_UBUTTON_WIDGET_STYLE: usize = 0x128;
/// `FButtonStyle::PressedSlateSound` (`FSlateSound`) offset inside `FButtonStyle`.
pub const OFFSET_BUTTON_STYLE_PRESSED_SOUND: usize = 0x248;
/// `FButtonStyle::HoveredSlateSound` (`FSlateSound`) offset inside `FButtonStyle`.
pub const OFFSET_BUTTON_STYLE_HOVERED_SOUND: usize = 0x260;

/// `UDH_TextBlockWidget::Label` (`UTextBlock*`) offset.
pub const OFFSET_DH_TEXTBLOCK_WIDGET_LABEL: usize = 0x300;

/// `UTextBlock::Font` (`FSlateFontInfo`, `0x58` bytes) offset verified in `UTextBlock::SetFont`.
pub const OFFSET_UTEXTBLOCK_FONT: usize = 0x188;
/// `UTextBlock::Font.Size` (`i32`) offset (`Font` `+0x188` + `FSlateFontInfo::Size` `+0x48`).
pub const OFFSET_UTEXTBLOCK_FONT_SIZE: usize = 0x1D0;
/// `UTextBlock::ShadowOffset` (`FVector2D`) offset.
pub const OFFSET_UTEXTBLOCK_SHADOW_OFFSET: usize = 0x268;
/// `UTextBlock::ShadowColorAndOpacity` (`FLinearColor`) offset.
pub const OFFSET_UTEXTBLOCK_SHADOW_COLOR: usize = 0x270;
/// `UTextBlock::MinDesiredWidth` (`f32`) offset.
pub const OFFSET_UTEXTBLOCK_MIN_DESIRED_WIDTH: usize = 0x290;

/// `UStreamableRenderAsset` non-streaming flags byte offset (`+0x54`).
pub const OFFSET_UTEXTURE_STREAMING_FLAGS: usize = 0x54;
/// `UTexture::Filter` (`TextureFilter`) offset (`+0x7D`).
pub const OFFSET_UTEXTURE_FILTER: usize = 0x7D;
/// `UTexture::LODGroup` (`TextureGroup`) offset (`+0x7F`).
pub const OFFSET_UTEXTURE_LOD_GROUP: usize = 0x7F;
/// `UTexture::SRGB` bitfield byte offset (`+0x85`).
pub const OFFSET_UTEXTURE_SRGB_FLAGS: usize = 0x85;
/// `UTexture2D::AddressX` (`TextureAddress`) offset (`+0xE1`).
pub const OFFSET_UTEXTURE2D_ADDRESS_X: usize = 0xE1;
/// `UTexture2D::AddressY` (`TextureAddress`) offset (`+0xE2`).
pub const OFFSET_UTEXTURE2D_ADDRESS_Y: usize = 0xE2;
/// `UTexture2D::PlatformData` (`FTexturePlatformData*`) offset (`+0xF0`).
pub const OFFSET_UTEXTURE2D_PLATFORM_DATA: usize = 0xF0;
/// `FTexturePlatformData::Mips` (`TIndirectArray<FTexture2DMipMap>`) data pointer offset (`+0x18`).
pub const OFFSET_PLATFORM_DATA_MIPS_DATA: usize = 0x18;
/// `FTexturePlatformData::Mips` element count (`i32`) offset (`+0x20`).
pub const OFFSET_PLATFORM_DATA_MIPS_NUM: usize = 0x20;
/// `FTexture2DMipMap::BulkData` (`FBulkDataBase`) offset (`+0x10`).
pub const OFFSET_TEXTURE_MIP_BULK_DATA: usize = 0x10;

/// `FPointerEvent::WheelDelta` (`f32`) offset verified via `UKismetInputLibrary::PointerEvent_GetWheelDelta`.
pub const OFFSET_FPOINTER_EVENT_WHEEL_DELTA: usize = 0x64;

// ---------------------------------------------------------------------------
// Verified detour target RVAs and RIP-independent prologues
// ---------------------------------------------------------------------------

/// `UDH_SpellListWidget::PopulateSpells(TArray<TSubclassOf<UDH_TotemSpell>>)` client RVA.
pub const RVA_SPELL_LIST_POPULATE_SPELLS: usize = 0x00FA_DE10;
/// Leading 12-byte RIP-independent prologue of `UDH_SpellListWidget::PopulateSpells`.
pub const PROLOGUE_SPELL_LIST_POPULATE_SPELLS: &[u8] = &[
    0x48, 0x83, 0xEC, 0x48, // sub rsp, 48h
    0x48, 0x89, 0x6C, 0x24, 0x60, // mov qword ptr [rsp+60h], rbp
    0x48, 0x8B, 0xE9, // mov rbp, rcx
];
/// Detour specification for `UDH_SpellListWidget::PopulateSpells`.
pub const DETOUR_SPELL_LIST_POPULATE_SPELLS: DetourSpec = DetourSpec {
    name: "UDH_SpellListWidget::PopulateSpells",
    rva: RVA_SPELL_LIST_POPULATE_SPELLS,
    expected_prologue: PROLOGUE_SPELL_LIST_POPULATE_SPELLS,
};

/// `UDH_SpellListWidget::NativeDestruct()` client RVA.
pub const RVA_SPELL_LIST_NATIVE_DESTRUCT: usize = 0x00F9_AEA0;
/// Leading 9-byte RIP-independent prologue of `UDH_SpellListWidget::NativeDestruct`.
pub const PROLOGUE_SPELL_LIST_NATIVE_DESTRUCT: &[u8] = &[
    0x40, 0x53, // push rbx
    0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
    0x48, 0x8B, 0xD9, // mov rbx, rcx
];
/// Detour specification for `UDH_SpellListWidget::NativeDestruct`.
pub const DETOUR_SPELL_LIST_NATIVE_DESTRUCT: DetourSpec = DetourSpec {
    name: "UDH_SpellListWidget::NativeDestruct",
    rva: RVA_SPELL_LIST_NATIVE_DESTRUCT,
    expected_prologue: PROLOGUE_SPELL_LIST_NATIVE_DESTRUCT,
};

/// `UDH_GrimoireSpellsPage::NativeOnInitialized()` client RVA.
pub const RVA_GRIMOIRE_SPELLS_PAGE_ON_INITIALIZED: usize = 0x00F9_E630;
/// Leading 14-byte RIP-independent prologue of `UDH_GrimoireSpellsPage::NativeOnInitialized`.
pub const PROLOGUE_GRIMOIRE_SPELLS_PAGE_ON_INITIALIZED: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x18, // mov qword ptr [rsp+18h], rbx
    0x48, 0x89, 0x74, 0x24, 0x20, // mov qword ptr [rsp+20h], rsi
    0x55, // push rbp
    0x57, // push rdi
    0x41, 0x56, // push r14
];
/// Detour specification for `UDH_GrimoireSpellsPage::NativeOnInitialized`.
pub const DETOUR_GRIMOIRE_SPELLS_PAGE_ON_INITIALIZED: DetourSpec = DetourSpec {
    name: "UDH_GrimoireSpellsPage::NativeOnInitialized",
    rva: RVA_GRIMOIRE_SPELLS_PAGE_ON_INITIALIZED,
    expected_prologue: PROLOGUE_GRIMOIRE_SPELLS_PAGE_ON_INITIALIZED,
};

/// `UDH_GrimoireSpellsPage::NativeDestruct()` client RVA.
pub const RVA_GRIMOIRE_SPELLS_PAGE_NATIVE_DESTRUCT: usize = 0x00F9_9720;
/// Leading 13-byte RIP-independent prologue of `UDH_GrimoireSpellsPage::NativeDestruct`.
pub const PROLOGUE_GRIMOIRE_SPELLS_PAGE_NATIVE_DESTRUCT: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x10, // mov qword ptr [rsp+10h], rbx
    0x57, // push rdi
    0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
    0x48, 0x8B, 0xD9, // mov rbx, rcx
];
/// Detour specification for `UDH_GrimoireSpellsPage::NativeDestruct`.
pub const DETOUR_GRIMOIRE_SPELLS_PAGE_NATIVE_DESTRUCT: DetourSpec = DetourSpec {
    name: "UDH_GrimoireSpellsPage::NativeDestruct",
    rva: RVA_GRIMOIRE_SPELLS_PAGE_NATIVE_DESTRUCT,
    expected_prologue: PROLOGUE_GRIMOIRE_SPELLS_PAGE_NATIVE_DESTRUCT,
};

/// `UButton::SlateHandleClicked()` client RVA.
pub const RVA_UBUTTON_SLATE_HANDLE_CLICKED: usize = 0x0246_2110;
/// Leading 9-byte RIP-independent prologue of `UButton::SlateHandleClicked`.
pub const PROLOGUE_UBUTTON_SLATE_HANDLE_CLICKED: &[u8] = &[
    0x40, 0x53, // push rbx
    0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
    0x48, 0x8B, 0xDA, // mov rbx, rdx
];
/// Detour specification for `UButton::SlateHandleClicked`.
pub const DETOUR_UBUTTON_SLATE_HANDLE_CLICKED: DetourSpec = DetourSpec {
    name: "UButton::SlateHandleClicked",
    rva: RVA_UBUTTON_SLATE_HANDLE_CLICKED,
    expected_prologue: PROLOGUE_UBUTTON_SLATE_HANDLE_CLICKED,
};

/// `UUserWidget::NativeOnMouseWheel(const FGeometry&, const FPointerEvent&)` client RVA.
pub const RVA_UUSERWIDGET_NATIVE_ON_MOUSE_WHEEL: usize = 0x0242_CB90;
/// Leading 9-byte RIP-independent prologue of `UUserWidget::NativeOnMouseWheel`.
pub const PROLOGUE_UUSERWIDGET_NATIVE_ON_MOUSE_WHEEL: &[u8] = &[
    0x40, 0x53, // push rbx
    0x48, 0x81, 0xEC, 0x30, 0x01, 0x00, 0x00, // sub rsp, 130h
];
/// Detour specification for `UUserWidget::NativeOnMouseWheel`.
pub const DETOUR_UUSERWIDGET_NATIVE_ON_MOUSE_WHEEL: DetourSpec = DetourSpec {
    name: "UUserWidget::NativeOnMouseWheel",
    rva: RVA_UUSERWIDGET_NATIVE_ON_MOUSE_WHEEL,
    expected_prologue: PROLOGUE_UUSERWIDGET_NATIVE_ON_MOUSE_WHEEL,
};

/// Complete list of Grimoire pagination detour specifications verified in tests.
pub const GRIMOIRE_DETOUR_SPECS: &[&DetourSpec] = &[
    &DETOUR_SPELL_LIST_POPULATE_SPELLS,
    &DETOUR_SPELL_LIST_NATIVE_DESTRUCT,
    &DETOUR_GRIMOIRE_SPELLS_PAGE_ON_INITIALIZED,
    &DETOUR_GRIMOIRE_SPELLS_PAGE_NATIVE_DESTRUCT,
    &DETOUR_UBUTTON_SLATE_HANDLE_CLICKED,
    &DETOUR_UUSERWIDGET_NATIVE_ON_MOUSE_WHEEL,
];

// ---------------------------------------------------------------------------
// Verified UE4 / UMG client helper function RVAs and leading signatures
// ---------------------------------------------------------------------------

/// `FMemory::Malloc(SIZE_T Count, uint32 Alignment)` client RVA.
pub const RVA_FMEMORY_MALLOC: usize = 0x010E_1A80;
/// `FMemory::Free(void* Original)` client RVA.
pub const RVA_FMEMORY_FREE: usize = 0x010D_50F0;
/// `FStaticConstructObjectParameters::FStaticConstructObjectParameters(const UClass*)` client RVA.
pub const RVA_FSTATIC_CONSTRUCT_PARAMS_CTOR: usize = 0x013D_D200;
/// `StaticConstructObject_Internal(const FStaticConstructObjectParameters&)` client RVA.
pub const RVA_STATIC_CONSTRUCT_OBJECT_INTERNAL: usize = 0x013F_26F0;
/// `FText::FromString(const FString&)` (deep-copy overload) client RVA.
pub const RVA_FTEXT_FROM_STRING_COPY: usize = 0x0110_DD90;

/// `UButton::GetPrivateStaticClass()` client RVA.
pub const RVA_UBUTTON_STATIC_CLASS: usize = 0x0247_4F70;
/// `UTextBlock::GetPrivateStaticClass()` client RVA.
pub const RVA_UTEXTBLOCK_STATIC_CLASS: usize = 0x0248_AEC0;
/// `UHorizontalBox::GetPrivateStaticClass()` client RVA.
pub const RVA_UHORIZONTALBOX_STATIC_CLASS: usize = 0x0247_C6C0;
/// `UCanvasPanel::GetPrivateStaticClass()` client RVA.
pub const RVA_UCANVASPANEL_STATIC_CLASS: usize = 0x0247_3750;
/// `UOverlay::GetPrivateStaticClass()` client RVA.
pub const RVA_UOVERLAY_STATIC_CLASS: usize = 0x0248_0530;

/// `UContentWidget::SetContent(UWidget*)` client RVA.
pub const RVA_UCONTENTWIDGET_SET_CONTENT: usize = 0x0245_89C0;
/// `UHorizontalBox::AddChildToHorizontalBox(UWidget*)` client RVA.
pub const RVA_UHORIZONTALBOX_ADD_CHILD: usize = 0x023F_A6B0;
/// `UCanvasPanel::AddChildToCanvas(UWidget*)` client RVA.
pub const RVA_UCANVASPANEL_ADD_CHILD: usize = 0x023F_A5E0;
/// `UOverlay::AddChildToOverlay(UWidget*)` client RVA.
pub const RVA_UOVERLAY_ADD_CHILD: usize = 0x023F_A700;

/// `UTextBlock::SetText(FText)` (by-value, callee destroys `InText`) client RVA.
pub const RVA_UTEXTBLOCK_SET_TEXT: usize = 0x0246_0480;
/// `UTextBlock::SetColorAndOpacity(FSlateColor)` (by-value) client RVA.
pub const RVA_UTEXTBLOCK_SET_COLOR_AND_OPACITY: usize = 0x0245_8470;
/// `UTextBlock::SetJustification(ETextJustify::Type)` client RVA.
pub const RVA_UTEXTBLOCK_SET_JUSTIFICATION: usize = 0x0245_BAD0;
/// `UButton::SetBackgroundColor(FLinearColor)` client RVA.
pub const RVA_UBUTTON_SET_BACKGROUND_COLOR: usize = 0x0245_6D40;
/// `UWidget::SetVisibility(ESlateVisibility)` client RVA.
pub const RVA_UWIDGET_SET_VISIBILITY: usize = 0x0246_1330;
/// `UWidget::SetIsEnabled(bool)` client RVA.
pub const RVA_UWIDGET_SET_IS_ENABLED: usize = 0x0245_B250;
/// `UWidget::IsVisible()` client RVA.
pub const RVA_UWIDGET_IS_VISIBLE: usize = 0x0242_AAE0;

/// `UCanvasPanelSlot::SetAnchors(FAnchors)` client RVA.
pub const RVA_UCANVASPANELSLOT_SET_ANCHORS: usize = 0x0245_66B0;
/// `UCanvasPanelSlot::SetAlignment(FVector2D)` (8-byte register-packed) client RVA.
pub const RVA_UCANVASPANELSLOT_SET_ALIGNMENT: usize = 0x0245_6190;
/// `UCanvasPanelSlot::SetPosition(FVector2D)` (8-byte register-packed) client RVA.
pub const RVA_UCANVASPANELSLOT_SET_POSITION: usize = 0x0245_E570;
/// `UCanvasPanelSlot::SetAutoSize(bool)` client RVA.
pub const RVA_UCANVASPANELSLOT_SET_AUTO_SIZE: usize = 0x0245_6A60;
/// `UCanvasPanelSlot::SetZOrder(int32)` client RVA.
pub const RVA_UCANVASPANELSLOT_SET_ZORDER: usize = 0x0246_1A00;

/// `UOverlaySlot::SetHorizontalAlignment(EHorizontalAlignment)` client RVA.
pub const RVA_UOVERLAYSLOT_SET_HALIGN: usize = 0x0245_AD20;
/// `UOverlaySlot::SetVerticalAlignment(EVerticalAlignment)` client RVA.
pub const RVA_UOVERLAYSLOT_SET_VALIGN: usize = 0x0246_1030;
/// `UOverlaySlot::SetPadding(FMargin)` client RVA.
pub const RVA_UOVERLAYSLOT_SET_PADDING: usize = 0x0245_DF60;

/// `UHorizontalBoxSlot::SetHorizontalAlignment(EHorizontalAlignment)` client RVA.
pub const RVA_UHBOXSLOT_SET_HALIGN: usize = 0x0245_AD10;
/// `UHorizontalBoxSlot::SetVerticalAlignment(EVerticalAlignment)` client RVA.
pub const RVA_UHBOXSLOT_SET_VALIGN: usize = 0x0246_1020;
/// `UHorizontalBoxSlot::SetPadding(FMargin)` client RVA.
pub const RVA_UHBOXSLOT_SET_PADDING: usize = 0x0245_DF20;

/// `UDH_GameplayStatics::PlayUISound(UObject*, USoundBase*)` client RVA.
pub const RVA_DH_PLAY_UI_SOUND: usize = 0x00F0_D530;

/// `UButton::SetStyle(const FButtonStyle&)` client RVA.
pub const RVA_UBUTTON_SET_STYLE: usize = 0x0245_FE00;
/// `UButton::SetColorAndOpacity(FLinearColor)` client RVA.
pub const RVA_UBUTTON_SET_COLOR_AND_OPACITY: usize = 0x0245_8390;
/// `UTextBlock::SetFont(FSlateFontInfo)` (by-value) client RVA.
pub const RVA_UTEXTBLOCK_SET_FONT: usize = 0x0245_9F70;

/// `UWidgetTree::GetPrivateStaticClass()` client RVA.
pub const RVA_UWIDGETTREE_STATIC_CLASS: usize = 0x0249_F800;
/// `UWidgetTree::GetAllWidgets(TArray<UWidget*>&)` client RVA.
pub const RVA_UWIDGETTREE_GET_ALL_WIDGETS: usize = 0x0241_ACD0;
/// `UUserWidget::GetPrivateStaticClass()` client RVA.
pub const RVA_UUSERWIDGET_STATIC_CLASS: usize = 0x0248_F920;
/// `UDH_TextBlockWidget::GetPrivateStaticClass()` client RVA.
pub const RVA_DH_TEXTBLOCKWIDGET_STATIC_CLASS: usize = 0x0107_B6D0;
/// `UFont::GetPrivateStaticClass()` client RVA.
pub const RVA_UFONT_STATIC_CLASS: usize = 0x02DE_20E0;
/// `StaticLoadObject(UClass*, UObject*, const TCHAR*, ...)` client RVA.
pub const RVA_STATIC_LOAD_OBJECT: usize = 0x013F_4CC0;

/// `UTexture2D::CreateTransient(int32, int32, EPixelFormat, FName)` client RVA.
pub const RVA_UTEXTURE2D_CREATE_TRANSIENT: usize = 0x02CD_3A30;
/// `UTexture2D::UpdateResource()` client RVA.
pub const RVA_UTEXTURE2D_UPDATE_RESOURCE: usize = 0x02CE_03C0;
/// `FBulkDataBase::Lock(uint32)` client RVA.
pub const RVA_FBULKDATA_LOCK: usize = 0x0125_62A0;
/// `FBulkDataBase::Unlock()` client RVA.
pub const RVA_FBULKDATA_UNLOCK: usize = 0x0125_DFC0;

/// Complete list of UE4 / UMG helper signatures verified before installing Grimoire pagination detours.
pub const GRIMOIRE_HELPER_SIGNATURES: &[HelperSignatureSpec] = &[
    HelperSignatureSpec {
        name: "FMemory::Malloc",
        rva: RVA_FMEMORY_MALLOC,
        expected: &[0x48, 0x89, 0x5C, 0x24, 0x08, 0x57, 0x48, 0x83, 0xEC, 0x20],
    },
    HelperSignatureSpec {
        name: "FMemory::Free",
        rva: RVA_FMEMORY_FREE,
        expected: &[0x48, 0x85, 0xC9, 0x74, 0x2E, 0x53, 0x48, 0x83, 0xEC, 0x20],
    },
    HelperSignatureSpec {
        name: "FStaticConstructObjectParameters::ctor",
        rva: RVA_FSTATIC_CONSTRUCT_PARAMS_CTOR,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0xD9, 0x48, 0x89, 0x11,
        ],
    },
    HelperSignatureSpec {
        name: "StaticConstructObject_Internal",
        rva: RVA_STATIC_CONSTRUCT_OBJECT_INTERNAL,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x10, 0x48, 0x89, 0x74, 0x24, 0x18, 0x55, 0x57, 0x41, 0x54,
            0x41, 0x56, 0x41, 0x57,
        ],
    },
    HelperSignatureSpec {
        name: "FText::FromString",
        rva: RVA_FTEXT_FROM_STRING_COPY,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x18, 0x48, 0x89, 0x74, 0x24, 0x20, 0x41, 0x56, 0x48, 0x83,
            0xEC, 0x60,
        ],
    },
    HelperSignatureSpec {
        name: "UButton::GetPrivateStaticClass",
        rva: RVA_UBUTTON_STATIC_CLASS,
        expected: &[0x4C, 0x8B, 0xDC, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UTextBlock::GetPrivateStaticClass",
        rva: RVA_UTEXTBLOCK_STATIC_CLASS,
        expected: &[0x4C, 0x8B, 0xDC, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UHorizontalBox::GetPrivateStaticClass",
        rva: RVA_UHORIZONTALBOX_STATIC_CLASS,
        expected: &[0x4C, 0x8B, 0xDC, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UCanvasPanel::GetPrivateStaticClass",
        rva: RVA_UCANVASPANEL_STATIC_CLASS,
        expected: &[0x4C, 0x8B, 0xDC, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UOverlay::GetPrivateStaticClass",
        rva: RVA_UOVERLAY_STATIC_CLASS,
        expected: &[0x4C, 0x8B, 0xDC, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UContentWidget::SetContent",
        rva: RVA_UCONTENTWIDGET_SET_CONTENT,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x08, 0x57, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0x01,
        ],
    },
    HelperSignatureSpec {
        name: "UHorizontalBox::AddChildToHorizontalBox",
        rva: RVA_UHORIZONTALBOX_ADD_CHILD,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0xB5, 0xFD, 0xFF, 0xFF,
        ],
    },
    HelperSignatureSpec {
        name: "UCanvasPanel::AddChildToCanvas",
        rva: RVA_UCANVASPANEL_ADD_CHILD,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x85, 0xFE, 0xFF, 0xFF,
        ],
    },
    HelperSignatureSpec {
        name: "UOverlay::AddChildToOverlay",
        rva: RVA_UOVERLAY_ADD_CHILD,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x65, 0xFD, 0xFF, 0xFF,
        ],
    },
    HelperSignatureSpec {
        name: "UTextBlock::SetText",
        rva: RVA_UTEXTBLOCK_SET_TEXT,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x10, 0x48, 0x89, 0x6C, 0x24, 0x18, 0x56, 0x57, 0x41, 0x56,
        ],
    },
    HelperSignatureSpec {
        name: "UTextBlock::SetColorAndOpacity",
        rva: RVA_UTEXTBLOCK_SET_COLOR_AND_OPACITY,
        expected: &[0x40, 0x53, 0x48, 0x83, 0xEC, 0x60, 0x48, 0x8B, 0xD9],
    },
    HelperSignatureSpec {
        name: "UTextBlock::SetJustification",
        rva: RVA_UTEXTBLOCK_SET_JUSTIFICATION,
        expected: &[0x48, 0x83, 0xEC, 0x48, 0x88, 0x91, 0x0B, 0x01, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UButton::SetBackgroundColor",
        rva: RVA_UBUTTON_SET_BACKGROUND_COLOR,
        expected: &[0x48, 0x8B, 0xC4, 0x48, 0x83, 0xEC, 0x68, 0x0F, 0x10, 0x02],
    },
    HelperSignatureSpec {
        name: "UWidget::SetVisibility",
        rva: RVA_UWIDGET_SET_VISIBILITY,
        expected: &[0x40, 0x53, 0x48, 0x83, 0xEC, 0x50, 0x0F, 0xB6, 0xDA],
    },
    HelperSignatureSpec {
        name: "UWidget::SetIsEnabled",
        rva: RVA_UWIDGET_SET_IS_ENABLED,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x60, 0x44, 0x0F, 0xB6, 0x81, 0xB4, 0x00, 0x00, 0x00,
        ],
    },
    HelperSignatureSpec {
        name: "UWidget::IsVisible",
        rva: RVA_UWIDGET_IS_VISIBLE,
        expected: &[0x48, 0x89, 0x5C, 0x24, 0x08, 0x57, 0x48, 0x83, 0xEC, 0x30],
    },
    HelperSignatureSpec {
        name: "UCanvasPanelSlot::SetAnchors",
        rva: RVA_UCANVASPANELSLOT_SET_ANCHORS,
        expected: &[
            0x48, 0x83, 0xEC, 0x58, 0x0F, 0x10, 0x02, 0x0F, 0x11, 0x41, 0x48,
        ],
    },
    HelperSignatureSpec {
        name: "UCanvasPanelSlot::SetAlignment",
        rva: RVA_UCANVASPANELSLOT_SET_ALIGNMENT,
        expected: &[
            0x48, 0x8B, 0xC4, 0x41, 0x57, 0x48, 0x83, 0xEC, 0x50, 0x4C, 0x8B, 0x79, 0x68,
        ],
    },
    HelperSignatureSpec {
        name: "UCanvasPanelSlot::SetPosition",
        rva: RVA_UCANVASPANELSLOT_SET_POSITION,
        expected: &[0x48, 0x83, 0xEC, 0x58, 0x48, 0x8B, 0x41, 0x68],
    },
    HelperSignatureSpec {
        name: "UCanvasPanelSlot::SetAutoSize",
        rva: RVA_UCANVASPANELSLOT_SET_AUTO_SIZE,
        expected: &[
            0x48, 0x8B, 0xC4, 0x41, 0x57, 0x48, 0x83, 0xEC, 0x50, 0x4C, 0x8B, 0x79, 0x68, 0x88,
            0x51, 0x60,
        ],
    },
    HelperSignatureSpec {
        name: "UCanvasPanelSlot::SetZOrder",
        rva: RVA_UCANVASPANELSLOT_SET_ZORDER,
        expected: &[0x48, 0x83, 0xEC, 0x48, 0x89, 0x51, 0x64],
    },
    HelperSignatureSpec {
        name: "UOverlaySlot::SetHorizontalAlignment",
        rva: RVA_UOVERLAYSLOT_SET_HALIGN,
        expected: &[0x48, 0x8B, 0x41, 0x38, 0x88, 0x51, 0x50],
    },
    HelperSignatureSpec {
        name: "UOverlaySlot::SetVerticalAlignment",
        rva: RVA_UOVERLAYSLOT_SET_VALIGN,
        expected: &[0x48, 0x8B, 0x41, 0x38, 0x88, 0x51, 0x51],
    },
    HelperSignatureSpec {
        name: "UOverlaySlot::SetPadding",
        rva: RVA_UOVERLAYSLOT_SET_PADDING,
        expected: &[
            0x48, 0x83, 0xEC, 0x58, 0x0F, 0x10, 0x02, 0x0F, 0x11, 0x41, 0x40,
        ],
    },
    HelperSignatureSpec {
        name: "UHorizontalBoxSlot::SetHorizontalAlignment",
        rva: RVA_UHBOXSLOT_SET_HALIGN,
        expected: &[0x48, 0x8B, 0x41, 0x38, 0x88, 0x51, 0x58],
    },
    HelperSignatureSpec {
        name: "UHorizontalBoxSlot::SetVerticalAlignment",
        rva: RVA_UHBOXSLOT_SET_VALIGN,
        expected: &[0x48, 0x8B, 0x41, 0x38, 0x88, 0x51, 0x59],
    },
    HelperSignatureSpec {
        name: "UHorizontalBoxSlot::SetPadding",
        rva: RVA_UHBOXSLOT_SET_PADDING,
        expected: &[
            0x48, 0x83, 0xEC, 0x58, 0x0F, 0x10, 0x02, 0x0F, 0x11, 0x41, 0x40,
        ],
    },
    HelperSignatureSpec {
        name: "UDH_GameplayStatics::PlayUISound",
        rva: RVA_DH_PLAY_UI_SOUND,
        expected: &[
            0x40, 0x55, 0x56, 0x57, 0x48, 0x8B, 0xEC, 0x48, 0x83, 0xEC, 0x60,
        ],
    },
    HelperSignatureSpec {
        name: "UButton::SetStyle",
        rva: RVA_UBUTTON_SET_STYLE,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x08, 0x57, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0xD9, 0x48,
            0x81, 0xC1,
        ],
    },
    HelperSignatureSpec {
        name: "UButton::SetColorAndOpacity",
        rva: RVA_UBUTTON_SET_COLOR_AND_OPACITY,
        expected: &[
            0x48, 0x83, 0xEC, 0x58, 0x0F, 0x10, 0x02, 0x0F, 0x11, 0x81, 0xA0, 0x03, 0x00, 0x00,
        ],
    },
    HelperSignatureSpec {
        name: "UTextBlock::SetFont",
        rva: RVA_UTEXTBLOCK_SET_FONT,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x08, 0x48, 0x89, 0x74, 0x24, 0x10, 0x57, 0x48, 0x81, 0xEC,
            0x90, 0x00, 0x00, 0x00,
        ],
    },
    HelperSignatureSpec {
        name: "UWidgetTree::GetPrivateStaticClass",
        rva: RVA_UWIDGETTREE_STATIC_CLASS,
        expected: &[0x4C, 0x8B, 0xDC, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UWidgetTree::GetAllWidgets",
        rva: RVA_UWIDGETTREE_GET_ALL_WIDGETS,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x18, 0x48, 0x89, 0x74, 0x24, 0x20, 0x57, 0x48, 0x83, 0xEC,
            0x30,
        ],
    },
    HelperSignatureSpec {
        name: "UUserWidget::GetPrivateStaticClass",
        rva: RVA_UUSERWIDGET_STATIC_CLASS,
        expected: &[0x4C, 0x8B, 0xDC, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UDH_TextBlockWidget::GetPrivateStaticClass",
        rva: RVA_DH_TEXTBLOCKWIDGET_STATIC_CLASS,
        expected: &[0x4C, 0x8B, 0xDC, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UFont::GetPrivateStaticClass",
        rva: RVA_UFONT_STATIC_CLASS,
        expected: &[0x4C, 0x8B, 0xDC, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "StaticLoadObject",
        rva: RVA_STATIC_LOAD_OBJECT,
        expected: &[
            0x40, 0x55, 0x53, 0x56, 0x57, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, 0x48,
            0x8D, 0xAC,
        ],
    },
    HelperSignatureSpec {
        name: "UTexture2D::CreateTransient",
        rva: RVA_UTEXTURE2D_CREATE_TRANSIENT,
        expected: &[
            0x4C, 0x8B, 0xDC, 0x49, 0x89, 0x5B, 0x20, 0x55, 0x56, 0x41, 0x54, 0x41, 0x56, 0x41,
            0x57, 0x48,
        ],
    },
    HelperSignatureSpec {
        name: "UTexture2D::UpdateResource",
        rva: RVA_UTEXTURE2D_UPDATE_RESOURCE,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x45, 0x33, 0xC0, 0x33, 0xD2, 0x48, 0x8B,
        ],
    },
    HelperSignatureSpec {
        name: "FBulkDataBase::Lock",
        rva: RVA_FBULKDATA_LOCK,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x10, 0x48, 0x89, 0x74, 0x24, 0x18, 0x57, 0x48, 0x83, 0xEC,
            0x30,
        ],
    },
    HelperSignatureSpec {
        name: "FBulkDataBase::Unlock",
        rva: RVA_FBULKDATA_UNLOCK,
        expected: &[
            0x8B, 0x41, 0x20, 0x48, 0x8B, 0xD1, 0xC1, 0xE8, 0x03, 0xC6, 0x41, 0x24, 0x00, 0xA8,
            0x01,
        ],
    },
];
