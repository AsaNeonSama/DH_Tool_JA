.globl dh_voice_cli_proxy_x3daudio_calculate
dh_voice_cli_proxy_x3daudio_calculate:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 0]
    test rax, rax
    jz 2f
    jmp rax
2:
    xor eax, eax
    jmp dh_voice_cli_x3daudio_lazy_resolve_common
.globl dh_voice_cli_proxy_x3daudio_initialize
dh_voice_cli_proxy_x3daudio_initialize:
    lea rax, [rip + {targets}]
    mov rax, qword ptr [rax + 8]
    test rax, rax
    jz 2f
    jmp rax
2:
    mov eax, 1
    jmp dh_voice_cli_x3daudio_lazy_resolve_common
dh_voice_cli_x3daudio_lazy_resolve_common:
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
    jmp rax
