use std::mem::{offset_of, size_of};

use dh_client_totem_spells::consts::grimoire::{
    GRIMOIRE_SPELLS_PER_PAGE, PAGER_ARROW_DRAW_SIZE, PAGER_ARROW_TEX_HEIGHT, PAGER_ARROW_TEX_WIDTH,
    PAGER_FONT_LETTER_SPACING, PAGER_FONT_OUTLINE_SIZE, PAGER_FONT_SIZE, PAGER_LABEL_MIN_WIDTH,
    PAGER_TEXT_OUTLINE_RGBA,
};
use dh_client_totem_spells::{
    format_page_label, generate_weathered_arrow_bgra, pack_fvector2d, page_slice_bounds, step_page,
    total_pages, unit_f32_to_u8, BgraImage, GrimoirePagerRegistry, PageFlipPlan, PagerBarWidgets,
    UeAnchors, UeBox2D, UeButtonStyle, UeConstructObjectParams, UeFString, UeFText,
    UeFontOutlineSettings, UeLinearColor, UeMargin, UeSlateBrush, UeSlateColor, UeSlateFontInfo,
    UeSlateSound, UeTArrayUsize, WeatheredArrowKind,
};

fn sample_bar(spells_page: usize, spell_list: usize) -> PagerBarWidgets {
    PagerBarWidgets {
        spells_page,
        spell_list,
        container: 0x1000_1000,
        prev_btn: 0x1000_2000,
        next_btn: 0x1000_3000,
        page_label: 0x1000_4000,
    }
}

#[test]
fn verifies_ue4_abi_struct_sizes_match_win64_engine_layouts() {
    assert_eq!(size_of::<UeFString>(), 0x10);
    assert_eq!(size_of::<UeTArrayUsize>(), 0x10);
    assert_eq!(size_of::<UeConstructObjectParams>(), 0x40);
    assert_eq!(size_of::<UeFText>(), 0x18);
    assert_eq!(size_of::<UeLinearColor>(), 0x10);
    assert_eq!(size_of::<UeSlateColor>(), 0x28);
    assert_eq!(size_of::<UeAnchors>(), 0x10);
    assert_eq!(size_of::<UeMargin>(), 0x10);

    assert_eq!(size_of::<UeBox2D>(), 0x14);
    assert_eq!(size_of::<UeSlateBrush>(), 0x88);
    assert_eq!(offset_of!(UeSlateBrush, image_size), 0x08);
    assert_eq!(offset_of!(UeSlateBrush, margin), 0x10);
    assert_eq!(offset_of!(UeSlateBrush, tint_color), 0x20);
    assert_eq!(offset_of!(UeSlateBrush, resource_object), 0x48);
    assert_eq!(offset_of!(UeSlateBrush, resource_name), 0x50);
    assert_eq!(offset_of!(UeSlateBrush, uv_region), 0x58);
    assert_eq!(offset_of!(UeSlateBrush, draw_as), 0x6C);
    assert_eq!(offset_of!(UeSlateBrush, tiling), 0x6D);
    assert_eq!(offset_of!(UeSlateBrush, mirroring), 0x6E);
    assert_eq!(offset_of!(UeSlateBrush, image_type), 0x6F);
    assert_eq!(offset_of!(UeSlateBrush, resource_proxy_ptr), 0x70);
    assert_eq!(offset_of!(UeSlateBrush, flags), 0x80);

    assert_eq!(size_of::<UeSlateSound>(), 0x18);
    assert_eq!(size_of::<UeButtonStyle>(), 0x278);
    assert_eq!(offset_of!(UeButtonStyle, normal), 0x08);
    assert_eq!(offset_of!(UeButtonStyle, hovered), 0x90);
    assert_eq!(offset_of!(UeButtonStyle, pressed), 0x118);
    assert_eq!(offset_of!(UeButtonStyle, disabled), 0x1A0);
    assert_eq!(offset_of!(UeButtonStyle, normal_padding), 0x228);
    assert_eq!(offset_of!(UeButtonStyle, pressed_padding), 0x238);
    assert_eq!(offset_of!(UeButtonStyle, pressed_slate_sound), 0x248);
    assert_eq!(offset_of!(UeButtonStyle, hovered_slate_sound), 0x260);

    assert_eq!(size_of::<UeFontOutlineSettings>(), 0x20);
    assert_eq!(offset_of!(UeFontOutlineSettings, outline_material), 0x08);
    assert_eq!(offset_of!(UeFontOutlineSettings, outline_color), 0x10);

    assert_eq!(size_of::<UeSlateFontInfo>(), 0x58);
    assert_eq!(offset_of!(UeSlateFontInfo, font_object), 0x00);
    assert_eq!(offset_of!(UeSlateFontInfo, font_material), 0x08);
    assert_eq!(offset_of!(UeSlateFontInfo, outline_settings), 0x10);
    assert_eq!(offset_of!(UeSlateFontInfo, composite_font_ptr), 0x30);
    assert_eq!(
        offset_of!(UeSlateFontInfo, composite_font_ref_controller),
        0x38
    );
    assert_eq!(offset_of!(UeSlateFontInfo, typeface_font_name), 0x40);
    assert_eq!(offset_of!(UeSlateFontInfo, size), 0x48);
    assert_eq!(offset_of!(UeSlateFontInfo, letter_spacing), 0x4C);
    assert_eq!(offset_of!(UeSlateFontInfo, font_fallback), 0x50);
}

