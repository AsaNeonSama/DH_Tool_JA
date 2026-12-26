use std::ffi::c_void;

use crate::consts::grimoire::{
    DH_PRIMARY_FONT_ASSET_PATH, DH_SECONDARY_FONT_ASSET_PATH, GRIMOIRE_HELPER_SIGNATURES,
    MAX_FONT_SEARCH_WIDGETS, MAX_HOST_PANEL_WALK_DEPTH, OFFSET_BUTTON_STYLE_HOVERED_SOUND,
    OFFSET_BUTTON_STYLE_PRESSED_SOUND, OFFSET_DH_TEXTBLOCK_WIDGET_LABEL,
    OFFSET_GRIMOIRE_PAGE_CLOSE_BUTTON, OFFSET_GRIMOIRE_PAGE_OPEN_SOUND,
    OFFSET_GRIMOIRE_SPELLS_PAGE_DRAG_END_SOUND, OFFSET_PLATFORM_DATA_MIPS_DATA,
    OFFSET_PLATFORM_DATA_MIPS_NUM, OFFSET_TEXTURE_MIP_BULK_DATA, OFFSET_TOTEM_SPELL_IS_DEFAULT,
    OFFSET_TOTEM_SPELL_IS_RELEASED, OFFSET_UBUTTON_WIDGET_STYLE, OFFSET_UCLASS_CDO,
    OFFSET_UOBJECT_CLASS_PRIVATE, OFFSET_UOBJECT_OUTER_PRIVATE, OFFSET_UPANELSLOT_PARENT,
    OFFSET_USTRUCT_CHAIN_ARRAY, OFFSET_USTRUCT_CHAIN_DEPTH, OFFSET_UTEXTBLOCK_FONT,
    OFFSET_UTEXTBLOCK_FONT_SIZE, OFFSET_UTEXTBLOCK_MIN_DESIRED_WIDTH,
    OFFSET_UTEXTBLOCK_SHADOW_COLOR, OFFSET_UTEXTBLOCK_SHADOW_OFFSET, OFFSET_UTEXTURE2D_ADDRESS_X,
    OFFSET_UTEXTURE2D_ADDRESS_Y, OFFSET_UTEXTURE2D_PLATFORM_DATA, OFFSET_UTEXTURE_FILTER,
    OFFSET_UTEXTURE_LOD_GROUP, OFFSET_UTEXTURE_SRGB_FLAGS, OFFSET_UTEXTURE_STREAMING_FLAGS,
    OFFSET_UUSERWIDGET_WIDGET_TREE, OFFSET_UWIDGETTREE_ROOT_WIDGET, OFFSET_UWIDGET_SLOT,
    PAGER_ARROW_DISABLED_TINT_RGBA, PAGER_ARROW_DRAW_SIZE, PAGER_ARROW_HOVERED_TINT_RGBA,
    PAGER_ARROW_NORMAL_TINT_RGBA, PAGER_ARROW_PRESSED_TINT_RGBA, PAGER_BOTTOM_OFFSET,
    PAGER_BUTTON_MIN_WIDTH, PAGER_BUTTON_NEUTRAL_BG_RGBA, PAGER_CANVAS_Z_ORDER,
    PAGER_CONTENT_DISABLED_RGBA, PAGER_CONTENT_ENABLED_RGBA, PAGER_FONT_LETTER_SPACING,
    PAGER_FONT_OUTLINE_SIZE, PAGER_FONT_SIZE, PAGER_ICON_BOTTOM_PADDING, PAGER_NEXT_LABEL,
    PAGER_PAGE_NUM_BOTTOM_PADDING, PAGER_PAGE_NUM_INNER_PADDING, PAGER_PAGE_NUM_MIN_WIDTH,
    PAGER_PAGE_NUM_OUTER_PADDING, PAGER_PAGE_NUM_TOP_PADDING, PAGER_PREV_LABEL,
    PAGER_SLASH_DRAW_SIZE, PAGER_SLASH_FONT_SIZE, PAGER_SLASH_SIDE_PADDING, PAGER_SLASH_TEXT,
    PAGER_TEXT_OUTLINE_RGBA, PAGER_TEXT_RGBA, PAGER_TEXT_SHADOW_OFFSET, PAGER_TEXT_SHADOW_RGBA,
    RVA_DH_PLAY_UI_SOUND, RVA_DH_TEXTBLOCKWIDGET_STATIC_CLASS, RVA_FBULKDATA_LOCK,
    RVA_FBULKDATA_UNLOCK, RVA_FMEMORY_FREE, RVA_FMEMORY_MALLOC, RVA_FSTATIC_CONSTRUCT_PARAMS_CTOR,
    RVA_FTEXT_FROM_STRING_COPY, RVA_STATIC_CONSTRUCT_OBJECT_INTERNAL, RVA_STATIC_LOAD_OBJECT,
    RVA_UBUTTON_SET_BACKGROUND_COLOR, RVA_UBUTTON_SET_COLOR_AND_OPACITY, RVA_UBUTTON_SET_STYLE,
    RVA_UBUTTON_STATIC_CLASS, RVA_UCANVASPANELSLOT_SET_ALIGNMENT, RVA_UCANVASPANELSLOT_SET_ANCHORS,
    RVA_UCANVASPANELSLOT_SET_AUTO_SIZE, RVA_UCANVASPANELSLOT_SET_POSITION,
    RVA_UCANVASPANELSLOT_SET_ZORDER, RVA_UCANVASPANEL_ADD_CHILD, RVA_UCANVASPANEL_STATIC_CLASS,
    RVA_UCONTENTWIDGET_SET_CONTENT, RVA_UFONT_STATIC_CLASS, RVA_UHBOXSLOT_SET_HALIGN,
    RVA_UHBOXSLOT_SET_PADDING, RVA_UHBOXSLOT_SET_VALIGN, RVA_UHORIZONTALBOX_ADD_CHILD,
    RVA_UHORIZONTALBOX_STATIC_CLASS, RVA_UOVERLAYSLOT_SET_HALIGN, RVA_UOVERLAYSLOT_SET_PADDING,
    RVA_UOVERLAYSLOT_SET_VALIGN, RVA_UOVERLAY_ADD_CHILD, RVA_UOVERLAY_STATIC_CLASS,
    RVA_UTEXTBLOCK_SET_COLOR_AND_OPACITY, RVA_UTEXTBLOCK_SET_FONT,
    RVA_UTEXTBLOCK_SET_JUSTIFICATION, RVA_UTEXTBLOCK_SET_TEXT, RVA_UTEXTBLOCK_STATIC_CLASS,
    RVA_UTEXTURE2D_CREATE_TRANSIENT, RVA_UTEXTURE2D_UPDATE_RESOURCE, RVA_UUSERWIDGET_STATIC_CLASS,
    RVA_UWIDGETTREE_GET_ALL_WIDGETS, RVA_UWIDGETTREE_STATIC_CLASS, RVA_UWIDGET_IS_VISIBLE,
    RVA_UWIDGET_SET_IS_ENABLED, RVA_UWIDGET_SET_VISIBILITY, UE_BULKDATA_LOCK_READ_WRITE,
    UE_HALIGN_CENTER, UE_HALIGN_FILL, UE_PF_B8G8R8A8, UE_PTR_ARRAY_ALIGNMENT, UE_RF_TRANSACTIONAL,
    UE_SLATE_BRUSH_DRAW_IMAGE, UE_SLATE_BRUSH_DRAW_NONE, UE_SLATE_BRUSH_FLAG_HAS_UOBJECT,
    UE_SLATE_BRUSH_IMAGE_FULL_COLOR, UE_TEXTURE_ADDRESS_CLAMP, UE_TEXTURE_FILTER_BILINEAR,
    UE_TEXTURE_GROUP_UI, UE_TEXTURE_NON_STREAMING_FLAGS, UE_TEXTURE_SRGB_BIT,
    UE_TEXT_JUSTIFY_CENTER, UE_VALIGN_BOTTOM, UE_VISIBILITY_COLLAPSED,
    UE_VISIBILITY_HIT_TEST_INVISIBLE, UE_VISIBILITY_SELF_HIT_TEST_INVISIBLE, UE_VISIBILITY_VISIBLE,
};
use crate::grimoire::artwork::{generate_weathered_arrow_bgra, generate_weathered_slash_bgra};
use crate::grimoire::pagination::{format_page_parts, pack_fvector2d};
use crate::logger::log_line;
use crate::patcher::verify_image_signature;
use crate::spells::is_plausible_user_addr;
use crate::structs::grimoire::{
    BgraImage, PagerBarWidgets, PagerButtonTheme, PagerHostKind, WeatheredArrowKind,
};
use crate::structs::ue4::{
    UeAnchors, UeBox2D, UeButtonStyle, UeConstructObjectParams, UeFString, UeFText,
    UeFontOutlineSettings, UeLinearColor, UeMargin, UeSlateBrush, UeSlateColor, UeSlateFontInfo,
    UeSlateSound, UeTArrayUsize,
};

