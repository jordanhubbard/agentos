/* Private to x86_virtio.c. VIRTIO 1.2 section 4.1, modern memory BAR,
 * split rings, no MSI-X. Only emulated PCI space is decoded here. */
enum { PCI_SLOTS=3, PCI_MEMORY=2, PCI_MASTER=4, PCI_MASK_INTX=1024 };
typedef struct {
    uint32_t address[6]; /* GPAs only, never translated libvmm pointers */
    uint16_t size;
} pci_queue_t;

typedef struct {
    uint32_t bar;
    uint16_t command;
    uint8_t line;
    bool probe;
    pci_queue_t queues[2];
    uint32_t accepted[2];
} pci_function_t;

static bool pci_enabled;
static bool (*pci_block_idle)(void);
static pci_function_t functions[PCI_SLOTS];

bool aos_x86_virtio_enable_pci(bool (*block_idle)(void))
{
    if (!block_idle || !controller || pci_enabled || guest_ram_size>0x80000000u) return false;
    for (unsigned i=0;i<AOS_X86_VIRTIO_SLOTS;i++) if (devices[i]) return false;
    for (unsigned i=0;i<PCI_SLOTS;i++)
        functions[i]=(pci_function_t){.line=AOS_X86_VIRTIO_GSI_BASE+i,
            .queues={{.size=QUEUE_SIZE},{.size=QUEUE_SIZE}}};
    pci_block_idle=block_idle;
    pci_enabled=true;
    return true;
}

bool aos_x86_virtio_pci_selected(uint32_t address)
{
    unsigned bdf=(address>>8)&0xffffu;
    return pci_enabled && (address>>31) && bdf>=40u && bdf<=56u && !(bdf&7u);
}

static int pci_slot(uint64_t gpa)
{
    for (unsigned i=0;i<PCI_SLOTS;i++) {
        pci_function_t *p=&functions[i];
        if ((p->command&PCI_MEMORY) && p->bar && !p->probe &&
            (gpa & ~UINT64_C(4095))==p->bar) return (int)i;
    }
    return -1;
}

static uint32_t pci_read(unsigned i,unsigned reg)
{
    const pci_function_t *p=&functions[i];
    const virtio_device_t *dev=devices[i];
    const uint32_t id=dev->regs.DeviceID;
    switch (reg) {
    case 0: return ((0x1040u+id)<<16)|0x1af4u;
    case 4: return p->command|0x100000u|(dev->regs.InterruptStatus ? 0x80000u : 0u);
    case 8: return (i==0 ? 0x07800001u : i==1 ? 0x01000001u : 0x02000001u);
    case 0x10: return p->probe ? 0xfffff000u : p->bar;
#ifdef AGENTOS_X86_DISK_EFI
    /* Virtio10Dxe requires a modern subsystem ID for the boot disk. */
    case 0x2c: return ((i==1 ? 0x1042u : id)<<16)|0x1af4u;
#else
    case 0x2c: return (id<<16)|0x1af4u;
#endif
    case 0x34: return 0x40u;
    case 0x3c: return 0x100u|p->line;
    /* Vendor caps. All use BAR 0, capability ID 09, function-local offsets. */
    case 0x40: return 0x01105009u; /* common */
    case 0x4c: return 56;
    case 0x50: return 0x03106009u; /* ISR */
    case 0x58: return 0x100;
    case 0x5c: return 1;
    case 0x60: return 0x02140009u|(i ? 0x7400u : 0u); /* notify */
    case 0x68: return 0x300;
    case 0x6c: return 8;
    case 0x70: return 4; /* notify_off_multiplier */
    case 0x74: return i ? 0x04100009u : 0; /* device */
    case 0x7c: return i ? 0x200 : 0;
    case 0x80: return i==1 ? 64 : i==2 ? 8 : 0;
    default: return 0;
    }
}

