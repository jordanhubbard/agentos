
_build/qemu_virt_aarch64/child_spawn_parent.o:	file format elf64-littleaarch64

Disassembly of section .text:

0000000000004fc4 <timed_status>:
    4fc4: a9bf7bfd     	stp	x29, x30, [sp, #-0x10]!
    4fc8: 910003fd     	mov	x29, sp
    4fcc: 39402008     	ldrb	w8, [x0, #0x8]
    4fd0: 39402409     	ldrb	w9, [x0, #0x9]
    4fd4: 5280008d     	mov	w13, #0x4               // =4
    4fd8: 3940280a     	ldrb	w10, [x0, #0xa]
    4fdc: 39402c0b     	ldrb	w11, [x0, #0xb]
    4fe0: 528a0101     	mov	w1, #0x5008             // =20488
    4fe4: aa092108     	orr	x8, x8, x9, lsl #8
    4fe8: 90000009     	adrp	x9, 0x4000 <run_generation+0x2c04>
    4fec: aa1f03e5     	mov	x5, xzr
    4ff0: f940012c     	ldr	x12, [x9]
    4ff4: 528400a2     	mov	w2, #0x2005             // =8197
    4ff8: 52800083     	mov	w3, #0x4                // =4
    4ffc: aa0a4108     	orr	x8, x8, x10, lsl #16
    5000: 528400aa     	mov	w10, #0x2005            // =8197
    5004: 72a04001     	movk	w1, #0x200, lsl #16
    5008: f900058a     	str	x10, [x12, #0x8]
    500c: aa1f03e6     	mov	x6, xzr
    5010: 92800007     	mov	x7, #-0x1               // =-1
    5014: aa0b6104     	orr	x4, x8, x11, lsl #24
    5018: f900098d     	str	x13, [x12, #0x10]
    501c: 90000008     	adrp	x8, 0x5000 <timed_status+0x3c>
    5020: f9000d84     	str	x4, [x12, #0x18]
    5024: f900119f     	str	xzr, [x12, #0x20]
    5028: f900159f     	str	xzr, [x12, #0x28]
    502c: f900199f     	str	xzr, [x12, #0x30]
    5030: f9001d9f     	str	xzr, [x12, #0x38]
    5034: f900219f     	str	xzr, [x12, #0x40]
    5038: f9400100     	ldr	x0, [x8]
    503c: d4000001     	svc	#0
    5040: d347202a     	ubfx	x10, x1, #7, #2
    5044: d3492c2b     	ubfx	x11, x1, #9, #3
    5048: 9240182c     	and	x12, x1, #0x7f
    504c: f9400128     	ldr	x8, [x9]
    5050: d34cfc29     	lsr	x9, x1, #12
    5054: aa0a016a     	orr	x10, x11, x10
    5058: f100219f     	cmp	x12, #0x8
    505c: fa400940     	ccmp	x10, #0x0, #0x0, eq
    5060: a9008d02     	stp	x2, x3, [x8, #0x8]
    5064: fa420120     	ccmp	x9, x2, #0x0, eq
    5068: a9019504     	stp	x4, x5, [x8, #0x18]
    506c: 54000441     	b.ne	0x50f4 <timed_status+0x130>
    5070: a943250a     	ldp	x10, x9, [x8, #0x30]
    5074: f940210b     	ldr	x11, [x8, #0x40]
    5078: aa0a0129     	orr	x9, x9, x10
    507c: aa0b0129     	orr	x9, x9, x11
    5080: b50003a9     	cbnz	x9, 0x50f4 <timed_status+0x130>
    5084: f9401508     	ldr	x8, [x8, #0x28]
    5088: f100105f     	cmp	x2, #0x4
    508c: 54000200     	b.eq	0x50cc <timed_status+0x108>
    5090: b5000322     	cbnz	x2, 0x50f4 <timed_status+0x130>
    5094: f100507f     	cmp	x3, #0x14
    5098: 540002e1     	b.ne	0x50f4 <timed_status+0x130>
    509c: 350002c4     	cbnz	w4, 0x50f4 <timed_status+0x130>
    50a0: d360fd09     	lsr	x9, x8, #32
    50a4: b5000289     	cbnz	x9, 0x50f4 <timed_status+0x130>
    50a8: d2d84009     	mov	x9, #0xc20000000000     // =213305255788544
    50ac: f2e00029     	movk	x9, #0x1, lsl #48
    50b0: eb09009f     	cmp	x4, x9
    50b4: 54000061     	b.ne	0x50c0 <timed_status+0xfc>
    50b8: aa050108     	orr	x8, x8, x5
    50bc: b4000148     	cbz	x8, 0x50e4 <timed_status+0x120>
    50c0: 90000000     	adrp	x0, 0x5000 <timed_status+0x3c>
    50c4: 91000000     	add	x0, x0, #0x0
    50c8: 94000000     	bl	0x50c8 <timed_status+0x104>
    50cc: f100107f     	cmp	x3, #0x4
    50d0: 54000121     	b.ne	0x50f4 <timed_status+0x130>
    50d4: f1000c9f     	cmp	x4, #0x3
    50d8: 540000e1     	b.ne	0x50f4 <timed_status+0x130>
    50dc: aa050108     	orr	x8, x8, x5
    50e0: b50000a8     	cbnz	x8, 0x50f4 <timed_status+0x130>
    50e4: aa038040     	orr	x0, x2, x3, lsl #32
    50e8: aa0403e1     	mov	x1, x4
    50ec: a8c17bfd     	ldp	x29, x30, [sp], #0x10
    50f0: d65f03c0     	ret
    50f4: 90000000     	adrp	x0, 0x5000 <timed_status+0x3c>
    50f8: 91000000     	add	x0, x0, #0x0
    50fc: 94000000     	bl	0x50fc <timed_status+0x138>