/// Returns `true` when `addr` is a plausible, 8-byte-aligned canonical user-mode pointer.
#[must_use]
pub(crate) const fn is_plausible_aligned_ptr(addr: usize) -> bool {
    is_plausible_user_addr(addr) && (addr & (std::mem::align_of::<usize>() - 1)) == 0
}

/// Verifies every UE4 / UMG helper function signature required by Grimoire pagination.
#[must_use]
pub(crate) fn verify_grimoire_helpers(module_base: usize, image_size: usize) -> bool {
    for spec in GRIMOIRE_HELPER_SIGNATURES {
        if !verify_image_signature(module_base, image_size, spec.rva, spec.expected) {
            log_line(&format!(
                "grimoire helper signature mismatch for '{}' (0x{:X}); disabling pagination",
                spec.name, spec.rva
            ));
            return false;
        }
    }
    true
}

/// Allocates a UE4-owned `TArray<UClass*>` populated with `spells` via `FMemory::Malloc`.
///
/// The returned buffer MUST eventually be freed by UE4 (e.g. `UDH_SpellListWidget::PopulateSpells`
/// tail-calls `FMemory::Free` on its by-value `TArray` parameter).
pub(crate) fn alloc_ue_spell_tarray(module_base: usize, spells: &[usize]) -> Option<UeTArrayUsize> {
    let count_i32: i32 = i32::try_from(spells.len()).ok()?;
    if spells.is_empty() {
        return Some(UeTArrayUsize {
            data: 0,
            num: 0,
            max: 0,
        });
    }
    let byte_len: usize = spells.len().checked_mul(std::mem::size_of::<usize>())?;
    let malloc_addr: usize = module_base + RVA_FMEMORY_MALLOC;
    // SAFETY: `malloc_addr` is signature-verified `FMemory::Malloc(SIZE_T, uint32)`.
    let malloc_fn: extern "system" fn(usize, u32) -> *mut c_void =
        unsafe { std::mem::transmute(malloc_addr) };
    let buf: *mut c_void = malloc_fn(byte_len, UE_PTR_ARRAY_ALIGNMENT);
    let buf_addr: usize = buf as usize;
    if !is_plausible_aligned_ptr(buf_addr) {
        return None;
    }

    // SAFETY: `buf` is a freshly allocated UE4 heap buffer of `spells.len()` `usize` elements.
    unsafe {
        std::ptr::copy_nonoverlapping(spells.as_ptr(), buf.cast::<usize>(), spells.len());
    }
    Some(UeTArrayUsize {
        data: buf_addr,
        num: count_i32,
        max: count_i32,
    })
}

/// Releases a UE4-allocated pointer buffer via `FMemory::Free`.
pub(crate) fn free_ue_ptr(module_base: usize, ptr: usize) {
    if ptr == 0 {
        return;
    }
    let free_addr: usize = module_base + RVA_FMEMORY_FREE;
    // SAFETY: `free_addr` is signature-verified `FMemory::Free(void*)`.
    let free_fn: extern "system" fn(*mut c_void) = unsafe { std::mem::transmute(free_addr) };
    free_fn(ptr as *mut c_void);
}

/// Returns `true` when `spell_class` (`UClass*` of `UDH_TotemSpell`) passes the same
/// availability check (`bDefault || bReleased`) that `UDH_SpellListWidget::PopulateSpells` uses.
#[must_use]
pub(crate) fn is_spell_class_available(spell_class: usize) -> bool {
    if !is_plausible_aligned_ptr(spell_class) {
        return false;
    }
    // SAFETY: `spell_class` is a valid aligned `UClass*` from `PopulateSpells`; `+0x118` is `ClassDefaultObject`.
    let cdo: usize = unsafe { *((spell_class + OFFSET_UCLASS_CDO) as *const usize) };
    if cdo == 0 {
        // CDO not materialized yet; allow vanilla `PopulateSpells` to instantiate it on demand.
        return true;
    }
    if !is_plausible_aligned_ptr(cdo) {
        return false;
    }
    // SAFETY: `cdo` is a live `UDH_TotemSpell` default object; `+0x120`/`+0x121` are `bDefault`/`bReleased`.
    let is_default: u8 = unsafe { *((cdo + OFFSET_TOTEM_SPELL_IS_DEFAULT) as *const u8) };
    // SAFETY: Same live `UDH_TotemSpell` default object.
    let is_released: u8 = unsafe { *((cdo + OFFSET_TOTEM_SPELL_IS_RELEASED) as *const u8) };
    is_default != 0 || is_released != 0
}

/// Checks `UStruct::IsChildOf(target_class)` using UE 4.26's `FStructBaseChain` table.
#[must_use]
pub(crate) fn is_uclass_child_of(obj_class: usize, target_class: usize) -> bool {
    if !is_plausible_aligned_ptr(obj_class) || !is_plausible_aligned_ptr(target_class) {
        return false;
    }
    // SAFETY: `target_class` and `obj_class` are live `UClass*` (`UStruct` subclasses);
    // `+0x38` is `FStructBaseChain::NumStructBasesInChainMinusOne`.
    let target_depth: i32 = unsafe { *((target_class + OFFSET_USTRUCT_CHAIN_DEPTH) as *const i32) };
    // SAFETY: Same `UStruct` chain depth field on `obj_class`.
    let obj_depth: i32 = unsafe { *((obj_class + OFFSET_USTRUCT_CHAIN_DEPTH) as *const i32) };
    let Ok(target_idx): Result<usize, std::num::TryFromIntError> = usize::try_from(target_depth)
    else {
        return false;
    };
    if target_depth > obj_depth {
        return false;
    }
    // SAFETY: `+0x30` is `FStructBaseChain::StructBaseChainArray` (`FStructBaseChain**`).
    let chain_arr: usize = unsafe { *((obj_class + OFFSET_USTRUCT_CHAIN_ARRAY) as *const usize) };
    if !is_plausible_aligned_ptr(chain_arr) {
        return false;
    }
    let Some(entry_off): Option<usize> = target_idx.checked_mul(std::mem::size_of::<usize>())
    else {
        return false;
    };
    let Some(entry_addr): Option<usize> = chain_arr.checked_add(entry_off) else {
        return false;
    };
    if !is_plausible_aligned_ptr(entry_addr) {
        return false;
    }
    // SAFETY: `target_idx <= obj_depth`, so `chain_arr[target_idx]` is in-bounds.
    let chain_entry: usize = unsafe { *(entry_addr as *const usize) };
    chain_entry == target_class + OFFSET_USTRUCT_CHAIN_ARRAY
}

/// Checks `UObjectBaseUtility::IsA(target_class)` using UE 4.26's `FStructBaseChain` table.
#[must_use]
pub(crate) fn is_uobject_a(obj: usize, target_class: usize) -> bool {
    if !is_plausible_aligned_ptr(obj) || !is_plausible_aligned_ptr(target_class) {
        return false;
    }
    // SAFETY: `obj` is a plausible aligned `UObject*`; `+0x10` is `UObject::ClassPrivate`.
    let obj_class: usize = unsafe { *((obj + OFFSET_UOBJECT_CLASS_PRIVATE) as *const usize) };
    is_uclass_child_of(obj_class, target_class)
}

/// Calls a zero-argument UE4 `GetPrivateStaticClass()` helper and validates the returned `UClass*`.
pub(crate) fn query_static_class(module_base: usize, rva: usize) -> Option<usize> {
    let fn_addr: usize = module_base + rva;
    // SAFETY: `rva` is a signature-verified `GetPrivateStaticClass()` function.
    let static_class_fn: extern "system" fn() -> usize = unsafe { std::mem::transmute(fn_addr) };
    let cls: usize = static_class_fn();
    is_plausible_aligned_ptr(cls).then_some(cls)
}

/// Constructs a new UE4 widget instance of `class_ptr` owned by `outer_ptr`.
fn construct_widget(module_base: usize, class_ptr: usize, outer_ptr: usize) -> Option<usize> {
    let mut params: UeConstructObjectParams = UeConstructObjectParams {
        class: 0,
        outer: 0,
        name: 0,
        set_flags: 0,
        internal_set_flags: 0,
        flags_pad: [0u8; 8],
        template: 0,
        instance_graph: 0,
        external_package: 0,
    };

    let ctor_addr: usize = module_base + RVA_FSTATIC_CONSTRUCT_PARAMS_CTOR;
    // SAFETY: `ctor_addr` is signature-verified `FStaticConstructObjectParameters::ctor(this, UClass*)`.
    let ctor_fn: extern "system" fn(
        *mut UeConstructObjectParams,
        usize,
    ) -> *mut UeConstructObjectParams = unsafe { std::mem::transmute(ctor_addr) };
    ctor_fn(&raw mut params, class_ptr);

    params.outer = outer_ptr;
    params.set_flags = UE_RF_TRANSACTIONAL;

    let construct_addr: usize = module_base + RVA_STATIC_CONSTRUCT_OBJECT_INTERNAL;
    // SAFETY: `construct_addr` is signature-verified `StaticConstructObject_Internal`.
    let construct_fn: extern "system" fn(*const UeConstructObjectParams) -> usize =
        unsafe { std::mem::transmute(construct_addr) };
    let obj: usize = construct_fn(&raw const params);
    is_plausible_aligned_ptr(obj).then_some(obj)
}

