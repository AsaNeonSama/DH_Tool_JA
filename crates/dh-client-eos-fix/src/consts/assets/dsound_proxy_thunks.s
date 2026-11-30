// Naked x86-64 tail-jump thunks for all 12 `dsound.dll` exports (`@1..=@12`).
// Fast path jumps directly through `DH_DSOUND_TARGETS[index]` without touching the stack or any
// argument registers (`rcx`, `rdx`, `r8`, `r9`, `xmm0..xmm3`, stack args).
// Cold path preserves all volatile argument registers, invokes `dh_resolve_dsound_export(index)`,
// restores them, guards against a null pointer via `dh_missing_dsound_export`, and tail-jumps to the target.

.globl dh_proxy_direct_sound_create
dh_proxy_direct_sound_create:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 0]
    test rax, rax
    jz 2f
    jmp rax
2:
    xor eax, eax
    jmp dh_dsound_lazy_resolve_common

.globl dh_proxy_direct_sound_enumerate_a
dh_proxy_direct_sound_enumerate_a:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 8]
    test rax, rax
    jz 2f
    jmp rax
2:
    mov eax, 1
    jmp dh_dsound_lazy_resolve_common

.globl dh_proxy_direct_sound_enumerate_w
dh_proxy_direct_sound_enumerate_w:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 16]
    test rax, rax
    jz 2f
    jmp rax
2:
    mov eax, 2
    jmp dh_dsound_lazy_resolve_common

.globl dh_proxy_dll_can_unload_now
dh_proxy_dll_can_unload_now:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 24]
    test rax, rax
    jz 2f
    jmp rax
2:
    mov eax, 3
    jmp dh_dsound_lazy_resolve_common

.globl dh_proxy_dll_get_class_object
dh_proxy_dll_get_class_object:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 32]
    test rax, rax
    jz 2f
    jmp rax
2:
    mov eax, 4
    jmp dh_dsound_lazy_resolve_common

.globl dh_proxy_direct_sound_capture_create
dh_proxy_direct_sound_capture_create:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 40]
    test rax, rax
    jz 2f
    jmp rax
2:
    mov eax, 5
    jmp dh_dsound_lazy_resolve_common

.globl dh_proxy_direct_sound_capture_enumerate_a
dh_proxy_direct_sound_capture_enumerate_a:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 48]
    test rax, rax
    jz 2f
    jmp rax
2:
    mov eax, 6
    jmp dh_dsound_lazy_resolve_common

.globl dh_proxy_direct_sound_capture_enumerate_w
dh_proxy_direct_sound_capture_enumerate_w:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 56]
    test rax, rax
    jz 2f
    jmp rax
2:
    mov eax, 7
    jmp dh_dsound_lazy_resolve_common

.globl dh_proxy_get_device_id
dh_proxy_get_device_id:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 64]
    test rax, rax
    jz 2f
    jmp rax
2:
    mov eax, 8
    jmp dh_dsound_lazy_resolve_common

.globl dh_proxy_direct_sound_full_duplex_create
dh_proxy_direct_sound_full_duplex_create:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 72]
    test rax, rax
    jz 2f
    jmp rax
2:
    mov eax, 9
    jmp dh_dsound_lazy_resolve_common

.globl dh_proxy_direct_sound_create8
dh_proxy_direct_sound_create8:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 80]
    test rax, rax
    jz 2f
    jmp rax
2:
    mov eax, 10
    jmp dh_dsound_lazy_resolve_common

.globl dh_proxy_direct_sound_capture_create8
dh_proxy_direct_sound_capture_create8:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 88]
    test rax, rax
    jz 2f
    jmp rax
2:
    mov eax, 11
    jmp dh_dsound_lazy_resolve_common

dh_dsound_lazy_resolve_common:
    push rcx
    push rdx
    push r8
    push r9
    sub rsp, 0x68
    movups xmmword ptr [rsp + 0x20], xmm0
    movups xmmword ptr [rsp + 0x30], xmm1
    movups xmmword ptr [rsp + 0x40], xmm2
    movups xmmword ptr [rsp + 0x50], xmm3
    mov ecx, eax
    call {resolver}
    movups xmm0, xmmword ptr [rsp + 0x20]
    movups xmm1, xmmword ptr [rsp + 0x30]
    movups xmm2, xmmword ptr [rsp + 0x40]
    movups xmm3, xmmword ptr [rsp + 0x50]
    add rsp, 0x68
    pop r9
    pop r8
    pop rdx
    pop rcx
    test rax, rax
    jnz 3f
    lea rax, [rip + {missing}]
3:
    jmp rax