bool aos_x86_virtio_pci_config(uint32_t address,uint16_t port,unsigned width,
                                bool write,uint32_t *value)
{
    if (!aos_x86_virtio_pci_selected(address) || !value ||
        port<0xcfcu || port>0xcffu || (width!=1 && width!=2 && width!=4) ||
        (port&(width-1))) return false;
    unsigned i=((address>>11)&31u)-5u;
    if (!devices[i]) return false;
    pci_function_t *p=&functions[i];
    unsigned reg=address&0xfcu, shift=(port&3u)*8u;
    uint32_t mask=UINT32_MAX>>(32u-width*8u);
    if (!write) {
        *value=(pci_read(i,reg)>>shift)&mask;
        return true;
    }
    if (reg==4) {
        uint16_t next=((p->command&~(mask<<shift))|((*value&mask)<<shift))&
                      (PCI_MEMORY|PCI_MASTER|PCI_MASK_INTX);
        if (!(next&PCI_MASTER) && (devices[i]->regs.Status&4u)) return false;
        p->command=next;
        return virq_inject((int)devices[i]->virq);
    }
    if (reg==0x3cu && !shift) p->line=(uint8_t)*value;
    if (reg!=0x10u) return true;
    if (width!=4) return false;
    uint32_t base=*value&0xfffff000u;
    if (base==0xfffff000u) { p->probe=true; return true; }
    if (base && (base<0x80000000u || base>=0xfec00000u)) return false;
    for (unsigned j=0;j<PCI_SLOTS;j++)
        if (j!=i && base && functions[j].bar==base) return false;
    p->bar=base;
    p->probe=false;
    return true;
}

static uint64_t pci_ring_end(const pci_queue_t *q,unsigned ring)
{
    /* Descriptor table, available ring, used ring, including event fields. */
    static const unsigned stride[]={16,2,8};
    return (uint64_t)q->address[2*ring]+stride[ring]*q->size+(ring ? 6u : 0u);
}

static bool pci_rings_disjoint(const pci_queue_t *q,const pci_queue_t *other)
{
    for (unsigned i=0;i<3;i++)
        for (unsigned j=0;j<3;j++) {
            if (q==other && i==j) continue;
            if (q->address[2*i]<pci_ring_end(other,j) &&
                other->address[2*j]<pci_ring_end(q,i)) return false;
        }
    return true;
}

/* Preserve the device's queue handlers and reuse libvmm's validated GPA
 * translator. Stage the three ring addresses until the enable transition. */
static bool pci_enable_queue(virtio_device_t *d, const pci_queue_t *q)
{
    static const unsigned reg[]={0x80,0x84,0x90,0x94,0xa0,0xa4};
    if ((d->regs.Status!=11u && d->regs.Status!=15u) || !q->size || q->address[1] ||
        q->address[3] || q->address[5]) return false;
    for (unsigned i=0;i<3;i++)
        if (pci_ring_end(q,i)>guest_ram_size) return false;
    if (!pci_rings_disjoint(q,q)) return false;
    for (unsigned i=0;i<PCI_SLOTS;i++) {
        if (!devices[i]) continue;
        for (unsigned j=0;j<devices[i]->num_vqs;j++)
            if (devices[i]->vqs[j].ready &&
                !pci_rings_disjoint(q,&functions[i].queues[j])) return false;
    }
    if (!virtio_mmio_reg_write(d,REG_VIRTIO_MMIO_QUEUE_NUM,q->size)) return false;
    for (unsigned n=0;n<6;n++)
        if (!virtio_mmio_reg_write(d,reg[n],q->address[n])) return false;
    return virtio_mmio_reg_write(d,REG_VIRTIO_MMIO_QUEUE_READY,1);
}

static bool pci_status(pci_function_t *p,virtio_device_t *d,uint32_t value)
{
    unsigned old=d->regs.Status;
    if (!value) {
        if (d->regs.DeviceID==VIRTIO_DEVICE_ID_BLOCK && !pci_block_idle()) return false;
        if (!virtio_mmio_reg_write(d,REG_VIRTIO_MMIO_STATUS,0)) return false;
        d->regs.QueueSel=d->regs.DeviceFeaturesSel=d->regs.DriverFeaturesSel=0;
        d->features_happy=false;
        p->queues[0]=p->queues[1]=(pci_queue_t){.size=QUEUE_SIZE};
        p->accepted[0]=p->accepted[1]=0;
        return virq_inject((int)d->virq);
    }
    if (value==old) return true;
    if (value==(old|128u)) { d->regs.Status=value; return true; }
    if (!((old==0 && value==1) || (old==1 && value==3) ||
          (old==3 && value==11 && p->accepted[1]==1) ||
          (old==11 && value==15 && (p->command&PCI_MASTER)))) return false;
    return virtio_mmio_reg_write(d,REG_VIRTIO_MMIO_STATUS,value);
}