/// Builds a `UeLinearColor` from an `[R, G, B, A]` constant array.
const fn linear_color(rgba: [f32; 4]) -> UeLinearColor {
    UeLinearColor {
        r: rgba[0],
        g: rgba[1],
        b: rgba[2],
        a: rgba[3],
    }
}

/// Builds a refcount-free `UseColor_Specified` `UeSlateColor` from an `[R, G, B, A]` array.
const fn slate_color(rgba: [f32; 4]) -> UeSlateColor {
    UeSlateColor {
        specified_color: linear_color(rgba),
        color_use_rule: 0,
        pad: [0u8; 7],
        color_table_ptr: 0,
        color_table_ref_controller: 0,
    }
}

/// Builds an `FSlateBrush` bound to `resource_object` (`UTexture2D*`) with `tint_rgba` and `draw_size`.
const fn image_slate_brush(
    resource_object: usize,
    draw_size: [f32; 2],
    tint_rgba: [f32; 4],
) -> UeSlateBrush {
    UeSlateBrush {
        vtable: 0,
        image_size: draw_size,
        margin: UeMargin {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
        },
        tint_color: slate_color(tint_rgba),
        resource_object,
        resource_name: 0,
        uv_region: UeBox2D {
            min: [0.0, 0.0],
            max: [0.0, 0.0],
            is_valid: 0,
            pad: [0u8; 3],
        },
        draw_as: UE_SLATE_BRUSH_DRAW_IMAGE,
        tiling: 0,
        mirroring: 0,
        image_type: UE_SLATE_BRUSH_IMAGE_FULL_COLOR,
        resource_proxy_ptr: 0,
        resource_proxy_ref_controller: 0,
        flags: UE_SLATE_BRUSH_FLAG_HAS_UOBJECT,
        flags_pad: [0u8; 7],
    }
}

/// Builds a fully invisible `NoDrawType` `FSlateBrush` so fallback buttons never draw a box.
const fn no_draw_slate_brush() -> UeSlateBrush {
    UeSlateBrush {
        vtable: 0,
        image_size: [0.0, 0.0],
        margin: UeMargin {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
        },
        tint_color: slate_color([0.0, 0.0, 0.0, 0.0]),
        resource_object: 0,
        resource_name: 0,
        uv_region: UeBox2D {
            min: [0.0, 0.0],
            max: [0.0, 0.0],
            is_valid: 0,
            pad: [0u8; 3],
        },
        draw_as: UE_SLATE_BRUSH_DRAW_NONE,
        tiling: 0,
        mirroring: 0,
        image_type: 0,
        resource_proxy_ptr: 0,
        resource_proxy_ref_controller: 0,
        flags: 0,
        flags_pad: [0u8; 7],
    }
}

/// Uploads a procedural straight-alpha BGRA8 [`BgraImage`] into a transient UE4 `UTexture2D`.
fn create_transient_bgra_texture(module_base: usize, image: &BgraImage) -> Option<usize> {
    let expected_bytes: usize = usize::from(image.width) * usize::from(image.height) * 4;
    if expected_bytes == 0 || image.pixels_bgra.len() != expected_bytes {
        return None;
    }

    let create_addr: usize = module_base + RVA_UTEXTURE2D_CREATE_TRANSIENT;
    // SAFETY: `create_addr` is signature-verified `UTexture2D::CreateTransient(int32, int32, EPixelFormat, FName)`.
    let create_fn: extern "system" fn(i32, i32, u8, u64) -> usize =
        unsafe { std::mem::transmute(create_addr) };
    let tex: usize = create_fn(
        i32::from(image.width),
        i32::from(image.height),
        UE_PF_B8G8R8A8,
        0,
    );
    if !is_plausible_aligned_ptr(tex) {
        return None;
    }

    // SAFETY: `tex` is a freshly constructed transient `UTexture2D*`; `+0xF0` is `PlatformData`.
    let platform_data: usize =
        unsafe { *((tex + OFFSET_UTEXTURE2D_PLATFORM_DATA) as *const usize) };
    if !is_plausible_aligned_ptr(platform_data) {
        return None;
    }
    // SAFETY: `platform_data` is live `FTexturePlatformData*`; `+0x18`/`+0x20` are `Mips.Data`/`Mips.Num`.
    let mips_num: i32 = unsafe { *((platform_data + OFFSET_PLATFORM_DATA_MIPS_NUM) as *const i32) };
    if mips_num <= 0 {
        return None;
    }
    // SAFETY: Same live `FTexturePlatformData*`.
    let mips_data: usize =
        unsafe { *((platform_data + OFFSET_PLATFORM_DATA_MIPS_DATA) as *const usize) };
    if !is_plausible_aligned_ptr(mips_data) {
        return None;
    }
    // SAFETY: `mips_num >= 1`, so `Mips[0]` is in-bounds (`TIndirectArray<FTexture2DMipMap>`).
    let mip0: usize = unsafe { *(mips_data as *const usize) };
    if !is_plausible_aligned_ptr(mip0) {
        return None;
    }

    let bulk_data_ptr: usize = mip0 + OFFSET_TEXTURE_MIP_BULK_DATA;
    let lock_addr: usize = module_base + RVA_FBULKDATA_LOCK;
    let unlock_addr: usize = module_base + RVA_FBULKDATA_UNLOCK;
    // SAFETY: `lock_addr` is signature-verified `FBulkDataBase::Lock(uint32)`.
    let lock_fn: extern "system" fn(usize, u32) -> *mut u8 =
        unsafe { std::mem::transmute(lock_addr) };
    // SAFETY: `unlock_addr` is signature-verified `FBulkDataBase::Unlock()`.
    let unlock_fn: extern "system" fn(usize) = unsafe { std::mem::transmute(unlock_addr) };

    let dst_ptr: *mut u8 = lock_fn(bulk_data_ptr, UE_BULKDATA_LOCK_READ_WRITE);
    if !is_plausible_user_addr(dst_ptr as usize) {
        unlock_fn(bulk_data_ptr);
        return None;
    }

    // SAFETY: `CreateTransient` pre-allocated `width * height * 4` bytes for `PF_B8G8R8A8` `Mip[0]`.
    unsafe {
        std::ptr::copy_nonoverlapping(image.pixels_bgra.as_ptr(), dst_ptr, expected_bytes);
    }
    unlock_fn(bulk_data_ptr);

    // Configure crisp UI texture sampler/streaming metadata before GPU upload.
    // SAFETY: `tex` is a live `UTexture2D*` whose member offsets (`+0x54`, `+0x7D`, `+0x7F`,
    // `+0x85`, `+0xE1`, `+0xE2`) were verified against `UTexture2D::UTexture2D` and `UImage::SetBrushFromTexture`.
    unsafe {
        let stream_flags: *mut u8 = (tex + OFFSET_UTEXTURE_STREAMING_FLAGS) as *mut u8;
        *stream_flags |= UE_TEXTURE_NON_STREAMING_FLAGS;
        *((tex + OFFSET_UTEXTURE_FILTER) as *mut u8) = UE_TEXTURE_FILTER_BILINEAR;
        *((tex + OFFSET_UTEXTURE_LOD_GROUP) as *mut u8) = UE_TEXTURE_GROUP_UI;
        let srgb_flags: *mut u8 = (tex + OFFSET_UTEXTURE_SRGB_FLAGS) as *mut u8;
        *srgb_flags |= UE_TEXTURE_SRGB_BIT;
        *((tex + OFFSET_UTEXTURE2D_ADDRESS_X) as *mut u8) = UE_TEXTURE_ADDRESS_CLAMP;
        *((tex + OFFSET_UTEXTURE2D_ADDRESS_Y) as *mut u8) = UE_TEXTURE_ADDRESS_CLAMP;
    }

    let update_addr: usize = module_base + RVA_UTEXTURE2D_UPDATE_RESOURCE;
    // SAFETY: `update_addr` is signature-verified `UTexture2D::UpdateResource()`.
    let update_fn: extern "system" fn(usize) = unsafe { std::mem::transmute(update_addr) };
    update_fn(tex);
    Some(tex)
}

