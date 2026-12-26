use std::ops::Range;

use crate::consts::grimoire::GRIMOIRE_SPELLS_PER_PAGE;
use crate::structs::grimoire::{
    GrimoirePagerRegistry, PageFlipPlan, PagerBarWidgets, PagerButtonAction, SpellListPageState,
};

/// Returns the number of pages needed to display `total_items` items with `page_size` per page.
///
/// Always returns at least `1` so UI labels never divide by or display zero pages.
#[must_use]
pub const fn total_pages(total_items: usize, page_size: usize) -> usize {
    if total_items == 0 || page_size == 0 {
        return 1;
    }
    total_items.div_ceil(page_size)
}

/// Computes the clamped `[start..end)` item range for zero-based `page_index`.
#[must_use]
pub fn page_slice_bounds(total_items: usize, page_index: usize, page_size: usize) -> Range<usize> {
    if total_items == 0 || page_size == 0 {
        return 0..0;
    }
    let max_page: usize = total_pages(total_items, page_size).saturating_sub(1);
    let clamped_page: usize = page_index.min(max_page);
    let start: usize = clamped_page.saturating_mul(page_size).min(total_items);
    let end: usize = start.saturating_add(page_size).min(total_items);
    start..end
}

/// Computes the destination zero-based page index after applying signed `delta` (`-1` / `+1`),
/// clamped to `[0, page_count - 1]`.
#[must_use]
pub fn step_page(current_page: usize, page_count: usize, delta: i32) -> usize {
    let max_page: usize = page_count.saturating_sub(1);
    let clamped_current: usize = current_page.min(max_page);
    if delta < 0 {
        let step: usize = usize::try_from(delta.unsigned_abs()).unwrap_or(usize::MAX);
        clamped_current.saturating_sub(step)
    } else {
        let step: usize = usize::try_from(delta).unwrap_or(0);
        clamped_current.saturating_add(step).min(max_page)
    }
}

/// Formats the one-based `(current_page, total_pages)` numeric label strings for the split
/// `<  N  /  M  >` pagination bar (`current_page` clamped to `total_pages - 1`, `total_pages >= 1`).
#[must_use]
pub fn format_page_parts(current_page: usize, page_count: usize) -> (String, String) {
    let safe_total: usize = page_count.max(1);
    let display_page: usize = current_page.min(safe_total - 1) + 1;
    (display_page.to_string(), safe_total.to_string())
}

/// Formats the centered one-based page indicator label (`"<page> / <total>"`).
#[must_use]
pub fn format_page_label(current_page: usize, page_count: usize) -> String {
    let (display_page, safe_total): (String, String) = format_page_parts(current_page, page_count);
    format!("{display_page} / {safe_total}")
}

/// Packs a UE4 `FVector2D { X, Y }` into a 64-bit Win64 register value (`low = X`, `high = Y`).
#[must_use]
pub const fn pack_fvector2d(x: f32, y: f32) -> u64 {
    let lo: u64 = x.to_bits() as u64;
    let hi: u64 = y.to_bits() as u64;
    lo | (hi << 32)
}

impl GrimoirePagerRegistry {
    /// Records the full available spell list for `spell_list` and returns:
    /// `(current_page_slice, current_page, total_pages, optional_bar_to_sync)`.
    pub fn record_spell_list(
        &mut self,
        spell_list: usize,
        all_spells: Vec<usize>,
    ) -> (Vec<usize>, usize, usize, Option<PagerBarWidgets>) {
        let pages: usize = total_pages(all_spells.len(), GRIMOIRE_SPELLS_PER_PAGE);
        let entry: &mut SpellListPageState = self.lists.entry(spell_list).or_default();
        let clamped_page: usize = entry.current_page.min(pages.saturating_sub(1));
        entry.current_page = clamped_page;
        entry.all_spells = all_spells;

        let bounds: Range<usize> = page_slice_bounds(
            entry.all_spells.len(),
            clamped_page,
            GRIMOIRE_SPELLS_PER_PAGE,
        );
        let slice: Vec<usize> = entry.all_spells[bounds].to_vec();
        let bar: Option<PagerBarWidgets> = self
            .list_to_page
            .get(&spell_list)
            .copied()
            .and_then(|page_ptr: usize| self.pages.get(&page_ptr).copied());

        (slice, clamped_page, pages, bar)
    }

