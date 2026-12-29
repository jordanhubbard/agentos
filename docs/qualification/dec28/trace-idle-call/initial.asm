
_build/qemu_virt_aarch64/child_spawn_parent.elf:	file format elf64-littleaarch64

Disassembly of section .text:

0000000000404f5c <idle_exchange>:
  404f5c: d10143ff     	sub	sp, sp, #0x50
  404f60: a9047bfd     	stp	x29, x30, [sp, #0x40]
  404f64: 910103fd     	add	x29, sp, #0x40
  404f68: 6f00e400     	movi	v0.2d, #0000000000000000
  404f6c: b0000029     	adrp	x9, 0x409000 <__child_spawn_payload_size+0x408ec8>
  404f70: 528a0101     	mov	w1, #0x5008             // =20488
  404f74: f942892a     	ldr	x10, [x9, #0x510]
  404f78: 2a0003e8     	mov	w8, w0
  404f7c: aa1f03e5     	mov	x5, xzr
  404f80: 2a0003e4     	mov	w4, w0
  404f84: 528400a2     	mov	w2, #0x2005             // =8197
  404f88: 52800083     	mov	w3, #0x4                // =4
  404f8c: 72a04001     	movk	w1, #0x200, lsl #16
  404f90: aa1f03e6     	mov	x6, xzr
  404f94: 92800007     	mov	x7, #-0x1               // =-1
  404f98: 3d8007e0     	str	q0, [sp, #0x10]
  404f9c: 7100011f     	cmp	w8, #0x0
  404fa0: d2d8400d     	mov	x13, #0xc20000000000    // =213305255788544
  404fa4: f9400feb     	ldr	x11, [sp, #0x18]
  404fa8: f2e0002d     	movk	x13, #0x1, lsl #48
  404fac: f900194b     	str	x11, [x10, #0x30]
  404fb0: f9400beb     	ldr	x11, [sp, #0x10]
  404fb4: f900154b     	str	x11, [x10, #0x28]
  404fb8: 3d8003e0     	str	q0, [sp]
  404fbc: f94007eb     	ldr	x11, [sp, #0x8]
  404fc0: f900214b     	str	x11, [x10, #0x40]
  404fc4: b000002b     	adrp	x11, 0x409000 <__child_spawn_payload_size+0x408ec8>
  404fc8: f94003ec     	ldr	x12, [sp]
  404fcc: f941fd60     	ldr	x0, [x11, #0x3f8]
  404fd0: f9001d4c     	str	x12, [x10, #0x38]
  404fd4: 5280028c     	mov	w12, #0x14              // =20
  404fd8: d4000001     	svc	#0
  404fdc: d347202b     	ubfx	x11, x1, #7, #2
  404fe0: d3492c2e     	ubfx	x14, x1, #9, #3
  404fe4: f9428929     	ldr	x9, [x9, #0x510]
  404fe8: aa0e016b     	orr	x11, x11, x14
  404fec: f940212a     	ldr	x10, [x9, #0x40]
  404ff0: f90017ea     	str	x10, [sp, #0x28]
  404ff4: f9401d2a     	ldr	x10, [x9, #0x38]
  404ff8: f90013ea     	str	x10, [sp, #0x20]
  404ffc: f940192a     	ldr	x10, [x9, #0x30]
  405000: f81f83aa     	stur	x10, [x29, #-0x8]
  405004: 9240182a     	and	x10, x1, #0x7f
  405008: f9401529     	ldr	x9, [x9, #0x28]
  40500c: d27d014a     	eor	x10, x10, #0x8
  405010: f81f03a9     	stur	x9, [x29, #-0x10]
  405014: 52800089     	mov	w9, #0x4                // =4
  405018: 3dc00be0     	ldr	q0, [sp, #0x20]
  40501c: 3cdf03a1     	ldur	q1, [x29, #-0x10]
  405020: 9a9f0128     	csel	x8, x9, xzr, eq
  405024: 9a8c0129     	csel	x9, x9, x12, eq
  405028: 5280006c     	mov	w12, #0x3               // =3
  40502c: 4ea01c20     	orr	v0.16b, v1.16b, v0.16b
  405030: 9a8d018c     	csel	x12, x12, x13, eq
  405034: ca41310d     	eor	x13, x8, x1, lsr #12
  405038: ca090069     	eor	x9, x3, x9
  40503c: ca0c008c     	eor	x12, x4, x12
  405040: ca080048     	eor	x8, x2, x8
  405044: aa0a01aa     	orr	x10, x13, x10
  405048: aa0c0129     	orr	x9, x9, x12
  40504c: 6e004001     	ext	v1.16b, v0.16b, v0.16b, #0x8
  405050: aa0b014a     	orr	x10, x10, x11
  405054: aa0a0129     	orr	x9, x9, x10
  405058: aa050129     	orr	x9, x9, x5
  40505c: 0ea11c00     	orr	v0.8b, v0.8b, v1.8b
  405060: 9e66000b     	fmov	x11, d0
  405064: aa080168     	orr	x8, x11, x8
  405068: aa090108     	orr	x8, x8, x9
  40506c: b50000a8     	cbnz	x8, 0x405080 <idle_exchange+0x124>
  405070: a9447bfd     	ldp	x29, x30, [sp, #0x40]
  405074: 2a0203e0     	mov	w0, w2
  405078: 910143ff     	add	sp, sp, #0x50
  40507c: d65f03c0     	ret
  405080: f0000000     	adrp	x0, 0x408000 <__child_spawn_payload_size+0x407ec8>
  405084: 9123cc00     	add	x0, x0, #0x8f3
  405088: 94000062     	bl	0x405210 <fail>