/// Loads a Dread Hunger `UFont*` asset by Unreal object path via `StaticLoadObject`.
fn load_game_font_asset(module_base: usize, font_cls: usize, asset_path: &str) -> Option<usize> {
    let mut wide: Vec<u16> = asset_path.encode_utf16().collect();
    wide.push(0);
    let load_addr: usize = module_base + RVA_STATIC_LOAD_OBJECT;
    // SAFETY: `load_addr` is signature-verified 8-arg `StaticLoadObject` (`0x13F4CC0`).
    let load_fn: extern "system" fn(
        usize,
        usize,
        *const u16,
        *const u16,
        u32,
        usize,
        u8,
        usize,
    ) -> usize = unsafe { std::mem::transmute(load_addr) };
    let obj: usize = load_fn(font_cls, 0, wide.as_ptr(), std::ptr::null(), 0, 0, 1, 0);
    (is_plausible_aligned_ptr(obj) && is_uobject_a(obj, font_cls)).then_some(obj)
}

/// Builds a refcount-safe `UeSlateFontInfo` cloned from a game `UFont*` and weathered styling defaults.
fn build_weathered_font_info(
    font_object: usize,
    font_material: usize,
    typeface_font_name: u64,
    font_fallback: u8,
) -> UeSlateFontInfo {
    UeSlateFontInfo {
        font_object,
        font_material,
        outline_settings: UeFontOutlineSettings {
            outline_size: PAGER_FONT_OUTLINE_SIZE,
            separate_fill_alpha: 0,
            apply_outline_to_drop_shadows: 0,
            pad: [0u8; 2],
            outline_material: 0,
            outline_color: linear_color(PAGER_TEXT_OUTLINE_RGBA),
        },
        composite_font_ptr: 0,
        composite_font_ref_controller: 0,
        typeface_font_name,
        size: PAGER_FONT_SIZE,
        letter_spacing: PAGER_FONT_LETTER_SPACING,
        font_fallback,
        pad: [0u8; 7],
    }
}

/// Extracts a valid `UeSlateFontInfo` from a live `UTextBlock*` when its `FontObject` is a `UFont*`.
fn clone_font_from_text_block(text_block: usize, font_cls: usize) -> Option<UeSlateFontInfo> {
    if !is_plausible_aligned_ptr(text_block) {
        return None;
    }
    // SAFETY: `text_block` is a live `UTextBlock*`; `+0x188` is verified `FSlateFontInfo Font`.
    let src: UeSlateFontInfo =
        unsafe { *((text_block + OFFSET_UTEXTBLOCK_FONT) as *const UeSlateFontInfo) };
    if !is_plausible_aligned_ptr(src.font_object) || !is_uobject_a(src.font_object, font_cls) {
        return None;
    }
    let material: usize = if is_plausible_aligned_ptr(src.font_material) {
        src.font_material
    } else {
        0
    };
    Some(build_weathered_font_info(
        src.font_object,
        material,
        src.typeface_font_name,
        src.font_fallback,
    ))
}

/// Scans a single `UWidgetTree*` (and up to `sub_depth` nested `UUserWidget` trees) for a live
/// `UTextBlock` or `UDH_TextBlockWidget::Label` carrying Dread Hunger's in-game Grimoire font.
fn find_font_in_widget_tree(
    module_base: usize,
    widget_tree: usize,
    text_cls: usize,
    dh_text_cls: usize,
    user_widget_cls: usize,
    font_cls: usize,
    sub_depth: u8,
) -> Option<UeSlateFontInfo> {
    if !is_plausible_aligned_ptr(widget_tree) {
        return None;
    }
    let mut widgets: UeTArrayUsize = UeTArrayUsize {
        data: 0,
        num: 0,
        max: 0,
    };
    let get_all_addr: usize = module_base + RVA_UWIDGETTREE_GET_ALL_WIDGETS;
    // SAFETY: `get_all_addr` is signature-verified `UWidgetTree::GetAllWidgets(TArray<UWidget*>&)`.
    let get_all_fn: extern "system" fn(usize, *mut UeTArrayUsize) =
        unsafe { std::mem::transmute(get_all_addr) };
    get_all_fn(widget_tree, &raw mut widgets);

    let count: usize = usize::try_from(widgets.num)
        .unwrap_or(0)
        .min(MAX_FONT_SEARCH_WIDGETS);
    let mut found: Option<UeSlateFontInfo> = None;

    if count > 0 && is_plausible_aligned_ptr(widgets.data) {
        // SAFETY: `widgets.data` is a UE4-allocated array of `widgets.num` aligned `UWidget*` entries.
        let slice: &[usize] =
            unsafe { std::slice::from_raw_parts(widgets.data as *const usize, count) };

        for &widget in slice {
            if !is_plausible_aligned_ptr(widget) {
                continue;
            }
            if is_uobject_a(widget, text_cls) {
                if let Some(info) = clone_font_from_text_block(widget, font_cls) {
                    found = Some(info);
                    break;
                }
            }
            if is_uobject_a(widget, dh_text_cls) {
                // SAFETY: `widget` is verified `UDH_TextBlockWidget*`; `+0x300` is `UTextBlock* Label`.
                let label: usize =
                    unsafe { *((widget + OFFSET_DH_TEXTBLOCK_WIDGET_LABEL) as *const usize) };
                if is_uobject_a(label, text_cls) {
                    if let Some(info) = clone_font_from_text_block(label, font_cls) {
                        found = Some(info);
                        break;
                    }
                }
            }
            if sub_depth > 0 && is_uobject_a(widget, user_widget_cls) {
                // SAFETY: `widget` is verified `UUserWidget*`; `+0x1D8` is `UWidgetTree* WidgetTree`.
                let child_tree: usize =
                    unsafe { *((widget + OFFSET_UUSERWIDGET_WIDGET_TREE) as *const usize) };
                if child_tree != widget_tree {
                    if let Some(info) = find_font_in_widget_tree(
                        module_base,
                        child_tree,
                        text_cls,
                        dh_text_cls,
                        user_widget_cls,
                        font_cls,
                        sub_depth - 1,
                    ) {
                        found = Some(info);
                        break;
                    }
                }
            }
        }
    }

    free_ue_ptr(module_base, widgets.data);
    found
}

/// Resolves Dread Hunger's in-game Grimoire font by inspecting `spells_page` and its parent
/// `WBP_Grimoire` widget tree first, falling back to `StaticLoadObject` on `Otto_Font` / `ESCOPO_Font`.
fn resolve_grimoire_font_info(
    module_base: usize,
    spells_page: usize,
    text_cls: usize,
) -> Option<UeSlateFontInfo> {
    let font_cls: usize = query_static_class(module_base, RVA_UFONT_STATIC_CLASS)?;
    let tree_cls: usize = query_static_class(module_base, RVA_UWIDGETTREE_STATIC_CLASS)?;
    let user_widget_cls: usize = query_static_class(module_base, RVA_UUSERWIDGET_STATIC_CLASS)?;
    let dh_text_cls: usize = query_static_class(module_base, RVA_DH_TEXTBLOCKWIDGET_STATIC_CLASS)?;

    // 1. Inspect `WBP_GrimoireSpellsPage`'s own `WidgetTree`.
    // SAFETY: `spells_page` is a live `UUserWidget*`; `+0x1D8` is `WidgetTree`.
    let page_tree: usize =
        unsafe { *((spells_page + OFFSET_UUSERWIDGET_WIDGET_TREE) as *const usize) };
    if is_uobject_a(page_tree, tree_cls) {
        if let Some(info) = find_font_in_widget_tree(
            module_base,
            page_tree,
            text_cls,
            dh_text_cls,
            user_widget_cls,
            font_cls,
            1,
        ) {
            return Some(info);
        }
    }

    // 2. Inspect enclosing `WBP_Grimoire`'s `WidgetTree` (`spells_page->OuterPrivate`).
    // SAFETY: `spells_page` is a live `UObject*`; `+0x20` is `OuterPrivate`.
    let outer_obj: usize =
        unsafe { *((spells_page + OFFSET_UOBJECT_OUTER_PRIVATE) as *const usize) };
    if is_uobject_a(outer_obj, tree_cls) {
        if let Some(info) = find_font_in_widget_tree(
            module_base,
            outer_obj,
            text_cls,
            dh_text_cls,
            user_widget_cls,
            font_cls,
            1,
        ) {
            return Some(info);
        }
    }

    // 3. Fallback: load Dread Hunger's native weathered serif `UFont` asset directly.
    for path in [DH_PRIMARY_FONT_ASSET_PATH, DH_SECONDARY_FONT_ASSET_PATH] {
        if let Some(font_obj) = load_game_font_asset(module_base, font_cls, path) {
            return Some(build_weathered_font_info(font_obj, 0, 0, 0));
        }
    }
    None
}

