/* An installed 3DS title: code at 0x100000, then read-only data, then data, each on pages of its own (makerom reads the three segments). */
OUTPUT_ARCH(arm)
ENTRY(_start)
PHDRS { code PT_LOAD FLAGS(5); rodata PT_LOAD FLAGS(4); data PT_LOAD FLAGS(6); }
SECTIONS
{
	. = 0x00100000;
	.text : {
		KEEP(*(.crt0))
		*(.text .text.* .gnu.linkonce.t.*)
		KEEP(*(.init)) KEEP(*(.fini))
		*(.glue_7 .glue_7t .vfp11_veneer .v4_bx)
		. = ALIGN(4);
	} :code
	. = ALIGN(0x1000);
	.rodata : { *(.rodata .rodata.* .gnu.linkonce.r.*) . = ALIGN(4); } :rodata
	.ARM.extab : { *(.ARM.extab*) } :rodata
	.ARM.exidx : { __exidx_start = .; *(.ARM.exidx*) __exidx_end = .; } :rodata
	.init_array : {
		__preinit_array_start = .; KEEP(*(.preinit_array)) __preinit_array_end = .;
		__init_array_start = .; KEEP(*(SORT(.init_array.*))) KEEP(*(.init_array)) __init_array_end = .;
		__fini_array_start = .; KEEP(*(.fini_array)) __fini_array_end = .;
		__tdata_lma = .; __tdata_lma_end = .;
	} :rodata
	. = ALIGN(0x1000);
	.data : { *(.data .data.* .gnu.linkonce.d.*) . = ALIGN(4); } :data
	.tdata : { *(.tdata .tdata.*) } :data
	.tbss : { *(.tbss .tbss.* .tcommon) } :data
	.bss (NOLOAD) : {
		__bss_start__ = .;
		*(.dynbss) *(.bss .bss.* .gnu.linkonce.b.*) *(COMMON)
		. = ALIGN(8); . += 8; __tls_start = .; __tls_end = .; . += 8;
		__bss_end__ = .;
	} :data
}
ASSERT(SIZEOF(.tdata) == 0 && SIZEOF(.tbss) == 0, "thread-local variables are not set up in this program")
