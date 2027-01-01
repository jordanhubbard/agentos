
_build/qemu_virt_aarch64/child_spawn_parent.o:	file format elf64-littleaarch64

Disassembly of section .text:

0000000000004ff8 <timed_status>:
    4ff8: d100c3ff     	sub	sp, sp, #0x30
    4ffc: a9027bfd     	stp	x29, x30, [sp, #0x20]
    5000: 910083fd     	add	x29, sp, #0x20
    5004: 6f00e400     	movi	v0.2d, #0000000000000000
    5008: 90000009     	adrp	x9, 0x5000 <timed_status+0x8>
    500c: 3940200a     	ldrb	w10, [x0, #0x8]
    5010: 3940240b     	ldrb	w11, [x0, #0x9]
    5014: 3940280c     	ldrb	w12, [x0, #0xa]
    5018: 39402c0d     	ldrb	w13, [x0, #0xb]
    501c: f940012e     	ldr	x14, [x9]
    5020: aa0103e8     	mov	x8, x1
    5024: 528a0101     	mov	w1, #0x5008             // =20488
    5028: aa0b214a     	orr	x10, x10, x11, lsl #8
    502c: 528400a2     	mov	w2, #0x2005             // =8197
    5030: 52800083     	mov	w3, #0x4                // =4
    5034: 3d8007e0     	str	q0, [sp, #0x10]
    5038: aa1f03e5     	mov	x5, xzr
    503c: 72a04001     	movk	w1, #0x200, lsl #16
    5040: f9400fef     	ldr	x15, [sp, #0x18]
    5044: aa0c414a     	orr	x10, x10, x12, lsl #16
    5048: 9000000c     	adrp	x12, 0x5000 <timed_status+0x8>
    504c: 92800007     	mov	x7, #-0x1               // =-1
    5050: aa1f03e6     	mov	x6, xzr
    5054: f90019cf     	str	x15, [x14, #0x30]
    5058: aa0d6144     	orr	x4, x10, x13, lsl #24
    505c: f9400bef     	ldr	x15, [sp, #0x10]
    5060: f90015cf     	str	x15, [x14, #0x28]
    5064: 3d8003e0     	str	q0, [sp]
    5068: f94007eb     	ldr	x11, [sp, #0x8]
    506c: f9400180     	ldr	x0, [x12]
    5070: f90021cb     	str	x11, [x14, #0x40]
    5074: f94003eb     	ldr	x11, [sp]
    5078: f9001dcb     	str	x11, [x14, #0x38]
    507c: d4000001     	svc	#0
    5080: 9240182a     	and	x10, x1, #0x7f
    5084: f100215f     	cmp	x10, #0x8
    5088: 540006c1     	b.ne	0x5160 <timed_status+0x168>
    508c: d347202a     	ubfx	x10, x1, #7, #2
    5090: d3492c2b     	ubfx	x11, x1, #9, #3
    5094: aa0a016a     	orr	x10, x11, x10
    5098: b500064a     	cbnz	x10, 0x5160 <timed_status+0x168>
    509c: d34cfc2a     	lsr	x10, x1, #12
    50a0: eb02015f     	cmp	x10, x2
    50a4: 540005e1     	b.ne	0x5160 <timed_status+0x168>
    50a8: f940012c     	ldr	x12, [x9]
    50ac: a943298b     	ldp	x11, x10, [x12, #0x30]
    50b0: f9402189     	ldr	x9, [x12, #0x40]
    50b4: aa0b014d     	orr	x13, x10, x11
    50b8: aa0901ad     	orr	x13, x13, x9
    50bc: b500052d     	cbnz	x13, 0x5160 <timed_status+0x168>
    50c0: f940158c     	ldr	x12, [x12, #0x28]
    50c4: f100105f     	cmp	x2, #0x4
    50c8: d360fd8d     	lsr	x13, x12, #32
    50cc: 54000200     	b.eq	0x510c <timed_status+0x114>
    50d0: b5000482     	cbnz	x2, 0x5160 <timed_status+0x168>
    50d4: f100507f     	cmp	x3, #0x14
    50d8: 54000441     	b.ne	0x5160 <timed_status+0x168>
    50dc: 2a0403ee     	mov	w14, w4
    50e0: b500040e     	cbnz	x14, 0x5160 <timed_status+0x168>
    50e4: b50003ed     	cbnz	x13, 0x5160 <timed_status+0x168>
    50e8: d2d8400e     	mov	x14, #0xc20000000000    // =213305255788544
    50ec: f2e0002e     	movk	x14, #0x1, lsl #48
    50f0: eb0e009f     	cmp	x4, x14
    50f4: 54000061     	b.ne	0x5100 <timed_status+0x108>
    50f8: aa05018e     	orr	x14, x12, x5
    50fc: b400014e     	cbz	x14, 0x5124 <timed_status+0x12c>
    5100: 90000000     	adrp	x0, 0x5000 <timed_status+0x8>
    5104: 91000000     	add	x0, x0, #0x0
    5108: 94000000     	bl	0x5108 <timed_status+0x110>
    510c: f100107f     	cmp	x3, #0x4
    5110: 54000281     	b.ne	0x5160 <timed_status+0x168>
    5114: f1000c9f     	cmp	x4, #0x3
    5118: 54000241     	b.ne	0x5160 <timed_status+0x168>
    511c: aa05018e     	orr	x14, x12, x5
    5120: b500020e     	cbnz	x14, 0x5160 <timed_status+0x168>
    5124: 2903350c     	stp	w12, w13, [x8, #0x18]
    5128: d360fd6c     	lsr	x12, x11, #32
    512c: d360fc8e     	lsr	x14, x4, #32
    5130: a9427bfd     	ldp	x29, x30, [sp, #0x20]
    5134: 29000d02     	stp	w2, w3, [x8]
    5138: 2904310b     	stp	w11, w12, [x8, #0x20]
    513c: d360fd4b     	lsr	x11, x10, #32
    5140: 29013904     	stp	w4, w14, [x8, #0x8]
    5144: d360fcae     	lsr	x14, x5, #32
    5148: 29052d0a     	stp	w10, w11, [x8, #0x28]
    514c: d360fd2a     	lsr	x10, x9, #32
    5150: 29023905     	stp	w5, w14, [x8, #0x10]
    5154: 29062909     	stp	w9, w10, [x8, #0x30]
    5158: 9100c3ff     	add	sp, sp, #0x30
    515c: d65f03c0     	ret
    5160: 90000000     	adrp	x0, 0x5000 <timed_status+0x8>
    5164: 91000000     	add	x0, x0, #0x0
    5168: 94000000     	bl	0x5168 <timed_status+0x170>