/// Borrows native Grimoire hover/click `FSlateSound` cues from `spells_page->CloseButton (+0x2F8)`.
fn extract_close_button_sounds(
    spells_page: usize,
    button_cls: usize,
) -> (UeSlateSound, UeSlateSound) {
    let empty: (UeSlateSound, UeSlateSound) = (UeSlateSound::default(), UeSlateSound::default());
    if !is_plausible_aligned_ptr(spells_page) {
        return empty;
    }
    // SAFETY: `spells_page` is a live `UDH_GrimoireSpellsPage*` (`UDH_GrimoirePageWidget`);
    // `+0x2F8` is `UButton* CloseButton`.
    let close_btn: usize =
        unsafe { *((spells_page + OFFSET_GRIMOIRE_PAGE_CLOSE_BUTTON) as *const usize) };
    if !is_uobject_a(close_btn, button_cls) {
        return empty;
    }
    let style_base: usize = close_btn + OFFSET_UBUTTON_WIDGET_STYLE;
    // SAFETY: `close_btn` is a verified `UButton*`; `+0x128` is `FButtonStyle WidgetStyle`,
    // containing POD `FSlateSound` fields at `+0x248` (`PressedSlateSound`) and `+0x260` (`HoveredSlateSound`).
    let mut pressed: UeSlateSound =
        unsafe { *((style_base + OFFSET_BUTTON_STYLE_PRESSED_SOUND) as *const UeSlateSound) };
    // SAFETY: Same live `FButtonStyle` struct.
    let mut hovered: UeSlateSound =
        unsafe { *((style_base + OFFSET_BUTTON_STYLE_HOVERED_SOUND) as *const UeSlateSound) };

    if pressed.resource_object != 0 && !is_plausible_aligned_ptr(pressed.resource_object) {
        pressed = UeSlateSound::default();
    }
    if hovered.resource_object != 0 && !is_plausible_aligned_ptr(hovered.resource_object) {
        hovered = UeSlateSound::default();
    }
    (pressed, hovered)
}

/// Updates a `UTextBlock`'s displayed text via deep-copy `FText::FromString` + by-value `SetText`.
pub(crate) fn set_text_block_str(module_base: usize, text_block: usize, text: &str) {
    if !is_plausible_aligned_ptr(text_block) {
        return;
    }
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let Ok(len_i32): Result<i32, std::num::TryFromIntError> = i32::try_from(wide.len()) else {
        return;
    };
    let ue_str: UeFString = UeFString {
        data: wide.as_ptr() as usize,
        num: len_i32,
        max: len_i32,
    };
    let mut ue_text: UeFText = UeFText::default();

    let from_str_addr: usize = module_base + RVA_FTEXT_FROM_STRING_COPY;
    // SAFETY: `from_str_addr` is signature-verified `FText::FromString(const FString&)` deep-copy overload.
    let from_str_fn: extern "system" fn(*mut UeFText, *const UeFString) -> *mut UeFText =
        unsafe { std::mem::transmute(from_str_addr) };
    from_str_fn(&raw mut ue_text, &raw const ue_str);

    // `UTextBlock::SetText` receives `FText` by value on Win64 (`rdx = &mut UeFText`) and
    // decrements/destroys `ue_text.shared_ref_controller` before returning; do NOT destroy again.
    let set_text_addr: usize = module_base + RVA_UTEXTBLOCK_SET_TEXT;
    // SAFETY: `set_text_addr` is signature-verified `UTextBlock::SetText(FText)`.
    let set_text_fn: extern "system" fn(usize, *mut UeFText) =
        unsafe { std::mem::transmute(set_text_addr) };
    set_text_fn(text_block, &raw mut ue_text);
}

/// Calls `UWidget::SetVisibility(widget, visibility)`.
pub(crate) fn set_widget_visibility(module_base: usize, widget: usize, visibility: u8) {
    if !is_plausible_aligned_ptr(widget) {
        return;
    }
    let fn_addr: usize = module_base + RVA_UWIDGET_SET_VISIBILITY;
    // SAFETY: `fn_addr` is signature-verified `UWidget::SetVisibility`.
    let set_vis_fn: extern "system" fn(usize, u8) = unsafe { std::mem::transmute(fn_addr) };
    set_vis_fn(widget, visibility);
}

/// Calls `UWidget::SetIsEnabled(widget, enabled)`.
pub(crate) fn set_widget_enabled(module_base: usize, widget: usize, enabled: bool) {
    if !is_plausible_aligned_ptr(widget) {
        return;
    }
    let fn_addr: usize = module_base + RVA_UWIDGET_SET_IS_ENABLED;
    // SAFETY: `fn_addr` is signature-verified `UWidget::SetIsEnabled`.
    let set_enabled_fn: extern "system" fn(usize, u8) = unsafe { std::mem::transmute(fn_addr) };
    set_enabled_fn(widget, u8::from(enabled));
}

/// Calls `UButton::SetColorAndOpacity(button, color)` to tint the button's child content.
fn set_button_content_color(module_base: usize, button: usize, rgba: [f32; 4]) {
    if !is_plausible_aligned_ptr(button) {
        return;
    }
    let color: UeLinearColor = linear_color(rgba);
    let fn_addr: usize = module_base + RVA_UBUTTON_SET_COLOR_AND_OPACITY;
    // SAFETY: `fn_addr` is signature-verified `UButton::SetColorAndOpacity(FLinearColor)`.
    let set_color_fn: extern "system" fn(usize, *const UeLinearColor) =
        unsafe { std::mem::transmute(fn_addr) };
    set_color_fn(button, &raw const color);
}

/// Calls `UWidget::IsVisible(widget)` and returns `true` if the widget is currently visible.
#[must_use]
pub(crate) fn is_widget_visible(module_base: usize, widget: usize) -> bool {
    if !is_plausible_aligned_ptr(widget) {
        return false;
    }
    let fn_addr: usize = module_base + RVA_UWIDGET_IS_VISIBLE;
    // SAFETY: `fn_addr` is signature-verified `UWidget::IsVisible`.
    let is_vis_fn: extern "system" fn(usize) -> u8 = unsafe { std::mem::transmute(fn_addr) };
    is_vis_fn(widget) != 0
}

/// Creates a dark weathered `UTextBlock` using Dread Hunger's resolved Grimoire `FSlateFontInfo`
/// at explicit `font_size` (`pt`, applied both to the resolved `Otto_Font` and fallback font).
fn create_styled_text_block(
    module_base: usize,
    text_cls: usize,
    outer_ptr: usize,
    initial_text: &str,
    min_desired_width: f32,
    font_size: i32,
    game_font: Option<UeSlateFontInfo>,
) -> Option<usize> {
    let text_block: usize = construct_widget(module_base, text_cls, outer_ptr)?;

    if let Some(font_info) = game_font {
        let mut local_font: UeSlateFontInfo = font_info;
        local_font.size = font_size;
        let set_font_addr: usize = module_base + RVA_UTEXTBLOCK_SET_FONT;
        // SAFETY: `set_font_addr` is signature-verified `UTextBlock::SetFont(FSlateFontInfo)`.
        // `local_font.composite_font_ref_controller` is guaranteed `0`, preventing refcount underflow.
        let set_font_fn: extern "system" fn(usize, *mut UeSlateFontInfo) =
            unsafe { std::mem::transmute(set_font_addr) };
        set_font_fn(text_block, &raw mut local_font);
    } else {
        // SAFETY: `text_block` is a freshly constructed `UTextBlock*`; `+0x1D0` is `Font.Size`.
        unsafe {
            *((text_block + OFFSET_UTEXTBLOCK_FONT_SIZE) as *mut i32) = font_size;
        }
    }

    // Mutate `ShadowOffset`, `ShadowColorAndOpacity`, and `MinDesiredWidth` while `MyTextBlock`
    // is still null (before attachment), so Slate builds directly with these values.
    // SAFETY: `text_block` is a freshly constructed `UTextBlock` whose verified member offsets
    // (`+0x268`, `+0x270`, `+0x290`) match `DreadHunger-Win64-Shipping.exe`.
    unsafe {
        *((text_block + OFFSET_UTEXTBLOCK_SHADOW_OFFSET) as *mut [f32; 2]) =
            PAGER_TEXT_SHADOW_OFFSET;
        *((text_block + OFFSET_UTEXTBLOCK_SHADOW_COLOR) as *mut UeLinearColor) =
            linear_color(PAGER_TEXT_SHADOW_RGBA);
        *((text_block + OFFSET_UTEXTBLOCK_MIN_DESIRED_WIDTH) as *mut f32) = min_desired_width;
    }

    let color: UeSlateColor = slate_color(PAGER_TEXT_RGBA);
    let set_color_addr: usize = module_base + RVA_UTEXTBLOCK_SET_COLOR_AND_OPACITY;
    // SAFETY: `set_color_addr` is signature-verified `UTextBlock::SetColorAndOpacity(FSlateColor)`.
    let set_color_fn: extern "system" fn(usize, *const UeSlateColor) =
        unsafe { std::mem::transmute(set_color_addr) };
    set_color_fn(text_block, &raw const color);

    let set_justify_addr: usize = module_base + RVA_UTEXTBLOCK_SET_JUSTIFICATION;
    // SAFETY: `set_justify_addr` is signature-verified `UTextBlock::SetJustification`.
    let set_justify_fn: extern "system" fn(usize, u8) =
        unsafe { std::mem::transmute(set_justify_addr) };
    set_justify_fn(text_block, UE_TEXT_JUSTIFY_CENTER);

    set_text_block_str(module_base, text_block, initial_text);
    Some(text_block)
}