static bool pci_access(unsigned slot,unsigned offset,unsigned width,bool write,uint32_t *value)
{
    virtio_device_t *d=devices[slot];
    pci_function_t *p=&functions[slot];
    uint32_t mask=UINT32_MAX>>(32u-width*8u);
    uint32_t data=write ? *value&mask : 0;
    unsigned sel=d->regs.QueueSel;
    bool valid=sel<d->num_vqs;
    pci_queue_t *q=valid ? &p->queues[sel] : NULL;
    bool ready=valid && d->vqs[sel].ready;
    if (offset==0x100 && width==1 && !write) {
        uint32_t pending=d->regs.InterruptStatus;
        if (!virtio_mmio_reg_write(d,REG_VIRTIO_MMIO_INTERRUPT_ACK,pending) ||
            !virq_inject((int)d->virq)) return false;
        *value=pending&3u;
        return true;
    }
    if (offset>=0x200 && offset<0x200+(slot==1 ? 64u : slot==2 ? 8u : 0u) && !write) {
        uint32_t word;
        if (!virtio_mmio_reg_read(d,REG_VIRTIO_MMIO_CONFIG+((offset-0x200)&~3u),&word))
            return false;
        *value=(word>>((offset&3u)*8u))&mask;
        return true;
    }
    if (offset>=0x300 && offset<0x308 && width==2 && write)
        return data<d->num_vqs && offset==0x300+data*4 && d->vqs[data].ready &&
            d->regs.Status==15 && (p->command&PCI_MASTER) &&
            virtio_mmio_reg_write(d,REG_VIRTIO_MMIO_QUEUE_NOTIFY,data);
    if (offset>=32 && offset<56 && width==4 && valid) {
        unsigned n=(offset-32)/4;
        if (write && ready) return false;
        if (write) q->address[n]=data;
        else *value=q->address[n];
        return true;
    }
    if (offset>=56 || width!=(offset<16 ? 4u : offset==20 || offset==21 ? 1u : 2u))
        return false;
    if (write) {
        switch (offset) {
        case 0: d->regs.DeviceFeaturesSel=data; return true;
        case 8: d->regs.DriverFeaturesSel=data; return true;
        case 12:
            if (d->regs.Status!=3) return false;
            /* Newer drivers clear unsupported words beyond bit 63. */
            if (d->regs.DriverFeaturesSel>1) return data==0;
            if (!virtio_mmio_reg_write(d,REG_VIRTIO_MMIO_DRIVER_FEATURES,data)) return false;
            p->accepted[d->regs.DriverFeaturesSel]=data;
            return true;
        case 16: case 26: return data==0xffff;
        case 20: return pci_status(p,d,data);
        case 22: d->regs.QueueSel=data; return true;
        case 24:
            if (!valid || ready || !data || data>QUEUE_SIZE || (data&(data-1))) return false;
            q->size=data;
            return true;
        case 28:
            return valid && !ready && data==1 && (p->command&PCI_MASTER) && pci_enable_queue(d,q);
        default: return false;
        }
    }
    switch (offset) {
    case 0: *value=d->regs.DeviceFeaturesSel; break;
    case 4:
        if (d->regs.DeviceFeaturesSel<2)
            return virtio_mmio_reg_read(d,REG_VIRTIO_MMIO_DEVICE_FEATURES,value);
        *value=0; break;
    case 8: *value=d->regs.DriverFeaturesSel; break;
    case 12: *value=d->regs.DriverFeaturesSel<2 ? p->accepted[d->regs.DriverFeaturesSel] : 0; break;
    case 16: case 26: *value=0xffff; break;
    case 18: *value=d->num_vqs; break;
    case 20: *value=d->regs.Status; break;
    case 21: *value=0; break;
    case 22: *value=sel; break;
    case 24: *value=valid ? q->size : 0; break;
    case 28: *value=ready; break;
    case 30: *value=valid ? sel : 0; break;
    default: return false;
    }
    return true;
}
