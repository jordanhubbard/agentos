// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include "pool.h"
#include "worker.h"
#include <fcntl.h>
#include <omp.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <unistd.h>
#include <vulkan/vulkan.h>

// CPU-only applications can omit the shader contract.
#pragma weak pool_shader_probe

#define REQUIRE(expr)                                                          \
  do {                                                                         \
    if (!(expr)) {                                                             \
      fprintf(stderr, "compute rejected %s\n", #expr);                         \
      _exit(3);                                                                \
    }                                                                          \
  } while (0)
#define VK(call) REQUIRE((call) == VK_SUCCESS)

#ifdef CM5_ARM_VULKAN
#include <time.h>
// One process per tile. Emit each checkpoint before the next stage so a
// supervisor kill still leaves the last completed step in the guest log.
static void probe_step(unsigned probe, const char *step) {
  if (!probe)
    return;
  struct timespec now;
  REQUIRE(clock_gettime(CLOCK_MONOTONIC, &now) == 0);
  fprintf(stderr, "CM5_PROBE_STEP %s %lld\n", step,
          (long long)now.tv_sec * 1000 + now.tv_nsec / 1000000);
}
#else
#define probe_step(probe, step) ((void)0)
#endif

static void dispatch(enum pool_mode mode, uint32_t *words, uint32_t n,
                     const uint32_t *code, size_t bytes,
                     const uint32_t *expected, struct pool_device *admitted) {
  unsigned probe = expected != NULL;
  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO,
                           .apiVersion = VK_API_VERSION_1_2};
  VkInstanceCreateInfo create = {.sType =
                                     VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
                                 .pApplicationInfo = &app};
  VkInstance instance;
  VK(vkCreateInstance(&create, NULL, &instance));
  probe_step(probe, "instance");
  uint32_t count = 8;
  VkPhysicalDevice devices[8], physical = VK_NULL_HANDLE;
  VK(vkEnumeratePhysicalDevices(instance, &count, devices));
  for (uint32_t i = 0; i < count; i++) {
    VkPhysicalDeviceIDProperties ids = {
        .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ID_PROPERTIES};
    VkPhysicalDeviceDriverProperties driver = {
        .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES,
        .pNext = &ids};
    VkPhysicalDeviceProperties2 p = {
        .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2,
        .pNext = &driver};
    vkGetPhysicalDeviceProperties2(devices[i], &p);
    if (p.properties.apiVersion < VK_API_VERSION_1_2)
      continue;
    if ((mode == POOL_SOFTWARE &&
         driver.driverID == VK_DRIVER_ID_MESA_LLVMPIPE &&
         p.properties.deviceType == VK_PHYSICAL_DEVICE_TYPE_CPU) ||
        (mode == POOL_V3DV && driver.driverID == VK_DRIVER_ID_MESA_V3DV &&
         p.properties.deviceType == VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU)) {
      struct pool_device found = {.vendor = p.properties.vendorID,
                                  .model = p.properties.deviceID,
                                  .version = p.properties.driverVersion,
                                  .api = p.properties.apiVersion};
      _Static_assert(sizeof(found.device) == VK_UUID_SIZE, "device UUID");
      _Static_assert(sizeof(found) == 2 * VK_UUID_SIZE + 4 * sizeof(uint32_t),
                     "device comparison must exclude padding");
      memcpy(found.device, ids.deviceUUID, VK_UUID_SIZE);
      memcpy(found.driver, ids.driverUUID, VK_UUID_SIZE);
      if (!probe && memcmp(admitted, &found, sizeof(found)))
        continue;
      REQUIRE(p.properties.limits.maxComputeWorkGroupCount[0] >= n &&
              p.properties.limits.maxStorageBufferRange >= n * sizeof(*words));
      if (probe)
        *admitted = found;
      physical = devices[i];
      break;
    }
  }
  REQUIRE(physical != VK_NULL_HANDLE);
  VkQueueFamilyProperties queues[32];
  count = 32;
  vkGetPhysicalDeviceQueueFamilyProperties(physical, &count, queues);
  uint32_t family = 0;
  while (family < count && !(queues[family].queueFlags & VK_QUEUE_COMPUTE_BIT))
    ++family;
  REQUIRE(family < count);
  float priority = 1;
  VkDeviceQueueCreateInfo qi = {.sType =
                                    VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
                                .queueFamilyIndex = family,
                                .queueCount = 1,
                                .pQueuePriorities = &priority};
  VkDeviceCreateInfo di = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
                           .queueCreateInfoCount = 1,
                           .pQueueCreateInfos = &qi};
  VkDevice device;
  VK(vkCreateDevice(physical, &di, NULL, &device));
  probe_step(probe, "device");
  VkQueue queue;
  vkGetDeviceQueue(device, family, 0, &queue);

  size_t size = n * sizeof(*words);
  VkBufferCreateInfo bi = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
                           .size = size,
                           .usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT,
                           .sharingMode = VK_SHARING_MODE_EXCLUSIVE};
  VkBuffer buffer;
  VK(vkCreateBuffer(device, &bi, NULL, &buffer));
  VkMemoryRequirements req;
  vkGetBufferMemoryRequirements(device, buffer, &req);
  VkPhysicalDeviceMemoryProperties mem;
  vkGetPhysicalDeviceMemoryProperties(physical, &mem);
  uint32_t type = 0, flags = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT |
                             VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
  for (; type < mem.memoryTypeCount; ++type)
    if ((req.memoryTypeBits & (1u << type)) &&
        (mem.memoryTypes[type].propertyFlags & flags) == flags)
      break;
  REQUIRE(type < mem.memoryTypeCount);
  VkMemoryAllocateInfo ai = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
                             .allocationSize = req.size,
                             .memoryTypeIndex = type};
  VkDeviceMemory memory;
  VK(vkAllocateMemory(device, &ai, NULL, &memory));
  VK(vkBindBufferMemory(device, buffer, memory, 0));
  void *mapped;
  VK(vkMapMemory(device, memory, 0, size, 0, &mapped));

  VkDescriptorSetLayoutBinding binding = {
      .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
      .descriptorCount = 1,
      .stageFlags = VK_SHADER_STAGE_COMPUTE_BIT};
  VkDescriptorSetLayoutCreateInfo li = {
      .sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO,
      .bindingCount = 1,
      .pBindings = &binding};
  VkDescriptorSetLayout layout;
  VK(vkCreateDescriptorSetLayout(device, &li, NULL, &layout));
  VkDescriptorPoolSize ps = {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1};
  VkDescriptorPoolCreateInfo pi = {
      .sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,
      .maxSets = 1,
      .poolSizeCount = 1,
      .pPoolSizes = &ps};
  VkDescriptorPool pool;
  VK(vkCreateDescriptorPool(device, &pi, NULL, &pool));
  VkDescriptorSetAllocateInfo sai = {
      .sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO,
      .descriptorPool = pool,
      .descriptorSetCount = 1,
      .pSetLayouts = &layout};
  VkDescriptorSet set;
  VK(vkAllocateDescriptorSets(device, &sai, &set));
  VkDescriptorBufferInfo db = {buffer, 0, size};
  VkWriteDescriptorSet update = {
      .sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
      .dstSet = set,
      .descriptorCount = 1,
      .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
      .pBufferInfo = &db};

  VkPipelineLayoutCreateInfo pli = {
      .sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
      .setLayoutCount = 1,
      .pSetLayouts = &layout};
  VkPipelineLayout pl;
  VK(vkCreatePipelineLayout(device, &pli, NULL, &pl));
  VkShaderModuleCreateInfo shader = {
      .sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO,
      .codeSize = bytes,
      .pCode = code};
  VkShaderModule module;
  VK(vkCreateShaderModule(device, &shader, NULL, &module));
  VkComputePipelineCreateInfo ci = {
      .sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
      .layout = pl,
      .stage = {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
                .stage = VK_SHADER_STAGE_COMPUTE_BIT,
                .module = module,
                .pName = "main"}};
  VkPipeline pipeline;
  VK(vkCreateComputePipelines(device, VK_NULL_HANDLE, 1, &ci, NULL, &pipeline));
  probe_step(probe, "pipeline");