/// Creates a borderless weathered `<` / `>` `UButton` with zero rectangular background plate.
///
/// Binds the procedural chipped `<` / `>` `UTexture2D` directly to `UButton::WidgetStyle`'s
/// `Normal` / `Hovered` / `Pressed` / `Disabled` brushes on a childless `UButton` (so UE4's
/// `SButton::ComputeDesiredSize` returns `ImageSize = 48x60` directly and Slate renders native
/// hover/press/disabled state tints directly on the weathered chevron). Falls back cleanly to a
/// borderless `NoDrawType` button wrapping a game-font `UTextBlock` if texture creation fails.
fn create_pager_button(
    module_base: usize,
    theme: &PagerButtonTheme,
    arrow_kind: WeatheredArrowKind,
) -> Option<usize> {
    let button: usize = construct_widget(module_base, theme.button_cls, theme.outer_ptr)?;

    let zero_margin: UeMargin = UeMargin {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    };
    let set_style_addr: usize = module_base + RVA_UBUTTON_SET_STYLE;
    // SAFETY: `set_style_addr` is signature-verified `UButton::SetStyle(const FButtonStyle&)`.
    let set_style_fn: extern "system" fn(usize, *const UeButtonStyle) =
        unsafe { std::mem::transmute(set_style_addr) };

    let neutral_bg: UeLinearColor = linear_color(PAGER_BUTTON_NEUTRAL_BG_RGBA);
    let set_bg_addr: usize = module_base + RVA_UBUTTON_SET_BACKGROUND_COLOR;
    // SAFETY: `set_bg_addr` is signature-verified `UButton::SetBackgroundColor`.
    let set_bg_fn: extern "system" fn(usize, *const UeLinearColor) =
        unsafe { std::mem::transmute(set_bg_addr) };

    let arrow_img_data: BgraImage = generate_weathered_arrow_bgra(arrow_kind);
    if let Some(arrow_tex) = create_transient_bgra_texture(module_base, &arrow_img_data) {
        let style: UeButtonStyle = UeButtonStyle {
            vtable: 0,
            normal: image_slate_brush(
                arrow_tex,
                PAGER_ARROW_DRAW_SIZE,
                PAGER_ARROW_NORMAL_TINT_RGBA,
            ),
            hovered: image_slate_brush(
                arrow_tex,
                PAGER_ARROW_DRAW_SIZE,
                PAGER_ARROW_HOVERED_TINT_RGBA,
            ),
            pressed: image_slate_brush(
                arrow_tex,
                PAGER_ARROW_DRAW_SIZE,
                PAGER_ARROW_PRESSED_TINT_RGBA,
            ),
            disabled: image_slate_brush(
                arrow_tex,
                PAGER_ARROW_DRAW_SIZE,
                PAGER_ARROW_DISABLED_TINT_RGBA,
            ),
            normal_padding: zero_margin,
            pressed_padding: zero_margin,
            pressed_slate_sound: theme.sounds.0,
            hovered_slate_sound: theme.sounds.1,
        };
        set_style_fn(button, &raw const style);
        set_bg_fn(button, &raw const neutral_bg);
        set_button_content_color(module_base, button, PAGER_CONTENT_ENABLED_RGBA);
    } else {
        // Borderless fallback (`DrawAs = NoDrawType`) wrapping a game-font ASCII arrow.
        let empty_brush: UeSlateBrush = no_draw_slate_brush();
        let style: UeButtonStyle = UeButtonStyle {
            vtable: 0,
            normal: empty_brush,
            hovered: empty_brush,
            pressed: empty_brush,
            disabled: empty_brush,
            normal_padding: zero_margin,
            pressed_padding: UeMargin {
                left: 0.0,
                top: 1.0,
                right: 0.0,
                bottom: 0.0,
            },
            pressed_slate_sound: theme.sounds.0,
            hovered_slate_sound: theme.sounds.1,
        };
        set_style_fn(button, &raw const style);
        set_bg_fn(button, &raw const neutral_bg);
        set_button_content_color(module_base, button, PAGER_CONTENT_ENABLED_RGBA);

        let fallback_label: &str = match arrow_kind {
            WeatheredArrowKind::Prev => PAGER_PREV_LABEL,
            WeatheredArrowKind::Next => PAGER_NEXT_LABEL,
        };
        let fallback_text: usize = create_styled_text_block(
            module_base,
            theme.text_cls,
            theme.outer_ptr,
            fallback_label,
            PAGER_BUTTON_MIN_WIDTH,
            PAGER_FONT_SIZE,
            theme.game_font,
        )?;
        let set_content_addr: usize = module_base + RVA_UCONTENTWIDGET_SET_CONTENT;
        // SAFETY: `set_content_addr` is signature-verified `UContentWidget::SetContent`.
        let set_content_fn: extern "system" fn(usize, usize) -> usize =
            unsafe { std::mem::transmute(set_content_addr) };
        let _slot: usize = set_content_fn(button, fallback_text);
    }

    set_widget_visibility(module_base, button, UE_VISIBILITY_VISIBLE);
    Some(button)
}

/// Creates a non-interactive weathered italic `/` separator widget with deterministic `20x60`
/// logical bounds (`UE_VISIBILITY_HIT_TEST_INVISIBLE`, never registered in click handlers).
///
/// Binds the `40x120` `2x`-supersampled procedural `/` texture to a soundless childless `UButton`
/// (zero new UE4 RVAs) so `SButton::ComputeDesiredSize` reports exact `20x60` matching the `<` / `>`
/// arrows. Falls back to a `28 pt` `UTextBlock("/")` only if transient `UTexture2D` upload fails.
fn create_pager_slash(module_base: usize, theme: &PagerButtonTheme) -> Option<usize> {
    let slash_img_data: BgraImage = generate_weathered_slash_bgra();
    if let Some(slash_tex) = create_transient_bgra_texture(module_base, &slash_img_data) {
        let button: usize = construct_widget(module_base, theme.button_cls, theme.outer_ptr)?;
        let zero_margin: UeMargin = UeMargin {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
        };
        let brush: UeSlateBrush = image_slate_brush(
            slash_tex,
            PAGER_SLASH_DRAW_SIZE,
            PAGER_BUTTON_NEUTRAL_BG_RGBA,
        );
        let style: UeButtonStyle = UeButtonStyle {
            vtable: 0,
            normal: brush,
            hovered: brush,
            pressed: brush,
            disabled: brush,
            normal_padding: zero_margin,
            pressed_padding: zero_margin,
            pressed_slate_sound: UeSlateSound::default(),
            hovered_slate_sound: UeSlateSound::default(),
        };

        let set_style_addr: usize = module_base + RVA_UBUTTON_SET_STYLE;
        // SAFETY: `set_style_addr` is signature-verified `UButton::SetStyle(const FButtonStyle&)`.
        let set_style_fn: extern "system" fn(usize, *const UeButtonStyle) =
            unsafe { std::mem::transmute(set_style_addr) };
        set_style_fn(button, &raw const style);

        let neutral_bg: UeLinearColor = linear_color(PAGER_BUTTON_NEUTRAL_BG_RGBA);
        let set_bg_addr: usize = module_base + RVA_UBUTTON_SET_BACKGROUND_COLOR;
        // SAFETY: `set_bg_addr` is signature-verified `UButton::SetBackgroundColor`.
        let set_bg_fn: extern "system" fn(usize, *const UeLinearColor) =
            unsafe { std::mem::transmute(set_bg_addr) };
        set_bg_fn(button, &raw const neutral_bg);
        set_button_content_color(module_base, button, PAGER_BUTTON_NEUTRAL_BG_RGBA);
        set_widget_visibility(module_base, button, UE_VISIBILITY_HIT_TEST_INVISIBLE);
        return Some(button);
    }

    let fallback_text: usize = create_styled_text_block(
        module_base,
        theme.text_cls,
        theme.outer_ptr,
        PAGER_SLASH_TEXT,
        PAGER_SLASH_DRAW_SIZE[0],
        PAGER_SLASH_FONT_SIZE,
        theme.game_font,
    )?;
    set_widget_visibility(module_base, fallback_text, UE_VISIBILITY_HIT_TEST_INVISIBLE);
    Some(fallback_text)
}

