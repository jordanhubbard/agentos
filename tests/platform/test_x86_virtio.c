#include <assert.h>
#include <stdio.h>
#include <stdarg.h>
#include <string.h>
#include <sys/mman.h>
#include <platform/x86_virtio.h>
#include <libvmm/virtio/virtio.h>
#include <libvmm/virtio/gpa.h>
#include <libvmm/virq.h>
#undef vprintf

const char vmm_pd_name[]="x86-virtio-test";
int printf_(const char *format, ...)
{
    va_list args; va_start(args,format);
    int result=vprintf(format,args); va_end(args); return result;
}
static unsigned config_reads, notifications;
static unsigned config_writes, config_offset;
static uint32_t config_value;
static uint8_t ram[4096] __attribute__((aligned(4096)));
static void reset(virtio_device_t *dev)
{
    for (size_t i=0; i<dev->num_vqs; i++) virtio_queue_reset_guest_rings(&dev->vqs[i]);
}
static bool features(virtio_device_t *dev, uint32_t *value)
{ (void)dev; *value=0; return true; }
static bool driver_features(virtio_device_t *dev, uint32_t value)
{ dev->features_happy=value==0; return dev->features_happy; }
static bool config_read(virtio_device_t *dev, uint32_t offset, uint32_t *value)
{
    (void)dev; config_reads++;
    if (offset>=8) return false;
    *value=offset ? 0x88776655u : 0x44332211u; return true;
}
static bool config_write(virtio_device_t *dev, uint32_t offset, uint32_t value)
{
    (void)dev;
    if (offset>=8) return false;
    config_writes++; config_offset=offset; config_value=value;
    return true;
}
static bool notify(virtio_device_t *dev)
{
    notifications++; dev->regs.InterruptStatus |= 1;
    return virq_inject((int)dev->virq);
}
static uint32_t read_at(unsigned offset, unsigned width)
{
    uint32_t value=0;
    assert(aos_x86_virtio_access(AOS_X86_VIRTIO_BASE+offset,width,false,&value));
    return value;
}
static void write_at(unsigned offset, uint32_t value)
{ assert(aos_x86_virtio_access(AOS_X86_VIRTIO_BASE+offset,4,true,&value)); }
static void reject(uint64_t gpa, unsigned width, bool write)
{
    uint32_t value=0xabcdef01;
    unsigned before=config_reads;
    assert(!aos_x86_virtio_access(gpa,width,write,&value));
    assert(value==0xabcdef01 && config_reads==before);
}
static uint32_t cfg(unsigned slot,unsigned offset,bool write,uint32_t data)
{
    assert(aos_x86_virtio_pci_config(0x80002800u+(slot<<11)+offset,0xcfc,4,write,&data));
    return data;
}
static const uint32_t bar=0x90000000u;
static uint32_t reg(unsigned off,unsigned width,bool write,uint32_t data)
{
    assert(aos_x86_virtio_access(bar+off,width,write,&data));
    return data;
}
static bool pci_features(virtio_device_t *d,uint32_t v)
{
    d->features_happy=v==d->regs.DriverFeaturesSel;
    return d->features_happy;
}
static bool idle;
static bool block_idle(void) { return idle; }
static void pci_bus(void)
{
    aos_x86_ioapic_t io;
    virtio_device_funs_t ops={reset,features,pci_features,config_read,config_write,notify};
    virtio_queue_handler_t queues[3][2]={0};
    virtio_device_t dev[3]={0};
    assert(aos_x86_ioapic_init(&io,1));
    assert(aos_x86_virtio_init(&io,ram,sizeof(ram)));
    assert(!aos_x86_virtio_enable_pci(NULL));
    assert(aos_x86_virtio_enable_pci(block_idle) && !aos_x86_virtio_enable_pci(block_idle));
    assert(!aos_x86_virtio_pci_selected(0x80002900u));
    assert(!aos_x86_virtio_pci_selected(0x80012800u));
    assert(!aos_x86_virtio_pci_selected(0x2800u));
    for (unsigned i=0;i<3;i++) {
        dev[i]=(virtio_device_t){.transport_type=VIRTIO_TRANSPORT_MMIO,.funs=&ops,
            .vqs=queues[i],.num_vqs=i==1?1:2,.virq=16+i};
        dev[i].regs.DeviceID=3-i;
        assert(virtio_mmio_register_device(&dev[i],AOS_X86_VIRTIO_BASE+4096*i,4096,16+i));
        assert(cfg(i,0,false,0)==0x10431af4u-(i<<16));
        cfg(i,0x10,true,UINT32_MAX);
        assert(cfg(i,0x10,false,0)==0xfffff000u);
        cfg(i,0x10,true,bar+4096*i);
        assert(!aos_x86_virtio_contains(bar+4096*i));
        cfg(i,4,true,6);
        assert(aos_x86_virtio_contains(bar+4096*i));
        assert(!aos_x86_virtio_contains(AOS_X86_VIRTIO_BASE+4096*i));
        assert(cfg(i,0x40,false,0)==0x01105009);
        assert(cfg(i,0x70,false,0)==4);
    }
    uint32_t bad[]={bar+4096,0x2000u,0xfec00000u,0xfee00000u};
    for (unsigned i=0;i<4;i++)
        assert(!aos_x86_virtio_pci_config(0x80002810u,0xcfc,4,true,&bad[i]));
    assert(cfg(0,0x10,false,0)==bar);
    uint32_t zero=0;
    assert(!aos_x86_virtio_access(bar+4096+20,1,true,&zero));
    idle=true;
    assert(aos_x86_virtio_access(bar+4096+20,1,true,&zero));
    assert(reg(18,2,false,0)==2);
    reject(bar+1,2,false);
    reg(20,1,true,0);
    reg(20,1,true,1);
    reg(20,1,true,3);
    reg(8,4,true,2);
    reg(12,4,true,0);
    reject(bar+12,4,true);
    uint32_t v=11;
    assert(!aos_x86_virtio_access(bar+20,1,true,&v));
    reg(8,4,true,1);
    reg(12,4,true,1);
    reg(20,1,true,11);
    reg(22,2,true,2);
    assert(!reg(24,2,false,0));
    reject(bar+32,4,true);
    reg(22,2,true,0);
    v=3;
    assert(!aos_x86_virtio_access(bar+24,2,true,&v));
    reg(24,2,true,8);
    v=1;
    assert(!aos_x86_virtio_access(bar+28,2,true,&v));
    reg(40,4,true,256);
    reg(48,4,true,sizeof(ram));
    assert(!aos_x86_virtio_access(bar+28,2,true,&v));
    reg(48,4,true,512);
    reg(20,1,true,11u|128u);
    assert(!aos_x86_virtio_access(bar+28,2,true,&v));
    assert(!queues[0][0].ready);
    reg(20,1,true,0);
    reg(20,1,true,1);
    reg(20,1,true,3);
    reg(8,4,true,1);
    reg(12,4,true,1);
    reg(20,1,true,11);
    reg(24,2,true,8);
    reg(40,4,true,256);
    reg(48,4,true,512);
    reg(28,2,true,1);
    assert(reg(28,2,false,0)==1 && queues[0][0].ready);
    assert(reg(40,4,false,0)==256 && (void *)queues[0][0].virtq.avail==ram+256);
    reject(bar+40,4,true);
    reg(22,2,true,1);
    reg(24,2,true,8);
    reg(32,4,true,512); /* overlaps queue zero's used ring */
    reg(40,4,true,768);
    reg(48,4,true,1024);
    assert(!aos_x86_virtio_access(bar+28,2,true,&v) && !queues[0][1].ready);
    reg(32,4,true,608);
    reg(28,2,true,1);
    assert(queues[0][1].ready);
    reg(22,2,true,0);
    reg(20,1,true,15);
    unsigned before=notifications;
    reg(0x300,2,true,0);
    assert(notifications==before+1 && io.asserted==(1u<<16));
    cfg(0,4,true,0x406);
    assert(!io.asserted);
    cfg(0,4,true,6);
    assert(io.asserted==(1u<<16) && reg(0x100,1,false,0)==1 && !io.asserted);
    reg(20,1,true,15u|128u);
    assert(!aos_x86_virtio_access(bar+0x300,2,true,&zero));
    assert(notifications==before+1);
    reg(20,1,true,0);
    assert(!queues[0][0].ready && !queues[0][1].ready && !reg(40,4,false,0));
    /* OVMF accepts the advertised queue size without writing it back. */
    assert(reg(24,2,false,0)==128);
    reg(20,1,true,1);
    reg(20,1,true,3);
    reg(8,4,true,1);
    reg(12,4,true,1);
    reg(20,1,true,11);
    reg(40,4,true,256);
    reg(48,4,true,2560);
    assert(!aos_x86_virtio_access(bar+28,2,true,&v));
    reg(40,4,true,2048);
    reg(28,2,true,1);
    assert(queues[0][0].ready && queues[0][0].virtq.num==128);
    reg(20,1,true,0);
    aos_x86_virtio_retire();
    assert(!aos_x86_virtio_contains(bar) && !aos_x86_virtio_pci_selected(0x80002800u));
    puts("PASS: private PCI BAR, queue ownership, GPA bounds, INTx masking, ACK and reset");
}
int main(void)
{
    aos_x86_ioapic_t controller, other;
    assert(aos_x86_ioapic_init(&controller,1)); other=controller;
    const aos_x86_ioapic_t pristine=other;
    virtio_device_funs_t ops={reset,features,driver_features,config_read,config_write,notify};
    virtio_queue_handler_t queues[2]={0}, second_queues[2]={0};
    virtio_device_t dev={.transport_type=VIRTIO_TRANSPORT_MMIO,.funs=&ops,
        .vqs=queues,.num_vqs=2,.virq=AOS_X86_VIRTIO_GSI_BASE};
    dev.regs.DeviceID=VIRTIO_DEVICE_ID_CONSOLE;
    assert(!virtio_mmio_register_device(&dev,AOS_X86_VIRTIO_BASE,4096,dev.virq));
    assert(!aos_x86_virtio_init(NULL,ram,sizeof(ram)));
    assert(!aos_x86_virtio_init(&controller,NULL,sizeof(ram)));
    assert(!aos_x86_virtio_init(&controller,ram,0));
    assert(!aos_x86_virtio_init(&controller,ram+1,sizeof(ram)));
    assert(!aos_x86_virtio_init(&controller,ram,sizeof(ram)-1));
    assert(!aos_x86_virtio_init(&controller,ram,AOS_X86_VIRTIO_BASE+1));
    assert(aos_x86_virtio_init(&controller,ram,sizeof(ram)));
    assert(!aos_x86_virtio_init(&other,ram,sizeof(ram)));
    assert(virtio_gpa_to_hva(0,sizeof(ram))==ram);
    assert(virtio_gpa_to_hva(sizeof(ram)-1,1)==ram+sizeof(ram)-1);
    assert(!virtio_gpa_to_hva(sizeof(ram)-1,2));
    assert(!virtio_gpa_to_hva(UINT64_MAX,2));
    assert(!virtio_gpa_to_hva(AOS_X86_VIRTIO_BASE,1));
    assert(!virtio_mmio_register_device(&dev,AOS_X86_VIRTIO_BASE+1,4096,dev.virq));
    assert(!virtio_mmio_register_device(&dev,AOS_X86_VIRTIO_BASE,8192,dev.virq));
    assert(!virtio_mmio_register_device(&dev,AOS_X86_VIRTIO_BASE,4096,17));
    assert(virtio_mmio_register_device(&dev,AOS_X86_VIRTIO_BASE,4096,16));
    assert(!virtio_mmio_register_device(&dev,AOS_X86_VIRTIO_BASE,4096,16));
    virtio_device_t second=dev; second.vqs=second_queues; second.virq=17;
    assert(virtio_mmio_register_device(&second,AOS_X86_VIRTIO_BASE+4096,4096,17));
    assert(read_at(REG_VIRTIO_MMIO_MAGIC_VALUE,4)==VIRTIO_MMIO_DEV_MAGIC);
    assert(read_at(REG_VIRTIO_MMIO_DEVICE_ID,4)==VIRTIO_DEVICE_ID_CONSOLE);
    for (unsigned i=0; i<8; i++) assert(read_at(0x100+i,1)==0x11u*(i+1));
    assert(read_at(0x102,2)==0x4433);
    assert(read_at(0x104,4)==0x88776655);
    reject(AOS_X86_VIRTIO_BASE,1,false);
    reject(AOS_X86_VIRTIO_BASE+1,4,false);
    reject(AOS_X86_VIRTIO_BASE+0x101,2,false);
    reject(AOS_X86_VIRTIO_BASE+REG_VIRTIO_MMIO_STATUS,1,true);
    reject(AOS_X86_VIRTIO_BASE+0x101,2,true);
    reject(AOS_X86_VIRTIO_BASE+0x108,1,true);
    reject(AOS_X86_VIRTIO_BASE+0x100,8,false);
    reject(AOS_X86_VIRTIO_BASE+0x200,4,false);
    reject(AOS_X86_VIRTIO_BASE+8192,4,false);
    reject(UINT64_MAX,4,false);
    uint32_t value=123;
    assert(!aos_x86_virtio_access(AOS_X86_VIRTIO_BASE+0x108,4,false,&value) && value==123);
    unsigned reads_before=config_reads;
    value=0xabcdef11;
    assert(aos_x86_virtio_access(AOS_X86_VIRTIO_BASE+0x100,1,true,&value));
    assert(config_writes==1 && config_offset==0 && config_value==0x11);
    value=0xffffff02;
    assert(aos_x86_virtio_access(AOS_X86_VIRTIO_BASE+0x101,1,true,&value));
    assert(config_writes==2 && config_offset==1 && config_value==2);
    value=0xabcde123;
    assert(aos_x86_virtio_access(AOS_X86_VIRTIO_BASE+0x102,2,true,&value));
    assert(config_writes==3 && config_offset==2 && config_value==0xe123);
    assert(config_reads==reads_before);
    write_at(REG_VIRTIO_MMIO_QUEUE_NUM,8);
    write_at(REG_VIRTIO_MMIO_QUEUE_DESC_LOW,256);
    write_at(REG_VIRTIO_MMIO_QUEUE_AVAIL_LOW,512);
    write_at(REG_VIRTIO_MMIO_QUEUE_USED_LOW,1024);
    write_at(REG_VIRTIO_MMIO_QUEUE_READY,1);
    assert(queues[0].ready && queues[0].virtq.desc==(void *)(ram+256));
    unsigned line=16;
    value=0x10+2*line; assert(aos_x86_ioapic_io(&controller,0,true,&value));
    value=(1u<<15)|0x50u; assert(aos_x86_ioapic_io(&controller,0x10,true,&value));
    write_at(REG_VIRTIO_MMIO_QUEUE_NOTIFY,0);
    assert(notifications==1 && controller.asserted==(1u<<line));
    aos_x86_ioapic_route_t route;
    assert(aos_x86_ioapic_route(&controller,line,&route) && route.vector==0x50 && route.level);
    assert(aos_x86_ioapic_accept(&controller,line));
    assert(!aos_x86_ioapic_route(&controller,line,&route));
    aos_x86_ioapic_eoi(&controller,0x50);
    assert(aos_x86_ioapic_route(&controller,line,&route)); /* still asserted */
    write_at(REG_VIRTIO_MMIO_INTERRUPT_ACK,1);
    assert(!controller.asserted && !aos_x86_ioapic_route(&controller,line,&route));
    assert(!virq_inject(15) && !virq_inject(24) && !virq_inject(18));
    assert(!virq_inject_vcpu(1,16));
    second.regs.InterruptStatus=1;
    assert(virq_inject_vcpu(0,17) && controller.asserted==(1u<<17));
    write_at(REG_VIRTIO_MMIO_QUEUE_NOTIFY,0);
    write_at(REG_VIRTIO_MMIO_STATUS,0);
    assert(!(controller.asserted & (1u<<16)) && (controller.asserted & (1u<<17)));
    assert(!queues[0].ready && !memcmp(&other,&pristine,sizeof(other)));
    aos_x86_virtio_retire();
    assert(!virtio_gpa_to_hva(0u, 1u));
    assert(!virq_inject(16) && !virq_inject(17));
    reject(AOS_X86_VIRTIO_BASE, 4u, false);
    reject(AOS_X86_VIRTIO_BASE + AOS_X86_VIRTIO_STRIDE, 4u, true);

    struct generation {
        aos_x86_ioapic_t controller;
        virtio_device_t device;
        virtio_queue_handler_t queues[2];
    };
    _Static_assert(sizeof(struct generation) <= 4096u, "fixture metadata fits one page");
    uint8_t *mapping = mmap(NULL, 8192u, PROT_READ | PROT_WRITE,
        MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    assert(mapping != MAP_FAILED);
    for (unsigned generation = 0; generation < 2u; generation++) {
        memset(mapping, 0, 8192u);
        struct generation *fresh = (void *)mapping;
        assert(aos_x86_ioapic_init(&fresh->controller, 1u));
        fresh->device = (virtio_device_t){.transport_type = VIRTIO_TRANSPORT_MMIO,
            .funs = &ops, .vqs = fresh->queues, .num_vqs = 2u, .virq = 16u};
        fresh->device.regs.DeviceID = generation ? VIRTIO_DEVICE_ID_NET : VIRTIO_DEVICE_ID_BLOCK;
        assert(aos_x86_virtio_init(&fresh->controller, mapping + 4096u, 4096u));
        assert(!aos_x86_virtio_contains(AOS_X86_VIRTIO_BASE));
        assert(virtio_mmio_register_device(&fresh->device, AOS_X86_VIRTIO_BASE, 4096u, 16u));
        assert(read_at(REG_VIRTIO_MMIO_DEVICE_ID, 4u) == fresh->device.regs.DeviceID);
        assert(virtio_gpa_to_hva(0u, 1u) == mapping + 4096u);
        unsigned previous_notifications = notifications;
        assert(mprotect(mapping, 8192u, PROT_NONE) == 0);
        aos_x86_virtio_retire();
        aos_x86_virtio_retire();
        assert(!virtio_gpa_to_hva(0u, 1u));
        assert(!virq_inject(16) && !virq_inject_vcpu(0u, 16));
        reject(AOS_X86_VIRTIO_BASE, 4u, false);
        reject(AOS_X86_VIRTIO_BASE + REG_VIRTIO_MMIO_QUEUE_NOTIFY, 4u, true);
        assert(notifications == previous_notifications);
        assert(mprotect(mapping, 8192u, PROT_READ | PROT_WRITE) == 0);
    }
    assert(munmap(mapping, 8192u) == 0);
    pci_bus();
    puts("PASS: x86 virtio aperture, subword config, GPA mapping and IOAPIC level/ACK/reset");
    puts("PASS: bus retirement ignores inaccessible old devices/controller/RAM and admits fresh registrations");
    return 0;
}