#ifdef CM5_POOL_TEST
  if (probe && getenv("CM5_SUPERVISOR_FAULT") &&
      !strcmp(getenv("CM5_SUPERVISOR_FAULT"), "stop-probe")) {
    fprintf(stderr, "probe stopped after pipeline\n");
    raise(SIGSTOP);
  }
#endif
  // Probe both the shortest legal tile and the first uneven partition
  // before the full dispatch. Use the exact descriptor range even when
  // the backing allocation is larger. Each previous command pool is
  // destroyed after its fence before reusing the descriptor and memory.
  const uint32_t lengths[] = {POOL_CORES, POOL_CORES + 1, n};
  const unsigned passes = sizeof(lengths) / sizeof(*lengths);
  for (unsigned pass = probe ? 0 : passes - 1; pass < passes; ++pass) {
    uint32_t active = lengths[pass];
    db.range = active * sizeof(*words);
    memcpy(mapped, words, db.range);
    vkUpdateDescriptorSets(device, 1, &update, 0, NULL);
    VkCommandPoolCreateInfo cpi = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
        .queueFamilyIndex = family};
    VkCommandPool commands;
    VK(vkCreateCommandPool(device, &cpi, NULL, &commands));
    VkCommandBufferAllocateInfo cai = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
        .commandPool = commands,
        .level = VK_COMMAND_BUFFER_LEVEL_PRIMARY,
        .commandBufferCount = 1};
    VkCommandBuffer cmd;
    VK(vkAllocateCommandBuffers(device, &cai, &cmd));
    VkCommandBufferBeginInfo begin = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
        .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
    VK(vkBeginCommandBuffer(cmd, &begin));
    vkCmdBindPipeline(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, pipeline);
    vkCmdBindDescriptorSets(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 1, &set,
                            0, NULL);
