/*
 * guest_vmm_secondary.ld - high-address linker script for a secondary VMM.
 *
 * The raw root task currently gives the VMM host thread and guest VCPU the
 * same VSpace. Keep the VMM ELF out of the guest's low MMIO and direct-boot
 * layout so the selected guest can own its expected IPA ranges.
 */

PHDRS
{
    text PT_LOAD;
    data PT_LOAD;
}

ENTRY(_start);

SECTIONS
{
    /* 64 MiB for Linux kernels as well as the smaller FreeBSD payload.
     * Stay disjoint from block DMA (0x22000000), network (0x26000000),
     * block queues (0x28000000), serial queues and guest HVA (0x80000000). */
    . = 0x34000000;

    .text :
    {
        _text = .;
        *(.text.start)
        *(.text*)
        *(.rodata)
        _text_end = .;
    } :text

    . = ALIGN(0x1000);

    .init_array :
    {
        PROVIDE(__init_array_start = .);
        KEEP (*(SORT(.init_array.*)))
        KEEP (*(.init_array*))
        PROVIDE(__init_array_end = .);
    } :data

    .data.rel.ro :
    {
        . = ALIGN(8);
        __data_rel_ro_start = .;
        *(.data.rel.ro.local*) *(.data.rel.ro*) *(.data.rel*)
        __data_rel_ro_end = .;
        . = ALIGN(8);
    } :data

    .data :
    {
        _data = .;
        *(.data)
        . = ALIGN(8);
        __global_pointer$ = . + 0x800;
        *(.srodata)
        *(.sdata)
        _data_end = .;
    } :data

    .bss :
    {
        _bss = .;
        *(.sbss)
        *(.bss)
        *(.bss*)
        *(COMMON)
        . = ALIGN(4);
        _bss_end = .;
    } :data

    . = ALIGN(0x1000);
    .ipc_buffer (NOLOAD): {
        __sel4_ipc_buffer_obj = .;
    } :NONE

    ASSERT(. <= 0x38000000,
           "secondary guest VMM image exceeds its reserved host virtual-address window")
}