#[test]
fn generates_borderless_centered_asymmetric_chipped_arrows() {
    assert_eq!(unit_f32_to_u8(-1.0), 0);
    assert_eq!(unit_f32_to_u8(0.0), 0);
    assert_eq!(unit_f32_to_u8(0.5), 128);
    assert_eq!(unit_f32_to_u8(1.0), 255);
    assert_eq!(unit_f32_to_u8(2.0), 255);
    assert_eq!(unit_f32_to_u8(f32::NAN), 0);

    let prev_arrow: BgraImage = generate_weathered_arrow_bgra(WeatheredArrowKind::Prev);
    let next_arrow: BgraImage = generate_weathered_arrow_bgra(WeatheredArrowKind::Next);
    assert_eq!(prev_arrow.width, PAGER_ARROW_TEX_WIDTH);
    assert_eq!(prev_arrow.height, PAGER_ARROW_TEX_HEIGHT);
    assert_eq!(
        prev_arrow.pixels_bgra.len(),
        usize::from(prev_arrow.width) * usize::from(prev_arrow.height) * 4
    );
    assert_eq!(prev_arrow.pixels_bgra.len(), next_arrow.pixels_bgra.len());
    assert_ne!(prev_arrow.pixels_bgra, next_arrow.pixels_bgra);

    let w: usize = usize::from(prev_arrow.width);
    let h: usize = usize::from(prev_arrow.height);

    // Entire 1-px outer border perimeter (including all 4 corners) must stay fully transparent
    // (zero background plate rectangle and zero chevron/shadow edge clipping).
    for img in [&prev_arrow, &next_arrow] {
        for x in 0..w {
            assert_eq!(img.pixels_bgra[x * 4 + 3], 0, "top edge alpha at x={x}");
            assert_eq!(
                img.pixels_bgra[((h - 1) * w + x) * 4 + 3],
                0,
                "bottom edge alpha at x={x}"
            );
        }
        for y in 0..h {
            assert_eq!(
                img.pixels_bgra[(y * w) * 4 + 3],
                0,
                "left edge alpha at y={y}"
            );
            assert_eq!(
                img.pixels_bgra[(y * w + (w - 1)) * 4 + 3],
                0,
                "right edge alpha at y={y}"
            );
        }
    }

    // Measure primary chevron foreground stroke (exclude dark drop shadow via luminance check)
    // to verify non-empty slender elongated proportion (`height / width` around 1.5..1.9).
    let measure_glyph = |img: &BgraImage| -> (usize, usize, usize) {
        let mut count: usize = 0;
        let mut min_x: usize = w;
        let mut max_x: usize = 0;
        let mut min_y: usize = h;
        let mut max_y: usize = 0;
        for y in 0..h {
            for x in 0..w {
                let off: usize = (y * w + x) * 4;
                let a: u8 = img.pixels_bgra[off + 3];
                let r: u8 = img.pixels_bgra[off + 2];
                if a >= 180 && r >= 80 {
                    count += 1;
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        (
            count,
            max_x.saturating_sub(min_x) + 1,
            max_y.saturating_sub(min_y) + 1,
        )
    };
    let (opaque_prev, prev_width, prev_height): (usize, usize, usize) = measure_glyph(&prev_arrow);
    let (opaque_next, next_width, next_height): (usize, usize, usize) = measure_glyph(&next_arrow);
    assert!(
        opaque_prev > 700 && opaque_prev < 2400,
        "unexpected prev slender arrow opaque pixel count: {opaque_prev}"
    );
    assert!(
        opaque_next > 700 && opaque_next < 2400,
        "unexpected next slender arrow opaque pixel count: {opaque_next}"
    );
    // Elongated vertical proportion: `height / width` between 1.50 and 1.95, filling > 80% of texture height.
    assert!(
        prev_height * 100 >= prev_width * 150 && prev_height * 100 <= prev_width * 195,
        "prev arrow aspect ratio must be slender/elongated: {prev_width}x{prev_height}"
    );
    assert!(
        next_height * 100 >= next_width * 150 && next_height * 100 <= next_width * 195,
        "next arrow aspect ratio must be slender/elongated: {next_width}x{next_height}"
    );
    assert!(
        prev_height >= h * 80 / 100 && next_height >= h * 80 / 100,
        "slender arrows should fill >=80% of 120px height: prev={prev_height}, next={next_height}"
    );

    // Asymmetric weathering chips must differ even from an exact horizontal mirror.
    let mut mirrored_prev: Vec<u8> = vec![0u8; prev_arrow.pixels_bgra.len()];
    for y in 0..h {
        for x in 0..w {
            let src: usize = (y * w + x) * 4;
            let dst: usize = (y * w + (w - 1 - x)) * 4;
            mirrored_prev[dst..dst + 4].copy_from_slice(&prev_arrow.pixels_bgra[src..src + 4]);
        }
    }
    assert_ne!(
        mirrored_prev, next_arrow.pixels_bgra,
        "Prev and Next arrows must have independent weathered chipping"
    );

    // Verify regular (non-bold) +4 page typography (45pt, dark 1px hairline outline)
    // and +2 slender borderless 48x60 arrows (96x120 exact 2x supersampled texture).
    const {
        assert!(PAGER_FONT_SIZE == 45);
        assert!(PAGER_FONT_OUTLINE_SIZE == 1);
        assert!(PAGER_FONT_LETTER_SPACING == 55);
        assert!(PAGER_LABEL_MIN_WIDTH >= 176.0);
        assert!(PAGER_ARROW_TEX_WIDTH == 96);
        assert!(PAGER_ARROW_TEX_HEIGHT == 120);
        assert!(PAGER_TEXT_OUTLINE_RGBA[0] < 0.15);
        assert!(PAGER_TEXT_OUTLINE_RGBA[1] < 0.15);
        assert!(PAGER_TEXT_OUTLINE_RGBA[2] < 0.15);
    }
    assert_eq!(PAGER_ARROW_DRAW_SIZE, [48.0, 60.0]);
}

#[test]
fn calculates_page_counts_and_five_spell_slices_accurately() {
    assert_eq!(GRIMOIRE_SPELLS_PER_PAGE, 5);

    assert_eq!(total_pages(0, 5), 1);
    assert_eq!(total_pages(1, 5), 1);
    assert_eq!(total_pages(5, 5), 1);
    assert_eq!(total_pages(6, 5), 2);
    assert_eq!(total_pages(10, 5), 2);
    assert_eq!(total_pages(11, 5), 3);
    assert_eq!(total_pages(15, 5), 3);
    assert_eq!(total_pages(16, 5), 4);
    assert_eq!(total_pages(10, 0), 1);

    assert_eq!(page_slice_bounds(0, 0, 5), 0..0);
    assert_eq!(page_slice_bounds(5, 0, 5), 0..5);
    assert_eq!(page_slice_bounds(10, 0, 5), 0..5);
    assert_eq!(page_slice_bounds(10, 1, 5), 5..10);
    assert_eq!(page_slice_bounds(10, 99, 5), 5..10);
    assert_eq!(page_slice_bounds(11, 0, 5), 0..5);
    assert_eq!(page_slice_bounds(11, 1, 5), 5..10);
    assert_eq!(page_slice_bounds(11, 2, 5), 10..11);
    assert_eq!(page_slice_bounds(11, 3, 5), 10..11);
}

#[test]
fn clamps_page_stepping_and_formats_labels_and_fvector2d() {
    assert_eq!(step_page(0, 1, -1), 0);
    assert_eq!(step_page(0, 1, 1), 0);
    assert_eq!(step_page(0, 3, -1), 0);
    assert_eq!(step_page(0, 3, 1), 1);
    assert_eq!(step_page(1, 3, 1), 2);
    assert_eq!(step_page(2, 3, 1), 2);
    assert_eq!(step_page(2, 3, -1), 1);
    assert_eq!(step_page(2, 3, -10), 0);
    assert_eq!(step_page(99, 2, 0), 1);

    assert_eq!(format_page_label(0, 0), "1 / 1");
    assert_eq!(format_page_label(0, 1), "1 / 1");
    assert_eq!(format_page_label(0, 2), "1 / 2");
    assert_eq!(format_page_label(1, 2), "2 / 2");
    assert_eq!(format_page_label(5, 3), "3 / 3");

    let packed: u64 = pack_fvector2d(0.5, -28.0);
    let x_bits: u32 = (packed & 0xFFFF_FFFF) as u32;
    let y_bits: u32 = (packed >> 32) as u32;
    assert!((f32::from_bits(x_bits) - 0.5).abs() < f32::EPSILON);
    assert!((f32::from_bits(y_bits) - (-28.0)).abs() < f32::EPSILON);
}

#[test]
fn handles_child_first_init_order_and_page_flip_lifecycle() {
    let mut reg: GrimoirePagerRegistry = GrimoirePagerRegistry::default();
    let spells_page: usize = 0x2000_0100;
    let spell_list: usize = 0x2000_0200;
    let all_spells: Vec<usize> = (1..=11).map(|i: usize| 0x3000_0000 + i * 0x10).collect();

    // Normal UE4 child-first order: PopulateSpells fires before GrimoireSpellsPage::NativeOnInitialized.
    let (page0, cur0, total0, bar0) = reg.record_spell_list(spell_list, all_spells.clone());
    assert_eq!(page0, all_spells[0..5]);
    assert_eq!(cur0, 0);
    assert_eq!(total0, 3);
    assert!(bar0.is_none());
    assert_eq!(reg.active_page_count(), 0);

    let bar: PagerBarWidgets = sample_bar(spells_page, spell_list);
    let (cur_after_reg, total_after_reg): (usize, usize) = reg.register_page_bar(bar);
    assert_eq!((cur_after_reg, total_after_reg), (0, 3));
    assert_eq!(reg.active_page_count(), 1);
    assert_eq!(reg.lookup_button(bar.prev_btn), Some((spells_page, -1)));
    assert_eq!(reg.lookup_button(bar.next_btn), Some((spells_page, 1)));
    assert_eq!(
        reg.lookup_wheel_target(spells_page),
        Some((spells_page, true))
    );
    assert_eq!(
        reg.lookup_wheel_target(spell_list),
        Some((spells_page, true))
    );

    // Page 0 -> cannot flip backward.
    assert!(reg.plan_page_flip(spells_page, -1).is_none());

    // Page 0 -> Page 1 (spells 6..10).
    let flip1: PageFlipPlan = reg.plan_page_flip(spells_page, 1).expect("flip to page 1");
    assert_eq!(flip1.current_page, 1);
    assert_eq!(flip1.total_pages, 3);
    assert_eq!(flip1.page_spells, all_spells[5..10]);

    // Page 1 -> Page 2 (spell 11 only).
    let flip2: PageFlipPlan = reg.plan_page_flip(spells_page, 1).expect("flip to page 2");
    assert_eq!(flip2.current_page, 2);
    assert_eq!(flip2.total_pages, 3);
    assert_eq!(flip2.page_spells, all_spells[10..11]);

    // Page 2 -> cannot flip forward past last page.
    assert!(reg.plan_page_flip(spells_page, 1).is_none());

    // Destructing page cleans buttons and reverse lookup without stale entries.
    reg.unregister_spells_page(spells_page);
    assert_eq!(reg.active_page_count(), 0);
    assert!(reg.lookup_button(bar.prev_btn).is_none());
    assert!(reg.lookup_button(bar.next_btn).is_none());
    assert!(reg.lookup_wheel_target(spells_page).is_none());
    assert!(reg.lookup_wheel_target(spell_list).is_none());
}

#[test]
fn handles_parent_first_init_order_and_vanilla_five_spell_single_page() {
    let mut reg: GrimoirePagerRegistry = GrimoirePagerRegistry::default();
    let spells_page: usize = 0x4000_0100;
    let spell_list: usize = 0x4000_0200;
    let bar: PagerBarWidgets = sample_bar(spells_page, spell_list);

    // Parent-first order: GrimoireSpellsPage initializes before PopulateSpells.
    assert_eq!(reg.register_page_bar(bar), (0, 1));
    assert_eq!(
        reg.lookup_wheel_target(spells_page),
        Some((spells_page, false))
    );

    let five_spells: Vec<usize> = (1..=5).map(|i: usize| 0x5000_0000 + i * 0x10).collect();
    let (slice, cur, pages, linked) = reg.record_spell_list(spell_list, five_spells.clone());
    assert_eq!(slice, five_spells);
    assert_eq!((cur, pages), (0, 1));
    assert_eq!(linked, Some(bar));
    assert_eq!(
        reg.lookup_wheel_target(spells_page),
        Some((spells_page, false))
    );
    assert!(reg.plan_page_flip(spells_page, 1).is_none());

    // Destructing spell list also removes associated page state cleanly.
    reg.unregister_spell_list(spell_list);
    assert_eq!(reg.active_page_count(), 0);
    assert!(reg.lookup_button(bar.prev_btn).is_none());
}
