
_build/qemu_virt_aarch64/child_spawn_child.elf:	file format elf64-littleaarch64

Disassembly of section .text:

0000000000400000 <_start>:
  400000: a9bf7bfd     	stp	x29, x30, [sp, #-0x10]!
  400004: 910003fd     	mov	x29, sp
  400008: 90000008     	adrp	x8, 0x400000 <_start>
  40000c: 52a20009     	mov	w9, #0x10000000         // =268435456
  400010: f9009909     	str	x9, [x8, #0x130]
  400014: 94000002     	bl	0x40001c <pd_main>
  400018: 14000000     	b	0x400018 <_start+0x18>

000000000040001c <pd_main>:
  40001c: d29c3a49     	mov	x9, #0xe1d2             // =57810
  400020: 52a00c08     	mov	w8, #0x600000           // =6291456
  400024: f2a01e09     	movk	x9, #0xf0, lsl #16
  400028: f9400108     	ldr	x8, [x8]
  40002c: f2c2fa69     	movk	x9, #0x17d3, lsl #32
  400030: f2f4d889     	movk	x9, #0xa6c4, lsl #48
  400034: eb09011f     	cmp	x8, x9
  400038: 540003a1     	b.ne	0x4000ac <pd_main+0x90>
  40003c: 52800109     	mov	w9, #0x8                // =8
  400040: d283c5aa     	mov	x10, #0x1e2d            // =7725
  400044: 72a00c09     	movk	w9, #0x60, lsl #16
  400048: f2bfe1ea     	movk	x10, #0xff0f, lsl #16
  40004c: f9400128     	ldr	x8, [x9]
  400050: f2dd058a     	movk	x10, #0xe82c, lsl #32
  400054: f2eb476a     	movk	x10, #0x5a3b, lsl #48
  400058: eb0a011f     	cmp	x8, x10
  40005c: 54000281     	b.ne	0x4000ac <pd_main+0x90>
  400060: aa0003e8     	mov	x8, x0
  400064: aa0103e0     	mov	x0, x1
  400068: 52880001     	mov	w1, #0x4000             // =16384
  40006c: aa1f03e2     	mov	x2, xzr
  400070: aa1f03e3     	mov	x3, xzr
  400074: aa1f03e4     	mov	x4, xzr
  400078: aa1f03e5     	mov	x5, xzr
  40007c: 72a00061     	movk	w1, #0x3, lsl #16
  400080: 92800007     	mov	x7, #-0x1               // =-1
  400084: aa1f03e6     	mov	x6, xzr
  400088: d4000001     	svc	#0
  40008c: f2747c3f     	tst	x1, #0xffffffff000
  400090: 54000120     	b.eq	0x4000b4 <pd_main+0x98>
  400094: 90000008     	adrp	x8, 0x400000 <_start>
  400098: f9409908     	ldr	x8, [x8, #0x130]
  40009c: a9008d02     	stp	x2, x3, [x8, #0x8]
  4000a0: a9019504     	stp	x4, x5, [x8, #0x18]
  4000a4: d503205f     	wfe
  4000a8: 17ffffff     	b	0x4000a4 <pd_main+0x88>
  4000ac: d503205f     	wfe
  4000b0: 17ffffff     	b	0x4000ac <pd_main+0x90>
  4000b4: d29882ea     	mov	x10, #0xc417            // =50199
  4000b8: d29c3a4b     	mov	x11, #0xe1d2            // =57810
  4000bc: aa0803e0     	mov	x0, x8
  4000c0: f2b882ea     	movk	x10, #0xc417, lsl #16
  4000c4: f2a01e0b     	movk	x11, #0xf0, lsl #16
  4000c8: aa1f03e1     	mov	x1, xzr
  4000cc: aa0a814a     	orr	x10, x10, x10, lsl #32
  4000d0: f2c2fa6b     	movk	x11, #0x17d3, lsl #32
  4000d4: 92800087     	mov	x7, #-0x5               // =-5
  4000d8: f2f4b88b     	movk	x11, #0xa5c4, lsl #48
  4000dc: f903fd2a     	str	x10, [x9, #0x7f8]
  4000e0: d283c5aa     	mov	x10, #0x1e2d            // =7725
  4000e4: f2bfe1ea     	movk	x10, #0xff0f, lsl #16
  4000e8: f9040122     	str	x2, [x9, #0x800]
  4000ec: f2dd058a     	movk	x10, #0xe82c, lsl #32
  4000f0: f2eb276a     	movk	x10, #0x593b, lsl #48
  4000f4: f904052a     	str	x10, [x9, #0x808]
  4000f8: f904092b     	str	x11, [x9, #0x810]
  4000fc: f940052a     	ldr	x10, [x9, #0x8]
  400100: aa2a03eb     	mvn	x11, x10
  400104: f9040d2b     	str	x11, [x9, #0x818]
  400108: d5033bbf     	dmb	ish
  40010c: d4000001     	svc	#0
  400110: b400008a     	cbz	x10, 0x400120 <pd_main+0x104>
  400114: 92800147     	mov	x7, #-0xb               // =-11
  400118: d4000001     	svc	#0
  40011c: 17ffffff     	b	0x400118 <pd_main+0xfc>
  400120: 52a00e08     	mov	w8, #0x700000           // =7340032
  400124: f940011f     	ldr	xzr, [x8]
  400128: d503205f     	wfe
  40012c: 17ffffff     	b	0x400128 <pd_main+0x10c>
