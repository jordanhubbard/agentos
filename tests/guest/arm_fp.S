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
#ifdef AOS_IRQ_LOAD
    ldr x12, [sp]
    cmp x12, #2
    b.eq timer_worker
#endif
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
#elif defined(AOS_CLOCK_SAMPLE)
    b clock_start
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
#if defined(AOS_DIRTY_PAGES) || defined(AOS_TIMER_PAGES)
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
#ifdef AOS_TIMER_PAGES
    b timer_loop
#endif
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
#ifdef AOS_TIMER_PAGES
    b publish_tick
#else
    cmp x15, #1
    b.ne check_signal
    stlrb w2, [x9]              // Ready only after all pages exist.
check_signal:
    ldarb w1, [x9]
    cmp w1, w2
    b.eq next_generation
#endif
verify_generation:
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
#ifdef AOS_TIMER_PAGES
    mov x0, #0
    b exit
#else
    b done
#endif
#endif
#ifdef AOS_CLOCK_SAMPLE
clock_start:
    mov x25, #0                 // post-signal samples remaining
    sub sp, sp, #16
    mov x12, #0                 // first timestamp
    mov x13, #0                 // most recent timestamp
    mov x14, #0                 // sample count
    mov x15, #0                 // largest forward interval
    mov x16, #0                 // regressions
    movz x7, #0xca00
    movk x7, #0x3b9a, lsl #16  // nanoseconds per second
sample_clock:
    mov x0, #1                  // CLOCK_MONOTONIC
    mov x1, sp
    mov x8, #113                // clock_gettime
    svc #0
    cbnz x0, fail
    ldp x5, x6, [sp]
    madd x5, x5, x7, x6
    cbnz x14, interval
    mov x12, x5
    mov x13, x5
interval:
    subs x6, x5, x13
    cinc x16, x16, lo
    csel x6, x6, xzr, hs
    cmp x6, x15
    csel x15, x6, x15, hi
    mov x13, x5
    add x14, x14, #1
    cmp x14, #256
    b.lo delay
    b.ne poll_clock
    bl publish_clock
    stlrb w2, [x9]
delay:
#ifdef AOS_CLOCK_PACED
    mov x6, #65536             // more EL0 work between clock syscalls
#else
    mov x6, #8192
#endif
1:  subs x6, x6, #1
    b.ne 1b
    b sample_clock
poll_clock:
    cbnz x25, drain_clock
    ldarb w1, [x9]
    cmp w1, w2
    b.eq delay
    mov w26, w1
    mov x25, #256
    b delay
drain_clock:
    subs x25, x25, #1
    b.ne delay
    mov w1, w26
    bl publish_clock
    b done

// Immutable from ready until the host signals completion. The host
// waits for exit before reading the replacement snapshot.
publish_clock:
    add x17, x9, #640
    stp x12, x13, [x17]
    stp x14, x15, [x17, #16]
    str x16, [x17, #32]
    add x19, x9, #1024
    mov x20, #5
2:  ldr x21, [x17], #8
    mov x22, #16
3:  ror x21, x21, #60
    and w23, w21, #15
    cmp w23, #10
    add w23, w23, #48
    add w24, w23, #39
    csel w23, w24, w23, hs
    strb w23, [x19], #1
    subs x22, x22, #1
    b.ne 3b
    subs x20, x20, #1
    b.ne 2b
    ret
#endif

#ifdef AOS_IRQ_LOAD
// Separate Linux process. One byte per successful 250 us nanosleep.
// The control byte belongs to the FP witness. Only observe it here.
timer_worker:
    sub sp, sp, #16
    mov x12, #0xd090
    movk x12, #3, lsl #16
    stp xzr, x12, [sp]
    mov x27, #0x100000
#ifdef AOS_TIMER_PAGES
    ldr q0, [x9, #16]
    b allocate_pages
#endif
timer_loop:
    ldarb w26, [x9]
    cmp w26, #'R'
    b.ne timer_done
    mov x0, sp
    mov x1, #0
    mov x8, #101
    svc #0
    cbnz x0, fail
#ifdef AOS_TIMER_PAGES
    b next_generation          // Publish only fully checked and written passes.
publish_tick:
#endif
    mov x0, #1
    mov x1, x9
    mov x2, #1
    mov x8, #64
    svc #0
    cmp x0, #1
    b.ne fail
    subs x27, x27, #1
    b.ne timer_loop
    b fail
timer_done:
#ifdef AOS_TIMER_PAGES
    cbz x15, fail
    b verify_generation
#else
    mov x0, #0
    b exit
#endif
#endif
