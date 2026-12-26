use std::collections::HashMap;

/// Static specification of a verified UE4 / UMG client helper function signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelperSignatureSpec {
    /// Human-readable symbol name emitted in diagnostic logs and tests.
    pub name: &'static str,
    /// Relative virtual address inside `DreadHunger-Win64-Shipping.exe`.
    pub rva: usize,
    /// Exact leading machine-code bytes expected at `module_base + rva`.
    pub expected: &'static [u8],
}

/// Live UMG widgets owned by a single `UDH_GrimoireSpellsPage` pagination bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PagerBarWidgets {
    /// Owning `UDH_GrimoireSpellsPage*`.
    pub spells_page: usize,
    /// Associated `UDH_SpellListWidget*` (`spells_page + 0x310`).
    pub spell_list: usize,
    /// Outer `UHorizontalBox*` container attached to the host `UCanvasPanel`/`UOverlay`.
    pub container: usize,
    /// Previous-page `UButton*`.
    pub prev_btn: usize,
    /// Next-page `UButton*`.
    pub next_btn: usize,
    /// `45 pt` `UTextBlock*` displaying the current one-based page number (`"<page>"`).
    pub current_page_label: usize,
    /// Non-interactive weathered italic `/` separator widget (`20x60` procedural texture, `28 pt` fallback).
    pub slash_label: usize,
    /// `45 pt` `UTextBlock*` displaying the total page count (`"<total>"`).
    pub total_page_label: usize,
}

/// Cached full spell catalog and active page index for one `UDH_SpellListWidget`.
#[derive(Debug, Clone, Default)]
pub struct SpellListPageState {
    /// Filtered list of available `UClass*` pointers (`TSubclassOf<UDH_TotemSpell>`).
    pub all_spells: Vec<usize>,
    /// Zero-based active page index.
    pub current_page: usize,
}

/// Direction tag associated with a tracked pagination button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagerButtonAction {
    /// Navigates to the previous page (`-1`).
    Prev,
    /// Navigates to the next page (`+1`).
    Next,
}

/// Snapshot describing a pending page flip executed outside the registry mutex.
#[derive(Debug, Clone)]
pub struct PageFlipPlan {
    /// Owning `UDH_GrimoireSpellsPage*` (used for UI sound playback).
    pub spells_page: usize,
    /// Target `UDH_SpellListWidget*` whose radial ring will be repopulated.
    pub spell_list: usize,
    /// Exact slice of spell `UClass*` pointers for the destination page.
    pub page_spells: Vec<usize>,
    /// Zero-based destination page index.
    pub current_page: usize,
    /// Total number of pages (`>= 1`).
    pub total_pages: usize,
    /// Pager UI widget handles to synchronize after repopulation.
    pub bar: PagerBarWidgets,
}

/// Runtime registry mapping live Grimoire pages, spell lists, and pagination buttons.
#[derive(Debug, Default)]
pub struct GrimoirePagerRegistry {
    /// Full spell catalog and active page keyed by `UDH_SpellListWidget*`.
    pub lists: HashMap<usize, SpellListPageState>,
    /// Pager UI widget handles keyed by `UDH_GrimoireSpellsPage*`.
    pub pages: HashMap<usize, PagerBarWidgets>,
    /// Reverse lookup from `UDH_SpellListWidget*` to its owning `UDH_GrimoireSpellsPage*`.
    pub list_to_page: HashMap<usize, usize>,
    /// Reverse lookup from pagination `UButton*` to `(spells_page, action)`.
    pub buttons: HashMap<usize, (usize, PagerButtonAction)>,
}

/// Host container kind discovered inside `WBP_GrimoireSpellsPage` for attaching the pager bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagerHostKind {
    /// `UCanvasPanel` host supporting anchored bottom-center layout and explicit `ZOrder`.
    CanvasPanel,
    /// `UOverlay` host supporting bottom-center slot alignment and padding.
    Overlay,
}

/// Straight-alpha BGRA8 pixel buffer matching UE4 `EPixelFormat::PF_B8G8R8A8` (`Mip[0]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BgraImage {
    /// Image width in pixels (`> 0`).
    pub width: u16,
    /// Image height in pixels (`> 0`).
    pub height: u16,
    /// Row-major `width * height * 4` byte buffer in `[B, G, R, A]` sRGB straight-alpha order.
    pub pixels_bgra: Vec<u8>,
}

/// Arrow direction for procedural weathered Grimoire pagination chevrons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatheredArrowKind {
    /// Left-pointing `<` previous-page chevron.
    Prev,
    /// Right-pointing `>` next-page chevron.
    Next,
}

/// Shared UMG class handles, resolved Grimoire font, and audio cues for borderless pager buttons.
#[derive(Debug, Clone, Copy)]
pub struct PagerButtonTheme {
    /// `UButton::StaticClass()`.
    pub button_cls: usize,
    /// `UTextBlock::StaticClass()`.
    pub text_cls: usize,
    /// Owning `UObject*` outer (`WidgetTree` or host panel).
    pub outer_ptr: usize,
    /// Resolved in-game Grimoire `FSlateFontInfo` used for fallback text glyphs.
    pub game_font: Option<crate::structs::ue4::UeSlateFontInfo>,
    /// Native Grimoire `(PressedSlateSound, HoveredSlateSound)` borrowed from `CloseButton`.
    pub sounds: (
        crate::structs::ue4::UeSlateSound,
        crate::structs::ue4::UeSlateSound,
    ),
}