    /// Registers a newly constructed pagination bar for `bar.spells_page`,
    /// returning `(current_page, total_pages)` for immediate UI synchronization.
    pub fn register_page_bar(&mut self, bar: PagerBarWidgets) -> (usize, usize) {
        self.unregister_spells_page(bar.spells_page);

        self.pages.insert(bar.spells_page, bar);
        self.list_to_page.insert(bar.spell_list, bar.spells_page);
        self.buttons
            .insert(bar.prev_btn, (bar.spells_page, PagerButtonAction::Prev));
        self.buttons
            .insert(bar.next_btn, (bar.spells_page, PagerButtonAction::Next));

        if let Some(state) = self.lists.get_mut(&bar.spell_list) {
            let pages: usize = total_pages(state.all_spells.len(), GRIMOIRE_SPELLS_PER_PAGE);
            state.current_page = state.current_page.min(pages.saturating_sub(1));
            (state.current_page, pages)
        } else {
            (0, 1)
        }
    }

    /// Removes all state and button reverse-lookups associated with `spells_page`.
    pub fn unregister_spells_page(&mut self, spells_page: usize) {
        if let Some(removed) = self.pages.remove(&spells_page) {
            self.buttons.remove(&removed.prev_btn);
            self.buttons.remove(&removed.next_btn);
            if self.list_to_page.get(&removed.spell_list).copied() == Some(spells_page) {
                self.list_to_page.remove(&removed.spell_list);
            }
        }
    }

    /// Removes cached spell list state when `UDH_SpellListWidget::NativeDestruct` runs.
    pub fn unregister_spell_list(&mut self, spell_list: usize) {
        self.lists.remove(&spell_list);
        if let Some(spells_page) = self.list_to_page.remove(&spell_list) {
            self.unregister_spells_page(spells_page);
        }
    }

    /// Resolves a clicked `UButton*` into `(spells_page, delta)` if it belongs to a live pager bar.
    #[must_use]
    pub fn lookup_button(&self, button: usize) -> Option<(usize, i32)> {
        self.buttons.get(&button).copied().map(
            |(spells_page, action): (usize, PagerButtonAction)| {
                let delta: i32 = match action {
                    PagerButtonAction::Prev => -1,
                    PagerButtonAction::Next => 1,
                };
                (spells_page, delta)
            },
        )
    }

    /// Resolves a `UUserWidget*` receiving mouse-wheel input (`spells_page` or `spell_list`)
    /// into its owning `spells_page` and whether multiple pages exist.
    #[must_use]
    pub fn lookup_wheel_target(&self, widget: usize) -> Option<(usize, bool)> {
        let spells_page: usize = if self.pages.contains_key(&widget) {
            widget
        } else {
            self.list_to_page.get(&widget).copied()?
        };
        let bar: PagerBarWidgets = self.pages.get(&spells_page).copied()?;
        let spell_count: usize = self
            .lists
            .get(&bar.spell_list)
            .map_or(0, |st: &SpellListPageState| st.all_spells.len());
        let has_multiple_pages: bool = total_pages(spell_count, GRIMOIRE_SPELLS_PER_PAGE) > 1;
        Some((spells_page, has_multiple_pages))
    }

    /// Advances `spells_page`'s active page by `delta` and returns a [`PageFlipPlan`]
    /// if the page index actually changed.
    pub fn plan_page_flip(&mut self, spells_page: usize, delta: i32) -> Option<PageFlipPlan> {
        let bar: PagerBarWidgets = self.pages.get(&spells_page).copied()?;
        let state: &mut SpellListPageState = self.lists.get_mut(&bar.spell_list)?;
        let pages: usize = total_pages(state.all_spells.len(), GRIMOIRE_SPELLS_PER_PAGE);
        if pages <= 1 {
            return None;
        }
        let next_page: usize = step_page(state.current_page, pages, delta);
        if next_page == state.current_page {
            return None;
        }
        state.current_page = next_page;
        let bounds: Range<usize> =
            page_slice_bounds(state.all_spells.len(), next_page, GRIMOIRE_SPELLS_PER_PAGE);
        let page_spells: Vec<usize> = state.all_spells[bounds].to_vec();

        Some(PageFlipPlan {
            spells_page,
            spell_list: bar.spell_list,
            page_spells,
            current_page: next_page,
            total_pages: pages,
            bar,
        })
    }

    /// Returns the number of currently tracked live Grimoire pages.
    #[must_use]
    pub fn active_page_count(&self) -> usize {
        self.pages.len()
    }
}
