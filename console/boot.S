@ Runs before anything of the game's. Our code is in pages the exheader calls data (the only section that can grow), and data can't be
@ run, so the process gives itself the right to. Then the game's start goes on.
@ This part is in the unused end of the game's own code page.
    .syntax unified
    .arm
    .section .text.boot, "ax"
    .global console_boot
console_boot:
    push    {r0-r5, r12, lr}
    ldr     r1, =0xFFFF8001         @ this process
    svc     0x35                    @ GetProcessId: r1 = id
    svc     0x33                    @ OpenProcess: r1 = a real handle, the next call does not take 0xFFFF8001
    cmp     r0, #0
    blt     failed
    mov     r0, r1
    push    {r0, r1}
    ldr     r1, =payload_start
    mov     r2, r1
    ldr     r3, =payload_size
    mov     r4, #6                  @ change the permission
    mov     r5, #7                  @ to read, write and run
    svc     0x70                    @ ControlProcessMemory
    cmp     r0, #0
    blt     failed
    pop     {r0, r1}
    svc     0x23                    @ CloseHandle
    pop     {r0-r5, r12, lr}
    ldr     pc, =0x100024           @ what the first instruction of the game calls: zeroes its memory, returns to the caller
failed:
    mov     r0, #1                  @ Luma3DS shows an error screen, better than running into code that may not run
    svc     0x3C
    b       failed
    .ltorg
