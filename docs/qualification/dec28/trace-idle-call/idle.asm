
_build/qemu_virt_aarch64/child_spawn_parent.elf:	file format elf64-littleaarch64

Disassembly of section .text:

0000000000404f5c <idle_exchange>:
  404f5c: b0000029     	adrp	x9, 0x409000 <__child_spawn_payload_size+0x408ec8>
  404f60: 2a0003e8     	mov	w8, w0
  404f64: b000002a     	adrp	x10, 0x409000 <__child_spawn_payload_size+0x408ec8>
  404f68: f9426929     	ldr	x9, [x9, #0x4d0]
  404f6c: 528a0101     	mov	w1, #0x5008             // =20488
  404f70: aa1f03e5     	mov	x5, xzr
  404f74: 2a0803e4     	mov	w4, w8
  404f78: 528400a2     	mov	w2, #0x2005             // =8197
  404f7c: 52800083     	mov	w3, #0x4                // =4
  404f80: f900153f     	str	xzr, [x9, #0x28]
  404f84: 72a04001     	movk	w1, #0x200, lsl #16
  404f88: aa1f03e6     	mov	x6, xzr
  404f8c: f900193f     	str	xzr, [x9, #0x30]
  404f90: 92800007     	mov	x7, #-0x1               // =-1
  404f94: 7100011f     	cmp	w8, #0x0
  404f98: f9001d3f     	str	xzr, [x9, #0x38]
  404f9c: 52800288     	mov	w8, #0x14               // =20
  404fa0: d2d84012     	mov	x18, #0xc20000000000    // =213305255788544
  404fa4: f900213f     	str	xzr, [x9, #0x40]
  404fa8: f2e00032     	movk	x18, #0x1, lsl #48
  404fac: f941dd40     	ldr	x0, [x10, #0x3b8]
  404fb0: 5280008a     	mov	w10, #0x4               // =4
  404fb4: d4000001     	svc	#0
  404fb8: 9a9f0151     	csel	x17, x10, xzr, eq
  404fbc: 9a880148     	csel	x8, x10, x8, eq
  404fc0: f940152b     	ldr	x11, [x9, #0x28]
  404fc4: 5280006a     	mov	w10, #0x3               // =3
  404fc8: f940192c     	ldr	x12, [x9, #0x30]
  404fcc: 9a92014a     	csel	x10, x10, x18, eq
  404fd0: 9240182e     	and	x14, x1, #0x7f
  404fd4: d347202f     	ubfx	x15, x1, #7, #2
  404fd8: ca413232     	eor	x18, x17, x1, lsr #12
  404fdc: ca110051     	eor	x17, x2, x17
  404fe0: ca080068     	eor	x8, x3, x8
  404fe4: ca0a008a     	eor	x10, x4, x10
  404fe8: aa05016b     	orr	x11, x11, x5
  404fec: d3492c30     	ubfx	x16, x1, #9, #3
  404ff0: d27d01ce     	eor	x14, x14, #0x8
  404ff4: aa11016b     	orr	x11, x11, x17
  404ff8: aa0a0108     	orr	x8, x8, x10
  404ffc: f9401d2d     	ldr	x13, [x9, #0x38]
  405000: f9402129     	ldr	x9, [x9, #0x40]
  405004: aa080168     	orr	x8, x11, x8
  405008: aa12018a     	orr	x10, x12, x18
  40500c: aa0f01cb     	orr	x11, x14, x15
  405010: aa0a0108     	orr	x8, x8, x10
  405014: aa10016a     	orr	x10, x11, x16
  405018: aa0901a9     	orr	x9, x13, x9
  40501c: aa0a0108     	orr	x8, x8, x10
  405020: aa090108     	orr	x8, x8, x9
  405024: b5000068     	cbnz	x8, 0x405030 <idle_exchange+0xd4>
  405028: 2a0203e0     	mov	w0, w2
  40502c: d65f03c0     	ret
  405030: a9bf7bfd     	stp	x29, x30, [sp, #-0x10]!
  405034: 910003fd     	mov	x29, sp
  405038: f0000000     	adrp	x0, 0x408000 <__child_spawn_payload_size+0x407ec8>
  40503c: 9122cc00     	add	x0, x0, #0x8b3
  405040: 94000062     	bl	0x4051c8 <fail>
