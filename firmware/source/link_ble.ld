ENTRY(Reset_Handler)
MEMORY {
    DTCM (rwx) : ORIGIN = 0x20000000, LENGTH = 128K
    AUDIO (rw) : ORIGIN = 0x20201000, LENGTH = 64K
}
SECTIONS {
    .vectors 0x20000000 : { KEEP(*(.vectors)) . = 0x400; } > DTCM =0x00
    .ivt 0x20000400 : { KEEP(*(.ivt)) KEEP(*(.boot_data)) . = 0x400; } > DTCM =0x00
    .text 0x20000800 : { *(.text*) *(.rodata*) } > DTCM
    .data : { *(.data*) } > DTCM
    .bss (NOLOAD) : { __bss_start__ = .; *(.bss*) *(COMMON) __bss_end__ = .; } > DTCM
    .audio_buffers (NOLOAD) : { *(.audio_buffers*) } > AUDIO
    _estack = ORIGIN(DTCM) + LENGTH(DTCM) - 16;
    /* A7 diagnostics move to 20212000; reserve 8 KiB for the DTCM stack. */
    ASSERT(__bss_end__ <= 0x2001E000, "DTCM overlaps 8 KiB stack reserve")
    ASSERT(SIZEOF(.audio_buffers) <= LENGTH(AUDIO), "audio OCRAM overflow")
}
