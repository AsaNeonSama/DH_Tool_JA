use std::ffi::c_void;

use crate::consts::ue4::{USER_SPACE_MAX_ADDR, USER_SPACE_MIN_ADDR};

/// Returns `true` if `addr` lies within canonical Windows x86-64 user-mode virtual address space
/// (`0x1_0000..=0x0000_7FFF_FFFF_FFFF`) and satisfies `align` (when `align > 1`).
#[must_use]
pub fn is_plausible_user_addr(addr: usize, align: usize) -> bool {
    if !(USER_SPACE_MIN_ADDR..=USER_SPACE_MAX_ADDR).contains(&addr) {
        return false;
    }
    if align <= 1 {
        return true;
    }
    align.is_power_of_two() && addr.is_multiple_of(align)
}

/// Typed pointer convenience wrapper over [`is_plausible_user_addr`].
#[must_use]
pub fn is_plausible_user_ptr<T>(ptr: *const T, align: usize) -> bool {
    is_plausible_user_addr(ptr as usize, align)
}

/// Computes `base_ptr + offset` with overflow checking and validates that BOTH `base_ptr` and the
/// resulting member address are valid canonical user-space addresses with alignment `align`.
#[must_use]
pub fn checked_member_addr(base_ptr: *const c_void, offset: usize, align: usize) -> Option<usize> {
    let base: usize = base_ptr as usize;
    if !is_plausible_user_addr(base, 1) {
        return None;
    }
    let member_addr: usize = base.checked_add(offset)?;
    if is_plausible_user_addr(member_addr, align) {
        Some(member_addr)
    } else {
        None
    }
}

/// Reads an aligned pointer field at `base_ptr + offset`, returning null if either the source
/// field address or the loaded pointer fails user-space validation.
///
/// # Safety
/// `base_ptr` must be null or point to a live UE4 object whose field at `offset` holds a pointer.
pub(crate) unsafe fn read_user_ptr(base_ptr: *const c_void, offset: usize) -> *mut c_void {
    let Some(field_addr): Option<usize> =
        checked_member_addr(base_ptr, offset, std::mem::align_of::<*mut c_void>())
    else {
        return std::ptr::null_mut();
    };
    // SAFETY: `field_addr` is verified aligned inside canonical user-mode address space.
    let val: *mut c_void = unsafe { *(field_addr as *const *mut c_void) };
    if is_plausible_user_ptr(val, 1) {
        val
    } else {
        std::ptr::null_mut()
    }
}

/// Reads a `u8` field at `base_ptr + offset` after verifying user-space address bounds.
///
/// # Safety
/// `base_ptr` must be null or point to a live UE4 object whose field at `offset` holds a `u8`.
pub(crate) unsafe fn read_u8_at(base_ptr: *const c_void, offset: usize) -> Option<u8> {
    let field_addr: usize = checked_member_addr(base_ptr, offset, 1)?;
    // SAFETY: `field_addr` is verified inside canonical user-mode address space.
    Some(unsafe { *(field_addr as *const u8) })
}

/// Writes a `u8` field at `base_ptr + offset` after verifying user-space address bounds.
///
/// # Safety
/// `base_ptr` must be null or point to a live writable UE4 object whose field at `offset` is a `u8`.
pub(crate) unsafe fn write_u8_at(base_ptr: *mut c_void, offset: usize, value: u8) -> bool {
    let Some(field_addr): Option<usize> = checked_member_addr(base_ptr, offset, 1) else {
        return false;
    };
    // SAFETY: `field_addr` is verified inside canonical user-mode address space.
    unsafe {
        *(field_addr as *mut u8) = value;
    }
    true
}

/// Reads an aligned `u32` field at `base_ptr + offset` after verifying user-space address bounds.
///
/// # Safety
/// `base_ptr` must be null or point to a live UE4 object whose field at `offset` holds a `u32`.
pub(crate) unsafe fn read_u32_at(base_ptr: *const c_void, offset: usize) -> Option<u32> {
    let field_addr: usize = checked_member_addr(base_ptr, offset, std::mem::align_of::<u32>())?;
    // SAFETY: `field_addr` is verified aligned inside canonical user-mode address space.
    Some(unsafe { *(field_addr as *const u32) })
}

/// Reads an aligned `i32` field at `base_ptr + offset` after verifying user-space address bounds.
///
/// # Safety
/// `base_ptr` must be null or point to a live UE4 object whose field at `offset` holds an `i32`.
pub(crate) unsafe fn read_i32_at(base_ptr: *const c_void, offset: usize) -> Option<i32> {
    let field_addr: usize = checked_member_addr(base_ptr, offset, std::mem::align_of::<i32>())?;
    // SAFETY: `field_addr` is verified aligned inside canonical user-mode address space.
    Some(unsafe { *(field_addr as *const i32) })
}

/// Reads an aligned `usize` field at `base_ptr + offset` after verifying user-space address bounds.
///
/// # Safety
/// `base_ptr` must be null or point to a live UE4 object whose field at `offset` holds a `usize`.
pub(crate) unsafe fn read_usize_at(base_ptr: *const c_void, offset: usize) -> Option<usize> {
    let field_addr: usize = checked_member_addr(base_ptr, offset, std::mem::align_of::<usize>())?;
    // SAFETY: `field_addr` is verified aligned inside canonical user-mode address space.
    Some(unsafe { *(field_addr as *const usize) })
}

/// Reads an aligned `f32` field at `base_ptr + offset` after verifying user-space address bounds.
///
/// # Safety
/// `base_ptr` must be null or point to a live UE4 object whose field at `offset` holds an `f32`.
pub(crate) unsafe fn read_f32_at(base_ptr: *const c_void, offset: usize) -> Option<f32> {
    let field_addr: usize = checked_member_addr(base_ptr, offset, std::mem::align_of::<f32>())?;
    // SAFETY: `field_addr` is verified aligned inside canonical user-mode address space.
    Some(unsafe { *(field_addr as *const f32) })
}

/// Reads a C++ virtual function pointer from `obj->vtable[byte_offset / 8]`, validating `obj`,
/// `vtable`, the slot address, and the resolved target code address against user-space bounds.
///
/// # Safety
/// `obj` must be null or point to a live polymorphic C++ object with a valid vtable at `+0x00`.
pub(crate) unsafe fn read_vtable_slot(obj: *const c_void, byte_offset: usize) -> Option<usize> {
    // SAFETY: Caller guarantees `obj` is null or a live polymorphic C++ object with vtable at `+0x00`.
    let vtable_ptr: *mut c_void = unsafe { read_user_ptr(obj, 0) };
    if !is_plausible_user_ptr(vtable_ptr, std::mem::align_of::<usize>()) {
        return None;
    }
    // SAFETY: `vtable_ptr` is verified aligned in user space; `byte_offset` is a verified slot offset.
    let fn_addr: usize = unsafe { read_usize_at(vtable_ptr, byte_offset) }?;
    if is_plausible_user_addr(fn_addr, 1) {
        Some(fn_addr)
    } else {
        None
    }
}
