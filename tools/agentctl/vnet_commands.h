/* Structured VNET control commands, included after the CC wire transport. */
#include <arpa/inet.h>
#include <contracts/vnet_control.h>
static int vnet_usage(void)
{
    fprintf(stderr,
        "vnet list | get KEY | create REV NAME | update REV KEY NAME | delete REV KEY\n"
        "vnet nic list | get NIC | attach REV NIC VNET IP GATEWAY MAC ROUTER_MAC UP START\n"
        "vnet nic detach|up|down REV NIC | start REV NIC 0|1\n"
        "vnet route list [VNET] | get KEY | create REV VNET PREFIX/LENGTH NIC\n"
        "vnet route update REV KEY VNET PREFIX/LENGTH NIC | delete REV KEY\n");
    return 2;
}
static uint32_t vnet_ip(const char *s)
{
    struct in_addr a;
    if (inet_pton(AF_INET, s, &a) != 1) { fprintf(stderr, "invalid IPv4 address: %s\n", s); exit(2); }
    return ntohl(a.s_addr);
}
static void vnet_mac(const char *s, uint8_t *p)
{
    if (strlen(s) != 17) { fprintf(stderr, "invalid MAC: %s\n", s); exit(2); }
    for (unsigned i = 0; i < 6; i++) {
        char part[3] = { s[i * 3], s[i * 3 + 1], 0 };
        char *end;
        unsigned long n = strtoul(part, &end, 16);
        if (*end || end == part || (i < 5 && s[i * 3 + 2] != ':') || n > 255) {
            fprintf(stderr, "invalid MAC: %s\n", s); exit(2);
        }
        p[i] = (uint8_t)n;
    }
}
static void vnet_prefix(const char *s, vnet_control_req_t *q)
{
    char ip[16]; const char *slash = strchr(s, '/');
    if (!slash || slash == s || slash - s >= (int)sizeof(ip)) { fprintf(stderr, "invalid CIDR: %s\n", s); exit(2); }
    memcpy(ip, s, (size_t)(slash - s)); ip[slash - s] = 0;
    q->arg0 = vnet_ip(ip); q->arg1 = parse_u32(slash + 1, "prefix length");
}
static void vnet_print_ip(uint32_t ip)
{
    printf("\"%u.%u.%u.%u\"", ip >> 24, (ip >> 16) & 255, (ip >> 8) & 255, ip & 255);
}
static void vnet_print_mac(const uint8_t *p)
{
    printf("\"%02x:%02x:%02x:%02x:%02x:%02x\"", p[0],p[1],p[2],p[3],p[4],p[5]);
}
static void vnet_print(const vnet_control_reply_t *r, unsigned kind)
{
    static const char *names[] = {"OK", "INVALID", "NOT_FOUND", "EXISTS", "BUSY",
        "CONFLICT", "CAPACITY", "DENIED", "BAD_VERSION", "BAD_SIZE"};
    const char *name = r->status < sizeof(names) / sizeof(names[0]) ? names[r->status] : "UNKNOWN";
    printf("{\"status\":%u,\"status_name\":\"%s\",\"revision\":%u,\"key\":%u",
           r->status, name, r->revision, r->key);
    if (!r->status) {
        if (kind == 0) printf(",\"name\":\"%.*s\",\"nics\":%u,\"routes\":%u", VNET_NAME_BYTES, r->data, r->arg0, r->arg1);
        else if (kind == 1) {
            printf(",\"vnet\":%u,\"ip\":", r->parent); vnet_print_ip(r->arg0);
            printf(",\"gateway\":"); vnet_print_ip(r->arg1);
            printf(",\"up\":%s,\"start_connected\":%s,\"managed\":%s,\"bound\":%s,\"mac\":",
                r->arg2 & VNET_NIC_UP ? "true" : "false", r->arg2 & VNET_NIC_START_CONNECTED ? "true" : "false",
                r->arg2 & VNET_NIC_MANAGED ? "true" : "false", r->arg2 & VNET_NIC_BOUND ? "true" : "false");
            vnet_print_mac(r->data); printf(",\"router_mac\":"); vnet_print_mac(r->data + 6);
        } else {
            printf(",\"vnet\":%u,\"prefix\":", r->parent); vnet_print_ip(r->arg0);
            printf(",\"length\":%u,\"nic\":%u", r->arg1, r->arg2);
        }
    }
    printf("}");
}
static int vnet_call(const vnet_control_req_t *q, vnet_control_reply_t *r)
{
    cc_reply_wire_t wire;
    if (!cc_call(MSG_CC_VNET_CONTROL, VNET_CONTROL_VERSION, sizeof(*q), 0, q, sizeof(*q), &wire)) return -1;
    if (wire.mr[0] != CC_OK || wire.mr[1] != sizeof(*r)) return -1;
    memcpy(r, wire.shmem, sizeof(*r));
    return r->version == VNET_CONTROL_VERSION ? 0 : -1;
}
static int cmd_vnet(int n, char **a)
{
    unsigned kind = 0;
    if (n && (!strcmp(a[0], "nic") || !strcmp(a[0], "route"))) {
        kind = !strcmp(a[0], "nic") ? 1 : 2; n--; a++;
    }
    if (!n) return vnet_usage();
    const char *op = *a++; n--;
    vnet_control_req_t q = { .version = VNET_CONTROL_VERSION };
    int list = !strcmp(op, "list"), mutation = 1;
    if (list) {
        if (n > (kind == 2 ? 1 : 0)) return vnet_usage();
        q.operation = kind == 0 ? VNET_LIST : kind == 1 ? VNET_NIC_LIST : VNET_ROUTE_LIST;
        if (n) q.parent = parse_u32(a[0], "VNET key");
        mutation = 0;
    } else if (!strcmp(op, "get")) {
        if (n != 1) return vnet_usage();
        q.operation = kind == 0 ? VNET_GET : kind == 1 ? VNET_NIC_GET : VNET_ROUTE_GET;
        q.key = parse_u32(a[0], "key"); mutation = 0;
    } else {
        if (n < 1) return vnet_usage();
        q.revision = parse_u32(*a++, "revision"); n--;
        if (!q.revision) return vnet_usage();
        if (kind == 0 && (!strcmp(op, "create") || !strcmp(op, "update"))) {
            int update = !strcmp(op, "update");
            if (n != (update ? 2 : 1)) return vnet_usage();
            q.operation = update ? VNET_UPDATE : VNET_CREATE;
            if (update) { q.key = parse_u32(*a++, "key"); n--; }
            if (strlen(*a) >= VNET_NAME_BYTES) return vnet_usage();
            memcpy(q.data, *a, strlen(*a));
        } else if (!strcmp(op, "delete") && kind != 1) {
            if (n != 1) return vnet_usage();
            q.operation = kind == 0 ? VNET_DELETE : VNET_ROUTE_DELETE;
            q.key = parse_u32(*a, "key");
        } else if (kind == 1 && !strcmp(op, "attach")) {
            if (n != 8) return vnet_usage();
            q.operation = VNET_NIC_ATTACH; q.key = parse_u32(a[0], "NIC"); q.parent = parse_u32(a[1], "VNET");
            q.arg0 = vnet_ip(a[2]); q.arg1 = vnet_ip(a[3]);
            vnet_mac(a[4], q.data); vnet_mac(a[5], q.data + 6);
            uint32_t up = parse_u32(a[6], "up"), start = parse_u32(a[7], "start");
            if (up > 1 || start > 1) return vnet_usage();
            q.arg2 = up | start * VNET_NIC_START_CONNECTED;
        } else if (kind == 1 && (!strcmp(op, "detach") || !strcmp(op, "up") || !strcmp(op, "down") || !strcmp(op, "start"))) {
            int start = !strcmp(op, "start");
            if (n != (start ? 2 : 1)) return vnet_usage();
            q.operation = start ? VNET_NIC_SET_START : !strcmp(op, "detach") ? VNET_NIC_DETACH :
                !strcmp(op, "up") ? VNET_NIC_SET_UP : VNET_NIC_SET_DOWN;
            q.key = parse_u32(a[0], "NIC");
            if (start) q.arg0 = parse_u32(a[1], "start");
        } else if (kind == 2 && (!strcmp(op, "create") || !strcmp(op, "update"))) {
            int update = !strcmp(op, "update");
            if (n != (update ? 4 : 3)) return vnet_usage();
            q.operation = update ? VNET_ROUTE_UPDATE : VNET_ROUTE_CREATE;
            if (update) q.key = parse_u32(*a++, "route key");
            q.parent = parse_u32(a[0], "VNET"); vnet_prefix(a[1], &q); q.arg2 = parse_u32(a[2], "NIC");
        } else return vnet_usage();
    }
    vnet_control_reply_t r, items[32]; unsigned count = 0;
    if (list && kind == 2 && q.parent) {
        vnet_control_req_t parent = { .version = VNET_CONTROL_VERSION,
            .operation = VNET_GET, .key = q.parent };
        if (vnet_call(&parent, &r)) return 1;
        if (r.status) { vnet_print(&r, 0); printf("%c", 10); return 1; }
        q.revision = r.revision;
    }
    for (;;) {
        if (vnet_call(&q, &r)) { fprintf(stderr, "agentctl: VNET relay failed\n"); return 1; }
        if (!list || r.status) break;
        if (!q.revision) q.revision = r.revision;
        items[count++] = r;
        uint32_t next = (uint32_t)r.data[28] | (uint32_t)r.data[29] << 8 |
                        (uint32_t)r.data[30] << 16 | (uint32_t)r.data[31] << 24;
        if (next == VNET_CURSOR_END) { r.status = VNET_NOT_FOUND; break; }
        if (next <= q.key || count == 32) { fprintf(stderr, "invalid VNET cursor\n"); return 1; }
        q.key = next;
    }
    if (list && r.status == VNET_NOT_FOUND) {
        printf("{\"revision\":%u,\"items\":[", r.revision);
        for (unsigned i = 0; i < count; i++) { if (i) printf(","); vnet_print(&items[i], kind); }
        printf("]}\n"); return 0;
    }
    if (!r.status && mutation && q.operation != VNET_DELETE && q.operation != VNET_ROUTE_DELETE) {
        /* Return complete object state at exactly the mutation's revision. */
        q.key = r.key; q.revision = r.revision;
        q.operation = kind == 0 ? VNET_GET : kind == 1 ? VNET_NIC_GET : VNET_ROUTE_GET;
        if (vnet_call(&q, &r)) return 1;
    }
    vnet_print(&r, kind); printf("\n"); return r.status ? 1 : 0;
}
