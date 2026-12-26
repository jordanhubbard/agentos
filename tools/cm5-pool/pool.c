// SPDX-License-Identifier: BSD-2-Clause
#include "pool.h"
#include <mpi.h>
enum pool_mode { POOL_SOFTWARE, POOL_V3DV };
enum { POOL_NODES = 6, POOL_CORES = 4, POOL_MAX_CHUNK = 65535 };
#include <omp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <vulkan/vulkan.h>

static _Noreturn void stop(MPI_Comm group, const char *why) {
  fprintf(stderr, "pool rejected %s\n", why);
  MPI_Abort(group, 2);
  abort();
}

#define REQUIRE(expr)                                                          \
  do {                                                                         \
    if (!(expr))                                                               \
      stop(group, #expr);                                                      \
  } while (0)
#define VK(call) REQUIRE((call) == VK_SUCCESS)

static void dispatch(MPI_Comm group, enum pool_mode mode, uint32_t *words,
                     uint32_t n, const uint32_t *code, size_t bytes) {
  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO,
                           .apiVersion = VK_API_VERSION_1_2};
  VkInstanceCreateInfo create = {.sType =
                                     VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
                                 .pApplicationInfo = &app};
  VkInstance instance;
  VK(vkCreateInstance(&create, NULL, &instance));
  uint32_t count = 8;
  VkPhysicalDevice devices[8], physical = VK_NULL_HANDLE;
  VK(vkEnumeratePhysicalDevices(instance, &count, devices));
  for (uint32_t i = 0; i < count; i++) {
    VkPhysicalDeviceDriverProperties driver = {
        .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES};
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
  memcpy(mapped, words, size);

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
  vkUpdateDescriptorSets(device, 1, &update, 0, NULL);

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

  VkCommandPoolCreateInfo cpi = {.sType =
                                     VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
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
  vkCmdDispatch(cmd, n, 1, 1);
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
  memcpy(words, mapped, size);
  vkDestroyFence(device, fence, NULL);
  vkDestroyCommandPool(device, commands, NULL);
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

// Only this runtime knows which worker owns each range. Each launch has
// one trusted transform and at most one operator-provisioned shader.
static enum pool_mode mode;
static uint32_t shader[16385], shader_bytes;
static void execute(const uint32_t control[3], const uint32_t *input,
                    uint32_t *output) {
  MPI_Comm group = MPI_COMM_WORLD;
  int rank;
  MPI_Comm_rank(group, &rank);
  uint32_t count = control[0];
  REQUIRE(count >= POOL_NODES * POOL_CORES &&
          count <= POOL_NODES * POOL_MAX_CHUNK);
  REQUIRE(control[1] == CPU_ONLY || control[1] == CPU_THEN_COMPUTE);
  int counts[POOL_NODES], offsets[POOL_NODES], cursor = 0;
  for (unsigned i = 0; i < POOL_NODES; ++i) {
    offsets[i] = cursor;
    counts[i] = count / POOL_NODES + (i < count % POOL_NODES);
    cursor += counts[i];
  }
  int n = counts[rank];
  uint32_t *words = calloc(n, sizeof(*words));
  REQUIRE(words);
  if (control[2])
    MPI_Scatterv(input, counts, offsets, MPI_UINT32_T, words, n, MPI_UINT32_T,
                 0, group);
  unsigned workers = 0;
#pragma omp parallel for schedule(static) num_threads(POOL_CORES)              \
    reduction(| : workers)
  for (int i = 0; i < n; ++i) {
    workers |= 1u << omp_get_thread_num();
    words[i] = pool_transform(words[i], offsets[rank] + i);
  }
  REQUIRE(workers == (1u << POOL_CORES) - 1);
  if (control[1] == CPU_THEN_COMPUTE) {
    REQUIRE(shader_bytes);
    dispatch(group, mode, words, n, shader, shader_bytes);
  }
  MPI_Gatherv(words, n, MPI_UINT32_T, output, counts, offsets, MPI_UINT32_T, 0,
              group);
  free(words);
}

void pool_map(enum pool_stage stage, const uint32_t *input, uint32_t *output,
              uint32_t count) {
  MPI_Comm group = MPI_COMM_WORLD;
  REQUIRE(count && output && input != output);
  uint32_t control[] = {count, stage, input != NULL};
  MPI_Bcast(control, 3, MPI_UINT32_T, 0, group);
  execute(control, input, output);
}

int main(int argc, char **argv) {
  int level, rank, size;
  MPI_Init_thread(&argc, &argv, MPI_THREAD_FUNNELED, &level);
  MPI_Comm group = MPI_COMM_WORLD;
  MPI_Comm_rank(group, &rank);
  MPI_Comm_size(group, &size);
  REQUIRE(level >= MPI_THREAD_FUNNELED);
  if (size != POOL_NODES) {
    if (!rank)
      fprintf(stderr, "pool rejected wrong worker count\n");
    MPI_Finalize();
    return 2;
  }
  REQUIRE(argc == 3);
  if (!strcmp(argv[1], "v3dv"))
    mode = POOL_V3DV;
  else
    REQUIRE(!strcmp(argv[1], "software"));
  int selected = mode;
  MPI_Bcast(&selected, 1, MPI_INT, 0, group);
  REQUIRE(selected == (int)mode);
  if (mode == POOL_V3DV) {
    MPI_Comm local;
    MPI_Comm_split_type(group, MPI_COMM_TYPE_SHARED, rank, MPI_INFO_NULL,
                        &local);
    int local_size;
    MPI_Comm_size(local, &local_size);
    MPI_Comm_free(&local);
    int largest;
    MPI_Allreduce(&local_size, &largest, 1, MPI_INT, MPI_MAX, group);
    if (largest != 1) {
      if (!rank)
        fprintf(stderr, "pool rejected duplicate hardware domain\n");
      MPI_Finalize();
      return 2;
    }
  }
  if (!rank && strcmp(argv[2], "-")) {
    FILE *fp = fopen(argv[2], "rb");
    REQUIRE(fp);
    shader_bytes = fread(shader, 1, sizeof(shader), fp);
    REQUIRE(!ferror(fp) && feof(fp) && shader_bytes >= 20 &&
            shader_bytes <= 65536 && !(shader_bytes % 4));
    fclose(fp);
  }
  MPI_Bcast(&shader_bytes, 1, MPI_UINT32_T, 0, group);
  if (shader_bytes) {
    MPI_Bcast(shader, shader_bytes / 4, MPI_UINT32_T, 0, group);
    REQUIRE(shader[0] == 0x07230203u);
  }
  int result = 0;
  uint32_t control[3] = {0};
  if (!rank) {
    result = pool_main();
    MPI_Bcast(control, 3, MPI_UINT32_T, 0, group);
  } else {
    for (;;) {
      MPI_Bcast(control, 3, MPI_UINT32_T, 0, group);
      if (!control[0])
        break;
      execute(control, NULL, NULL);
    }
  }
  MPI_Bcast(&result, 1, MPI_INT, 0, group);
  if (!rank)
    printf(
        "{\"backend\":\"%s\",\"ranks\":6,\"cpu_workers\":24,\"status\":%d}\n",
        argv[1], result);
  MPI_Finalize();
  return result;
}
