/* AArch64 Linux. fd 3 is a private shared control page. No libc.
 * The only instruction stream acceptable at the cut is spin..done.
 * No system call or register reload takes place inside that interval. */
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
    stlrb w2, [x9]
    b spin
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