/// Appends `child` to `hbox` and configures `HAlign_Fill` / `VAlign_Bottom` and `padding` on the resulting slot.
///
/// Uses `UE_HALIGN_FILL` (`0`) rather than `UE_HALIGN_CENTER` (`2`) because UE 4.26's
/// `ArrangeChildrenInStack<Orient_Horizontal>` (`0x1414CAE75`) applies an extra `+0.5 * (Left - Right)`
/// shift to `HAlign_Center` slots with asymmetric horizontal padding, which previously pushed
/// `current_page_label` (`+21 px`) and `total_page_label` (`-21 px`) directly into `slash_label`.
/// Uses `UE_VALIGN_BOTTOM` (`3`, `0x1414CAEEB`: `Y = AllottedH - ChildH - Bottom`) so the bottom-anchored
/// `<`, `/`, and `>` slots stay locked at exact `PAGER_BOTTOM_OFFSET + PAGER_ICON_BOTTOM_PADDING`
/// above screen bottom independent of `AllottedH` or numeral font size.
fn append_to_hbox(module_base: usize, hbox: usize, child: usize, padding: UeMargin) {
    let add_addr: usize = module_base + RVA_UHORIZONTALBOX_ADD_CHILD;
    // SAFETY: `add_addr` is signature-verified `UHorizontalBox::AddChildToHorizontalBox`.
    let add_fn: extern "system" fn(usize, usize) -> usize =
        unsafe { std::mem::transmute(add_addr) };
    let slot: usize = add_fn(hbox, child);
    if !is_plausible_aligned_ptr(slot) {
        return;
    }

    let set_halign_addr: usize = module_base + RVA_UHBOXSLOT_SET_HALIGN;
    let set_valign_addr: usize = module_base + RVA_UHBOXSLOT_SET_VALIGN;
    let set_pad_addr: usize = module_base + RVA_UHBOXSLOT_SET_PADDING;
    // SAFETY: All three RVAs are signature-verified `UHorizontalBoxSlot` setters.
    let set_halign_fn: extern "system" fn(usize, u8) =
        unsafe { std::mem::transmute(set_halign_addr) };
    // SAFETY: Signature-verified `UHorizontalBoxSlot::SetVerticalAlignment`.
    let set_valign_fn: extern "system" fn(usize, u8) =
        unsafe { std::mem::transmute(set_valign_addr) };
    // SAFETY: Signature-verified `UHorizontalBoxSlot::SetPadding`.
    let set_pad_fn: extern "system" fn(usize, *const UeMargin) =
        unsafe { std::mem::transmute(set_pad_addr) };

    set_halign_fn(slot, UE_HALIGN_FILL);
    set_valign_fn(slot, UE_VALIGN_BOTTOM);
    set_pad_fn(slot, &raw const padding);
}

/// Locates the nearest `UCanvasPanel` or `UOverlay` ancestor of `spell_list` (or falls back to
/// `spells_page->WidgetTree->RootWidget`), returning `(host_panel, kind, widget_outer)`.
fn find_host_panel(
    module_base: usize,
    spells_page: usize,
    spell_list: usize,
) -> Option<(usize, PagerHostKind, usize)> {
    let canvas_cls: usize = query_static_class(module_base, RVA_UCANVASPANEL_STATIC_CLASS)?;
    let overlay_cls: usize = query_static_class(module_base, RVA_UOVERLAY_STATIC_CLASS)?;

    // SAFETY: `spells_page` is a live `UDH_GrimoireSpellsPage*` (`UUserWidget`); `+0x1D8` is `WidgetTree`.
    let widget_tree: usize =
        unsafe { *((spells_page + OFFSET_UUSERWIDGET_WIDGET_TREE) as *const usize) };
    let mut cur: usize = spell_list;
    for _ in 0..MAX_HOST_PANEL_WALK_DEPTH {
        if !is_plausible_aligned_ptr(cur) {
            break;
        }
        // SAFETY: `cur` is a live `UWidget*`; `+0x28` is `UWidget::Slot`.
        let slot: usize = unsafe { *((cur + OFFSET_UWIDGET_SLOT) as *const usize) };
        if !is_plausible_aligned_ptr(slot) {
            break;
        }
        // SAFETY: `slot` is a live `UPanelSlot*`; `+0x28` is `UPanelSlot::Parent`.
        let parent: usize = unsafe { *((slot + OFFSET_UPANELSLOT_PARENT) as *const usize) };
        if !is_plausible_aligned_ptr(parent) {
            break;
        }
        let outer: usize = if is_plausible_aligned_ptr(widget_tree) {
            widget_tree
        } else {
            parent
        };
        if is_uobject_a(parent, canvas_cls) {
            return Some((parent, PagerHostKind::CanvasPanel, outer));
        }
        if is_uobject_a(parent, overlay_cls) {
            return Some((parent, PagerHostKind::Overlay, outer));
        }
        cur = parent;
    }

    if is_plausible_aligned_ptr(widget_tree) {
        // SAFETY: `widget_tree` is a live `UWidgetTree*`; `+0x28` is `RootWidget`.
        let root: usize =
            unsafe { *((widget_tree + OFFSET_UWIDGETTREE_ROOT_WIDGET) as *const usize) };
        if is_uobject_a(root, canvas_cls) {
            return Some((root, PagerHostKind::CanvasPanel, widget_tree));
        }
        if is_uobject_a(root, overlay_cls) {
            return Some((root, PagerHostKind::Overlay, widget_tree));
        }
    }
    None
}

/// Constructs and attaches the borderless weathered `<  1 / N  >` pagination bar onto `spells_page`.
pub(crate) fn create_pager_bar_for_page(
    module_base: usize,
    spells_page: usize,
    spell_list: usize,
) -> Option<PagerBarWidgets> {
    let (host_panel, host_kind, outer_ptr): (usize, PagerHostKind, usize) =
        find_host_panel(module_base, spells_page, spell_list)?;
    let button_cls: usize = query_static_class(module_base, RVA_UBUTTON_STATIC_CLASS)?;
    let text_cls: usize = query_static_class(module_base, RVA_UTEXTBLOCK_STATIC_CLASS)?;
    let hbox_cls: usize = query_static_class(module_base, RVA_UHORIZONTALBOX_STATIC_CLASS)?;

    let game_font: Option<UeSlateFontInfo> =
        resolve_grimoire_font_info(module_base, spells_page, text_cls);
    let button_sounds: (UeSlateSound, UeSlateSound) =
        extract_close_button_sounds(spells_page, button_cls);

    let button_theme: PagerButtonTheme = PagerButtonTheme {
        button_cls,
        text_cls,
        outer_ptr,
        game_font,
        sounds: button_sounds,
    };

    let container: usize = construct_widget(module_base, hbox_cls, outer_ptr)?;
    let prev_btn: usize =
        create_pager_button(module_base, &button_theme, WeatheredArrowKind::Prev)?;
    let current_page_label: usize = create_styled_text_block(
        module_base,
        text_cls,
        outer_ptr,
        "1",
        PAGER_PAGE_NUM_MIN_WIDTH,
        PAGER_FONT_SIZE,
        game_font,
    )?;
    let slash_label: usize = create_pager_slash(module_base, &button_theme)?;
    let total_page_label: usize = create_styled_text_block(
        module_base,
        text_cls,
        outer_ptr,
        "1",
        PAGER_PAGE_NUM_MIN_WIDTH,
        PAGER_FONT_SIZE,
        game_font,
    )?;
    let next_btn: usize =
        create_pager_button(module_base, &button_theme, WeatheredArrowKind::Next)?;

    append_to_hbox(
        module_base,
        container,
        prev_btn,
        UeMargin {
            left: 4.0,
            top: 2.0,
            right: 8.0,
            bottom: PAGER_ICON_BOTTOM_PADDING,
        },
    );
    append_to_hbox(
        module_base,
        container,
        current_page_label,
        UeMargin {
            left: PAGER_PAGE_NUM_OUTER_PADDING,
            top: PAGER_PAGE_NUM_TOP_PADDING,
            right: PAGER_PAGE_NUM_INNER_PADDING,
            bottom: PAGER_PAGE_NUM_BOTTOM_PADDING,
        },
    );
    append_to_hbox(
        module_base,
        container,
        slash_label,
        UeMargin {
            left: PAGER_SLASH_SIDE_PADDING,
            top: 2.0,
            right: PAGER_SLASH_SIDE_PADDING,
            bottom: PAGER_ICON_BOTTOM_PADDING,
        },
    );
    append_to_hbox(
        module_base,
        container,
        total_page_label,
        UeMargin {
            left: PAGER_PAGE_NUM_INNER_PADDING,
            top: PAGER_PAGE_NUM_TOP_PADDING,
            right: PAGER_PAGE_NUM_OUTER_PADDING,
            bottom: PAGER_PAGE_NUM_BOTTOM_PADDING,
        },
    );
    append_to_hbox(
        module_base,
        container,
        next_btn,
        UeMargin {
            left: 8.0,
            top: 2.0,
            right: 4.0,
            bottom: PAGER_ICON_BOTTOM_PADDING,
        },
    );

    match host_kind {
        PagerHostKind::CanvasPanel => {
            let add_addr: usize = module_base + RVA_UCANVASPANEL_ADD_CHILD;
            // SAFETY: `add_addr` is signature-verified `UCanvasPanel::AddChildToCanvas`.
            let add_fn: extern "system" fn(usize, usize) -> usize =
                unsafe { std::mem::transmute(add_addr) };
            let slot: usize = add_fn(host_panel, container);
            if !is_plausible_aligned_ptr(slot) {
                return None;
            }
            configure_canvas_slot(module_base, slot);
        }
        PagerHostKind::Overlay => {
            let add_addr: usize = module_base + RVA_UOVERLAY_ADD_CHILD;
            // SAFETY: `add_addr` is signature-verified `UOverlay::AddChildToOverlay`.
            let add_fn: extern "system" fn(usize, usize) -> usize =
                unsafe { std::mem::transmute(add_addr) };
            let slot: usize = add_fn(host_panel, container);
            if !is_plausible_aligned_ptr(slot) {
                return None;
            }
            configure_overlay_slot(module_base, slot);
        }
    }

    Some(PagerBarWidgets {
        spells_page,
        spell_list,
        container,
        prev_btn,
        next_btn,
        current_page_label,
        slash_label,
        total_page_label,
    })
}

