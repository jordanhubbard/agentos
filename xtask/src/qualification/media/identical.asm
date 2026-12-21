; QEMU-only SeaBIOS floppy. Read sector one of the disposable SATA
; disk, require the fixture pattern, then write the same buffer once.
bits 16
org 0x7c00
xor ax,ax
mov es,ax
mov bx,0x8000
mov ax,0x0201
mov cx,1
mov dx,0x80
int 0x13
jc halt
mov di,bx
mov ax,0xa5a5
mov cx,256
cld
repe scasw
jne halt
mov cx,1
mov dx,0x80
mov ax,0x0301
int 0x13
halt:
cli
hlt
jmp halt
times 510-($-$$) db 0
dw 0xaa55
times 1474560-($-$$) db 0
