/* AArch64 Linux. fd 3 is a private shared control page. No libc.
 * The fixed-PC tests require spin..done. The optional page writer
 * runs only with the v7 EL0 cut, which has no PC signature. */
.text
.global _start
_start:
    mov x0, #0
    mov x1, #4096
    mov x2, #3                  // PROT_READ | PROT_WRITE
    mov x3, #1                  // MAP_SHARED
    mov x4, #3
    mov x5, #0
    mov x8, #222                // mmap
    svc #0
    tbnz x0, #63, fail
    mov x9, x0
    add x10, x9, #16
    mov x11, x10
.macro pairs op
.irp n,0,2,4,6,8,10,12,14,16,18,20,22,24,26,28,30
    pair \op, \n, %(\n+1)
.endr
.endm
.altmacro
.macro pair op, lo, hi
    \op q\lo, q\hi, [x11], #32
.endm
    pairs ldp
    mov x1, #0x400000
    msr fpcr, x1
    mov x1, #0x8000000
    add x1, x1, #1
    msr fpsr, x1
    umov x3, v0.d[0]
    umov x4, v0.d[1]
    mov w2, #'R'
#ifdef AOS_DIRTY_PAGES
    b allocate_pages
#else
    stlrb w2, [x9]
    b spin
#endif
    .org 256
spin:
    ldarb w1, [x9]
    cmp w1, w2
    b.eq spin
done:
    cmp w1, #'X'
    b.ne save
    eor v31.16b, v31.16b, v31.16b
save:
    mov x11, x10
    pairs stp
    mrs x5, fpcr
    mrs x6, fpsr
    stp x5, x6, [x11]
    mov x0, #1
    mov x1, x10
    mov x2, #528
    mov x8, #64                 // write
    svc #0
    cmp x0, #528
    cset w0, ne
    b exit
fail:
    mov x0, #2
exit:
    mov x8, #93
    svc #0
#ifdef AOS_DIRTY_PAGES
allocate_pages:
    mov x0, #0
    mov x1, #0x1000000
    mov x2, #3
    mov x3, #0x22               // MAP_PRIVATE | MAP_ANONYMOUS
    mov x4, #-1
    mov x5, #0
    mov x8, #222
    svc #0
    tbnz x0, #63, fail
    mov x12, x0
    umov x3, v0.d[0]
    umov x4, v0.d[1]
    mov w2, #'R'
    mov x15, #0
next_generation:
    add x15, x15, #1
    mov x13, x12
    mov x14, #0
write_page:
    // Check the previous value before overwriting it, including the
    // unvisited suffix of a generation interrupted by migration.
    cmp x15, #1
    b.eq initialize_page
    ldp x5, x6, [x13]
    cmp x5, x3
    ccmp x6, x4, #0, eq
    b.ne fail
    ldp x5, x6, [x13, #16]
    add x6, x6, #1
    cmp x5, x14
    ccmp x6, x15, #0, eq
    b.ne fail
initialize_page:
    stp x3, x4, [x13]
    stp x14, x15, [x13, #16]
    add x13, x13, #4096
    add x14, x14, #1
    cmp x14, #4096
    b.ne write_page
    cmp x15, #1
    b.ne check_signal
    stlrb w2, [x9]              // Ready only after all pages exist.
check_signal:
    ldarb w1, [x9]
    cmp w1, w2
    b.eq next_generation
    // Check the last completed generation before returning FP state.
    mov x13, x12
    mov x14, #0
check_page:
    ldp x5, x6, [x13]
    cmp x5, x3
    ccmp x6, x4, #0, eq
    b.ne fail
    ldp x5, x6, [x13, #16]
    cmp x5, x14
    ccmp x6, x15, #0, eq
    b.ne fail
    add x13, x13, #4096
    add x14, x14, #1
    cmp x14, #4096
    b.ne check_page
    b done
#endif
