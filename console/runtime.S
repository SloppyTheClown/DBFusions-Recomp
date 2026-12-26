@ From a hooked function of the game into a C override and back, and from there into the game's functions (README.md).
@ Context offsets: overrides.h.
    .syntax unified
    .arm
    .section .text.runtime, "ax"

@ Room between the game's stack and ours. Overrides open frames right below the game's sp (at most 0x98 bytes, mods/uncensored).
    .equ GAP, 0x100
    .equ CONTEXT_SIZE, 0x90

@ A hook's stub (hooks.S) has put r12 at [sp - GAP], taken GAP off sp and loaded r12 with the override's address.
    .global console_enter
console_enter:
    sub     sp, sp, #CONTEXT_SIZE
    stmia   sp, {r0-r11}
    ldr     r0, [sp, #CONTEXT_SIZE]
    add     r1, sp, #(CONTEXT_SIZE + GAP)
    str     r0, [sp, #0x30]
    str     r1, [sp, #0x34]
    str     lr, [sp, #0x38]
    mrs     r2, cpsr
    vmrs    r3, fpscr
    str     r2, [sp, #0x44]
    str     r3, [sp, #0x48]
    add     r3, sp, #0x50
    vstmia  r3, {d0-d7}
    mov     r0, sp
    mov     r1, r12
    bl      console_run             @ (context, override): where to go on
    ldr     r1, [sp, #0x34]
    str     r0, [r1, #-4]           @ in the gap, read last
    add     r3, sp, #0x50
    vldmia  r3, {d0-d7}
    ldr     r3, [sp, #0x48]
    ldr     r2, [sp, #0x44]
    vmsr    fpscr, r3
    msr     cpsr_f, r2
    ldr     lr, [sp, #0x38]
    ldmia   sp, {r0-r12}
    ldr     sp, [sp, #0x34]
    ldr     pc, [sp, #-4]

@ console_call(context, function): calls a function of the game with the context's registers. Its stack arguments are copied, because
@ our own frames are between the context's sp and the real one.
    .global console_call
console_call:
    push    {r4-r10, lr}
    mov     r4, r0
    mov     r12, r1
    sub     sp, sp, #0x40
    ldr     r10, [r4, #0x34]
    mov     lr, sp
    ldmia   r10!, {r0-r3, r5-r8}
    stmia   lr!, {r0-r3, r5-r8}
    ldmia   r10!, {r0-r3, r5-r8}
    stmia   lr!, {r0-r3, r5-r8}
    add     r3, r4, #0x50
    vldmia  r3, {d0-d7}
    ldmia   r4, {r0-r3}
    blx     r12
    stmia   r4, {r0-r3}
    add     r3, r4, #0x50
    vstmia  r3, {d0-d7}
    ldr     r0, [r4, #0x38]         @ the overrides compare it with the return address they had set
    add     sp, sp, #0x40
    pop     {r4-r10, pc}
