@ Start of the program, in place of devkitARM's 3dsx_crt0: clears the zeroed memory, lets libctru set up, calls main.
	.section .crt0, "ax"
	.arm
	.global _start
_start:
	mov	r4, lr
	ldr	r0, =__bss_start__
	ldr	r1, =__bss_end__
	mov	r2, #0
1:	cmp	r0, r1
	strlo	r2, [r0], #4
	blo	1b
	mov	r0, r4
	bl	initSystem
	mov	r0, #0
	mov	r1, #0
	bl	main
	b	__ctru_exit
	.ltorg

	.data
	.align 2
	.global __service_ptr, __apt_appid, __system_arglist, __system_runflags
__service_ptr:		.word 0		@ 0 = an installed title, not started by the Homebrew Launcher
__apt_appid:		.word 0x300
__system_arglist:	.word 0
__system_runflags:	.word 0