/// Positions a `UCanvasPanelSlot` at bottom-center (`ZOrder = 50`, auto-sized).
fn configure_canvas_slot(module_base: usize, slot: usize) {
    let anchors: UeAnchors = UeAnchors {
        min_x: 0.5,
        min_y: 1.0,
        max_x: 0.5,
        max_y: 1.0,
    };
    let set_anchors_addr: usize = module_base + RVA_UCANVASPANELSLOT_SET_ANCHORS;
    let set_align_addr: usize = module_base + RVA_UCANVASPANELSLOT_SET_ALIGNMENT;
    let set_pos_addr: usize = module_base + RVA_UCANVASPANELSLOT_SET_POSITION;
    let set_auto_addr: usize = module_base + RVA_UCANVASPANELSLOT_SET_AUTO_SIZE;
    let set_zorder_addr: usize = module_base + RVA_UCANVASPANELSLOT_SET_ZORDER;

    // SAFETY: Signature-verified `UCanvasPanelSlot::SetAnchors`.
    let set_anchors_fn: extern "system" fn(usize, *const UeAnchors) =
        unsafe { std::mem::transmute(set_anchors_addr) };
    // SAFETY: Signature-verified `UCanvasPanelSlot::SetAlignment` (8-byte packed `FVector2D`).
    let set_align_fn: extern "system" fn(usize, u64) =
        unsafe { std::mem::transmute(set_align_addr) };
    // SAFETY: Signature-verified `UCanvasPanelSlot::SetPosition` (8-byte packed `FVector2D`).
    let set_pos_fn: extern "system" fn(usize, u64) = unsafe { std::mem::transmute(set_pos_addr) };
    // SAFETY: Signature-verified `UCanvasPanelSlot::SetAutoSize`.
    let set_auto_fn: extern "system" fn(usize, u8) = unsafe { std::mem::transmute(set_auto_addr) };
    // SAFETY: Signature-verified `UCanvasPanelSlot::SetZOrder`.
    let set_zorder_fn: extern "system" fn(usize, i32) =
        unsafe { std::mem::transmute(set_zorder_addr) };

    set_anchors_fn(slot, &raw const anchors);
    set_align_fn(slot, pack_fvector2d(0.5, 1.0));
    set_pos_fn(slot, pack_fvector2d(0.0, -PAGER_BOTTOM_OFFSET));
    set_auto_fn(slot, 1);
    set_zorder_fn(slot, PAGER_CANVAS_Z_ORDER);
}

/// Positions a `UOverlaySlot` at bottom-center with bottom inset padding.
fn configure_overlay_slot(module_base: usize, slot: usize) {
    let pad: UeMargin = UeMargin {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: PAGER_BOTTOM_OFFSET,
    };
    let set_halign_addr: usize = module_base + RVA_UOVERLAYSLOT_SET_HALIGN;
    let set_valign_addr: usize = module_base + RVA_UOVERLAYSLOT_SET_VALIGN;
    let set_pad_addr: usize = module_base + RVA_UOVERLAYSLOT_SET_PADDING;

    // SAFETY: Signature-verified `UOverlaySlot::SetHorizontalAlignment`.
    let set_halign_fn: extern "system" fn(usize, u8) =
        unsafe { std::mem::transmute(set_halign_addr) };
    // SAFETY: Signature-verified `UOverlaySlot::SetVerticalAlignment`.
    let set_valign_fn: extern "system" fn(usize, u8) =
        unsafe { std::mem::transmute(set_valign_addr) };
    // SAFETY: Signature-verified `UOverlaySlot::SetPadding`.
    let set_pad_fn: extern "system" fn(usize, *const UeMargin) =
        unsafe { std::mem::transmute(set_pad_addr) };

    set_halign_fn(slot, UE_HALIGN_CENTER);
    set_valign_fn(slot, UE_VALIGN_BOTTOM);
    set_pad_fn(slot, &raw const pad);
}

/// Synchronizes bar visibility (`Collapsed` when `total_pages <= 1`), label text, and button states.
pub(crate) fn sync_pager_bar_ui(
    module_base: usize,
    bar: PagerBarWidgets,
    current_page: usize,
    total_pages: usize,
) {
    if total_pages <= 1 {
        set_widget_visibility(module_base, bar.container, UE_VISIBILITY_COLLAPSED);
        return;
    }
    let can_prev: bool = current_page > 0;
    let can_next: bool = current_page + 1 < total_pages;
    let (current_text, total_text): (String, String) = format_page_parts(current_page, total_pages);
    set_text_block_str(module_base, bar.current_page_label, &current_text);
    set_text_block_str(module_base, bar.total_page_label, &total_text);
    set_widget_enabled(module_base, bar.prev_btn, can_prev);
    set_widget_enabled(module_base, bar.next_btn, can_next);
    set_button_content_color(
        module_base,
        bar.prev_btn,
        if can_prev {
            PAGER_CONTENT_ENABLED_RGBA
        } else {
            PAGER_CONTENT_DISABLED_RGBA
        },
    );
    set_button_content_color(
        module_base,
        bar.next_btn,
        if can_next {
            PAGER_CONTENT_ENABLED_RGBA
        } else {
            PAGER_CONTENT_DISABLED_RGBA
        },
    );
    set_widget_visibility(
        module_base,
        bar.container,
        UE_VISIBILITY_SELF_HIT_TEST_INVISIBLE,
    );
}

/// Plays a subtle Grimoire UI sound on page turn (`SpellDragEndSound`, falling back to `OpenSound`).
pub(crate) fn play_page_turn_sound(module_base: usize, spells_page: usize) {
    if !is_plausible_aligned_ptr(spells_page) {
        return;
    }
    // SAFETY: `spells_page` is a live `UDH_GrimoireSpellsPage*`; `+0x330` is `SpellDragEndSound`,
    // `+0x2E8` is `UDH_GrimoirePageWidget::OpenSound`.
    let drag_sound: usize =
        unsafe { *((spells_page + OFFSET_GRIMOIRE_SPELLS_PAGE_DRAG_END_SOUND) as *const usize) };
    // SAFETY: Same live `UDH_GrimoireSpellsPage*`.
    let open_sound: usize =
        unsafe { *((spells_page + OFFSET_GRIMOIRE_PAGE_OPEN_SOUND) as *const usize) };
    let sound: usize = if is_plausible_aligned_ptr(drag_sound) {
        drag_sound
    } else if is_plausible_aligned_ptr(open_sound) {
        open_sound
    } else {
        0
    };
    if sound == 0 {
        return;
    }

    let play_addr: usize = module_base + RVA_DH_PLAY_UI_SOUND;
    // SAFETY: `play_addr` is signature-verified `UDH_GameplayStatics::PlayUISound(UObject*, USoundBase*)`.
    let play_fn: extern "system" fn(usize, usize) = unsafe { std::mem::transmute(play_addr) };
    play_fn(spells_page, sound);
}