#ifdef CM5_FIELD_WIDTH
    // Private Mandelbrot fixture. Its SPIR-V bounds the final group by
    // OpArrayLength on the exact descriptor range, including probe tiles.
    vkCmdDispatch(cmd, (active + CM5_FIELD_WIDTH - 1u) / CM5_FIELD_WIDTH, 1, 1);
#else
    vkCmdDispatch(cmd, active, 1, 1);
#endif
    VkMemoryBarrier barrier = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER,
                               .srcAccessMask = VK_ACCESS_SHADER_WRITE_BIT,
                               .dstAccessMask = VK_ACCESS_HOST_READ_BIT};
    vkCmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
                         VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &barrier, 0, NULL, 0,
                         NULL);
    VK(vkEndCommandBuffer(cmd));
    VkSubmitInfo submit = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO,
                           .commandBufferCount = 1,
                           .pCommandBuffers = &cmd};
    VkFenceCreateInfo fi = {.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO};
    VkFence fence;
    VK(vkCreateFence(device, &fi, NULL, &fence));
    VK(vkQueueSubmit(queue, 1, &submit, fence));
    VK(vkWaitForFences(device, 1, &fence, VK_TRUE, UINT64_C(10000000000)));
    if (active == n) {
      probe_step(probe, "fence");
      memcpy(words, mapped, size);
    } else if (memcmp(mapped, expected, db.range)) {
      fprintf(stderr, "compute rejected shader probe width %u\n", active);
      _exit(3);
    }
    vkDestroyFence(device, fence, NULL);
    vkDestroyCommandPool(device, commands, NULL);
  }
  vkDestroyPipeline(device, pipeline, NULL);
  vkDestroyShaderModule(device, module, NULL);
  vkDestroyPipelineLayout(device, pl, NULL);
  vkDestroyDescriptorPool(device, pool, NULL);
  vkDestroyDescriptorSetLayout(device, layout, NULL);
  vkUnmapMemory(device, memory);
  vkDestroyBuffer(device, buffer, NULL);
  vkFreeMemory(device, memory, NULL);
  vkDestroyDevice(device, NULL);
  vkDestroyInstance(instance, NULL);
}

// Backtrack when a later thread needs an earlier thread's first choice.
// Four candidates per thread suffice: its three peers can occupy at most
// three of them. Only the single OpenMP coordinator touches this search.
static int assign_cpus(const cpu_set_t masks[POOL_CORES], int assignment[],
                       unsigned tid) {
  _Static_assert(POOL_CORES == 4, "bounded four-thread admission check");
  if (tid == POOL_CORES)
    return 1;
  unsigned tried = 0;
  for (int cpu = 0; cpu < CPU_SETSIZE && tried < POOL_CORES; cpu++) {
    if (!CPU_ISSET(cpu, &masks[tid]))
      continue;
    tried++;
    unsigned i = 0;
    while (i < tid && assignment[i] != cpu)
      i++;
    if (i != tid)
      continue;
    assignment[tid] = cpu;
    if (assign_cpus(masks, assignment, tid + 1))
      return 1;
  }
  return 0;
}

