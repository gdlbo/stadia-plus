ENTRY(Reset_Handler)

/* Experimental Application-A image. The image is linked for XIP at the
 * application slot, while mutable data, stack and audio buffers live in RAM. */
MEMORY
{
    XIP   (rx)  : ORIGIN = 0x60040000, LENGTH = 0x007c0000
    /* Bruce configures FlexRAM as 384 KiB DTCM + 128 KiB ITCM before entering
     * the application. Match its reset vector and runtime memory contract. */
    DTCM  (rwx) : ORIGIN = 0x20000000, LENGTH = 0x0002c000
    AUDIO (rw)  : ORIGIN = 0x20201000, LENGTH = 0x00010000
}

SECTIONS
{
    . = ORIGIN(XIP);
    .vectors :
    {
        KEEP(*(.vectors))
        . = ORIGIN(XIP) + 0x400;
    } > XIP = 0x00

    .buildinfo 0x60040400 : ALIGN(4)
    {
        KEEP(*(.buildinfo))
    } > XIP = 0x00

    /* Bruce applications place Reset_Handler/code after the 0x400 BuildInfo
     * block at slot+0x500. Keeping this offset matches the bootloader's
     * application contract and the known Xbox hook image. */
    .text 0x60040500 :
    {
        /* Match the Bruce startup contract: Reset_Handler is the first
         * executable word after BuildInfo at slot+0x500. */
        KEEP(*(.text.Reset_Handler))
        *(.text*)
        *(.rodata*)
        . = ALIGN(4);
    } > XIP

    .data : ALIGN(4)
    {
        __data_start__ = .;
        *(.data*)
        . = ALIGN(4);
        __data_end__ = .;
    } > DTCM AT > XIP
    __data_load_start__ = LOADADDR(.data);

    .bss (NOLOAD) : ALIGN(4)
    {
        __bss_start__ = .;
        *(.bss*) *(COMMON)
        . = ALIGN(4);
        __bss_end__ = .;
    } > DTCM

    .audio_buffers (NOLOAD) : ALIGN(32)
    {
        *(.audio_buffers*)
    } > AUDIO

    /* The image runs freestanding without unwind tables. Leaving orphan
     * .ARM.exidx sections after the fixed IVT extends the binary past 1 MiB. */
    /DISCARD/ : { *(.ARM.exidx*) *(.ARM.extab*) }

    /* The IVT is an XIP object. Do not let the location counter inherit the
     * separate AUDIO/DTCM address space when calculating its VMA. */
    /* Bruce's application IVT is trailing at slot+0xff000. The bootloader
     * follows vector word 7 to this location and validates the whole span. */
    __ivt = ORIGIN(XIP) + 0x000ff000;
    .ivt __ivt :
    {
        KEEP(*(.ivt))
        KEEP(*(.boot_data))
        /* Keep the section end at the 1 MiB payload boundary. ALIGN() here
         * rounds the section-relative offset and can append an extra page
         * after the 8-byte IVT/boot-data pair. */
        . = 0x1000;
    } > XIP

    /* Bruce reserves the top 4 KiB of its 384 KiB DTCM image for MSP. */
    _estack = 0x2002b828;
    __image_end__ = .;
    ASSERT(__bss_end__ < _estack - 0x4000, "NOR DTCM data leaves insufficient stack")
    ASSERT(__image_end__ < ORIGIN(XIP) + LENGTH(XIP), "NOR application slot overflow")
}