// An open descriptor is insufficient. Check the same socket the
// supervisor selected, including after callbacks and driver activity.
static int inherited_claim(uint64_t expected) {
  uint64_t cookie;
  socklen_t size = sizeof(cookie);
  return !getsockopt(CLAIM_FD, SOL_SOCKET, SO_COOKIE, &cookie, &size) &&
         size == sizeof(cookie) && cookie == expected &&
         fcntl(CLAIM_FD, F_GETFD) == FD_CLOEXEC;
}

int compute_tile(void) {
  // A process-local timeout bounds the trusted callback and GPU wait.
  alarm(20);
  // Check the immutable seal set before sampling the length.
  int seals = fcntl(WORK_FD, F_GET_SEALS);
  REQUIRE(seals >= 0 && (seals & WORK_PAGE_SEALS) == WORK_PAGE_SEALS);
  struct stat st;
  REQUIRE(fstat(WORK_FD, &st) == 0 && S_ISREG(st.st_mode) &&
          st.st_size == (off_t)sizeof(struct work_page));
  struct work_page *page =
      mmap(NULL, sizeof(*page), PROT_READ | PROT_WRITE, MAP_SHARED, WORK_FD, 0);
  REQUIRE(page != MAP_FAILED);
  close(WORK_FD);
  REQUIRE(prctl(PR_SET_PDEATHSIG, SIGKILL) == 0 &&
          (uint32_t)getppid() == page->supervisor);
  const uint32_t offset = page->header[OFFSET], n = page->header[LENGTH];
  REQUIRE(tile_range_valid(offset, n));
  REQUIRE(page->stage == CPU_ONLY || page->stage == CPU_THEN_COMPUTE);
  REQUIRE(page->mode == POOL_SOFTWARE || page->mode == POOL_V3DV);
  if (page->stage == CPU_THEN_COMPUTE)
    REQUIRE(page->shader_bytes >= 20 &&
            page->shader_bytes <= sizeof(page->shader) &&
            page->shader_bytes % 4 == 0);
  // The spawn action deliberately passed this descriptor through one
  // exec. Do not let another executable retain it after the tile exits.
  const uint64_t expected_cookie = page->board_cookie;
  const int hardware = page->mode == POOL_V3DV;
  if (hardware) {
    REQUIRE(fcntl(CLAIM_FD, F_SETFD, FD_CLOEXEC) == 0);
    REQUIRE(inherited_claim(expected_cookie));
  } else {
    REQUIRE(!expected_cookie);
  }
#ifdef CM5_POOL_TEST
  const char *early = getenv("CM5_SUPERVISOR_FAULT");
  if (page->probe && early && !strcmp(early, "empty-probe"))
    _exit(0);
#endif
  probe_step(page->probe && page->stage == CPU_THEN_COMPUTE, "begin");
  cpu_set_t masks[POOL_CORES];
  int assignment[POOL_CORES];
  unsigned workers = 0;
#pragma omp parallel num_threads(POOL_CORES) reduction(| : workers)
  {
    unsigned tid = omp_get_thread_num();
    if (page->mode == POOL_V3DV) {
      REQUIRE(omp_get_num_threads() == POOL_CORES);
      REQUIRE(sched_getaffinity(0, sizeof(masks[tid]), &masks[tid]) == 0);
#pragma omp barrier
#pragma omp single
      {
        REQUIRE(assign_cpus(masks, assignment, 0));
      }
      cpu_set_t target, actual;
      CPU_ZERO(&target);
      CPU_SET(assignment[tid], &target);
      REQUIRE(sched_setaffinity(0, sizeof(target), &target) == 0);
      REQUIRE(sched_getaffinity(0, sizeof(actual), &actual) == 0 &&
              CPU_EQUAL(&actual, &target));
#pragma omp barrier
    }
#pragma omp for schedule(static)
    for (uint32_t i = 0; i < n; i++) {
      workers |= 1u << tid;
      if (!page->probe)
        page->data[i] = pool_transform(page->data[i], offset + i);
    }
    // Restore the original masks before Vulkan can create driver threads.
    if (page->mode == POOL_V3DV)
      REQUIRE(sched_setaffinity(0, sizeof(masks[tid]), &masks[tid]) == 0);
  }
  REQUIRE(workers == (1u << POOL_CORES) - 1);
  if (page->stage == CPU_THEN_COMPUTE) {
    uint32_t *expected = NULL;
    if (page->probe) {
      REQUIRE(pool_shader_probe && n == POOL_MAX_CHUNK);
      expected = malloc(n * sizeof(*expected));
      REQUIRE(expected);
      for (uint32_t i = 0; i < n; ++i)
        expected[i] = pool_shader_probe(i, &page->data[i]);
    }
    probe_step(page->probe, "reference");
    if (hardware)
      REQUIRE(inherited_claim(expected_cookie));
    dispatch(page->mode, page->data, n, page->shader, page->shader_bytes,
             expected, &page->device);
    if (expected) {
#ifdef CM5_POOL_TEST
      const char *inject = getenv("CM5_SUPERVISOR_FAULT");
      if (inject && !strcmp(inject, "probe-tail"))
        page->data[n - 1] ^= 1;
#endif
      REQUIRE(!memcmp(page->data, expected, n * sizeof(*expected)));
      free(expected);
      probe_step(page->probe, "verified");
    }
#ifdef CM5_ARM_VULKAN
    // Disposable VM serial only. Keep probes separate from credited work.
    if (page->probe)
      fprintf(stderr, "CM5_SHADER_READY %u\n", n);
    else
      fprintf(stderr, "CM5_DISPATCH %u %u %u %u\n", page->header[MAP], offset,
              n, page->header[ATTEMPT]);
#endif
  }
#ifdef CM5_POOL_TEST
  // Kill after modifying the entire tile. A retry must use original input.
  const char *fault = getenv("CM5_TILE_FAULT");
  const char *worker_fault = getenv("CM5_SUPERVISOR_FAULT");
  if (page->header[MAP] == 5 && !page->header[ATTEMPT] &&
      ((offset == 8193 && worker_fault && !strcmp(worker_fault, "stop-tile")) ||
       (!offset && fault && !strcmp(fault, "stopped")))) {
    page->data[n - 1] ^= 1;
    fprintf(stderr, "tile stopped after dispatch\n");
    raise(SIGSTOP);
  }
  if (fault && !strcmp(fault, "remote") && page->header[MAP] == 5 &&
      offset == 8193 && !page->header[ATTEMPT])
    raise(SIGKILL);
  if (fault && page->header[MAP] == 5 && offset == 0) {
    if (!strcmp(fault, "slow"))
      sleep(2);
    if (!strcmp(fault, "twice") ||
        (!strcmp(fault, "once") && !page->header[ATTEMPT]))
      raise(SIGKILL);
  }

  // A valid result buffer alone cannot certify a successful return.
  if (!page->probe && early && !strcmp(early, "empty-tile"))
    _exit(0);
#endif
  if (hardware)
    REQUIRE(inherited_claim(expected_cookie));
  __atomic_store_n(&page->completed, 1, __ATOMIC_RELEASE);
#ifdef CM5_POOL_TEST
  // Damage only the completed request. Keep every computed word intact.
  if (!page->probe && worker_fault && !strncmp(worker_fault, "receipt-", 8)) {
    const char *field = worker_fault + 8;
    if (!strcmp(field, "shader")) {
      REQUIRE(page->shader_bytes >= 20);
      page->shader[page->shader_bytes / 4 - 1] ^= 1;
    } else if (!strcmp(field, "length"))
      page->shader_bytes = UINT32_MAX;
    else if (!strcmp(field, "device"))
      page->device.device[15] ^= 1;
    else if (!strcmp(field, "mode"))
      page->mode ^= 1;
    else if (!strcmp(field, "stage"))
      page->stage ^= 1;
    else if (!strcmp(field, "supervisor"))
      page->supervisor = 0;
    else if (!strcmp(field, "probe"))
      page->probe = 1;
    else if (!strcmp(field, "attempt"))
      page->header[ATTEMPT] ^= 1;
    else
      REQUIRE(0);
    fprintf(stderr, "changed completed tile %s at %u\n", field, offset);
  }
#endif
  return 0;
}
