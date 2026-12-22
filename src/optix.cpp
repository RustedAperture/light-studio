#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <cuda.h>
#include <optix.h>
#include <optix_function_table_definition.h>
#include <optix_stubs.h>

struct Session {
    HMODULE cuda = LoadLibraryExW(L"nvcuda.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    void* library = nullptr;
    CUcontext context = nullptr;
    OptixDeviceContext device = nullptr;
    OptixDenoiser denoiser = nullptr;
    OptixModule module = nullptr;
    OptixProgramGroup groups[3] = {};
    OptixPipeline pipeline = nullptr;
    decltype(&cuCtxDestroy_v2) destroy = nullptr;

    ~Session() {
        if (pipeline) optixPipelineDestroy(pipeline);
        for (auto group : groups) if (group) optixProgramGroupDestroy(group);
        if (module) optixModuleDestroy(module);
        if (denoiser) optixDenoiserDestroy(denoiser);
        if (device) optixDeviceContextDestroy(device);
        if (library) optixUninitWithHandle(library);
        // The private context owns all frame allocations, including partial setup.
        if (context) destroy(context);
        if (cuda) FreeLibrary(cuda);
    }
};

#define LOAD(name) auto name = reinterpret_cast<decltype(&::name)>(reinterpret_cast<void*>(GetProcAddress(s.cuda, #name))); if (!name) return -2
#define CHECK(call) do { int result = (call); if (result) return result; } while (0)

static int initialize(Session& s) {
    if (!s.cuda) return -1;
    LOAD(cuInit);
    LOAD(cuDeviceGet);
    LOAD(cuCtxCreate_v2);
    LOAD(cuCtxDestroy_v2);
    s.destroy = cuCtxDestroy_v2;
    CHECK(cuInit(0));
    CUdevice gpu;
    CHECK(cuDeviceGet(&gpu, 0));
    CHECK(cuCtxCreate_v2(&s.context, 0, gpu));
    CHECK(optixInitWithHandle(&s.library));
    CHECK(optixDeviceContextCreate(s.context, nullptr, &s.device));
    return 0;
}

extern "C" int denoise_hdr(float* pixels, unsigned width, unsigned height) {
    Session s;
    CHECK(initialize(s));
    LOAD(cuMemAlloc_v2);
    LOAD(cuMemcpyHtoD_v2);
    LOAD(cuMemcpyDtoH_v2);
    OptixDenoiserOptions options = {};
    CHECK(optixDenoiserCreate(s.device, OPTIX_DENOISER_MODEL_KIND_HDR, &options, &s.denoiser));
    OptixDenoiserSizes sizes = {};
    CHECK(optixDenoiserComputeMemoryResources(s.denoiser, width, height, &sizes));
    CUdeviceptr state, scratch, input, output;
    const size_t bytes = size_t(width)*height*16;
    const size_t temp = sizes.withoutOverlapScratchSizeInBytes;
    CHECK(cuMemAlloc_v2(&state, sizes.stateSizeInBytes));
    CHECK(cuMemAlloc_v2(&scratch, temp));
    CHECK(cuMemAlloc_v2(&input, bytes));
    CHECK(cuMemAlloc_v2(&output, bytes));
    CHECK(optixDenoiserSetup(s.denoiser, nullptr, width, height, state, sizes.stateSizeInBytes, scratch, temp));
    CHECK(cuMemcpyHtoD_v2(input, pixels, bytes));
    OptixDenoiserLayer layer = {};
    layer.input = {input, width, height, width*16, 16, OPTIX_PIXEL_FORMAT_FLOAT4};
    layer.output = layer.input;
    layer.output.data = output;
    OptixDenoiserGuideLayer guides = {};
    OptixDenoiserParams params = {};
    CHECK(optixDenoiserInvoke(s.denoiser, nullptr, &params, state, sizes.stateSizeInBytes,
                              &guides, &layer, 1, 0, 0, scratch, temp));
    CHECK(cuMemcpyDtoH_v2(pixels, output, bytes));
    return 0;
}

#ifdef LIGHT_TRACE
#include <optix_stack_size.h>

extern "C" int trace_mesh(const char* ptx, size_t length, const float* vertices,
                          unsigned vertex_count, const float* rays, unsigned count,
                          float* distances, double* timings, unsigned rounds) {
    Session s;
    CHECK(initialize(s));
    LOAD(cuMemAlloc_v2);
    LOAD(cuMemcpyHtoD_v2);
    LOAD(cuMemcpyDtoH_v2);
    LOAD(cuCtxSynchronize);
    OptixPipelineCompileOptions options = {};
    options.traversableGraphFlags = OPTIX_TRAVERSABLE_GRAPH_FLAG_ALLOW_SINGLE_GAS;
    options.numPayloadValues = 1;
    options.numAttributeValues = 2;
    options.pipelineLaunchParamsVariableName = "params";
    options.usesPrimitiveTypeFlags = OPTIX_PRIMITIVE_TYPE_FLAGS_TRIANGLE;
    OptixModuleCompileOptions compile = {};
    CHECK(optixModuleCreate(s.device, &compile, &options, ptx, length, nullptr, nullptr, &s.module));
    OptixProgramGroupDesc desc[3] = {};
    desc[0].kind = OPTIX_PROGRAM_GROUP_KIND_RAYGEN;
    desc[0].raygen = {s.module, "__raygen__trace"};
    desc[1].kind = OPTIX_PROGRAM_GROUP_KIND_MISS;
    desc[1].miss = {s.module, "__miss__empty"};
    desc[2].kind = OPTIX_PROGRAM_GROUP_KIND_HITGROUP;
    desc[2].hitgroup.moduleCH = s.module;
    desc[2].hitgroup.entryFunctionNameCH = "__closesthit__distance";
    OptixProgramGroupOptions group_options = {};
    CHECK(optixProgramGroupCreate(s.device, desc, 3, &group_options, nullptr, nullptr, s.groups));
    OptixPipelineLinkOptions link = {};
    link.maxTraceDepth = 1;
    CHECK(optixPipelineCreate(s.device, &options, &link, s.groups, 3, nullptr, nullptr, &s.pipeline));
    OptixStackSizes stack = {};
    for (auto group : s.groups) CHECK(optixUtilAccumulateStackSizes(group, &stack, s.pipeline));
    unsigned traversal, state, continuation;
    CHECK(optixUtilComputeStackSizes(&stack, 1, 0, 0, &traversal, &state, &continuation));
    CHECK(optixPipelineSetStackSize(s.pipeline, traversal, state, continuation, 1));

    constexpr unsigned stride = OPTIX_SBT_RECORD_HEADER_SIZE;
    alignas(OPTIX_SBT_RECORD_ALIGNMENT) char records[3][stride];
    for (int i = 0; i < 3; ++i) CHECK(optixSbtRecordPackHeader(s.groups[i], records[i]));
    OptixShaderBindingTable table = {};
    CHECK(cuMemAlloc_v2(&table.raygenRecord, sizeof(records)));
    CHECK(cuMemcpyHtoD_v2(table.raygenRecord, records, sizeof(records)));
    table.missRecordBase = table.raygenRecord + stride;
    table.hitgroupRecordBase = table.missRecordBase + stride;
    table.missRecordStrideInBytes = table.hitgroupRecordStrideInBytes = stride;
    table.missRecordCount = table.hitgroupRecordCount = 1;

    CUdeviceptr mesh, scratch, gas, launch;
    CHECK(cuMemAlloc_v2(&mesh, vertex_count * 12ull));
    CHECK(cuMemcpyHtoD_v2(mesh, vertices, vertex_count * 12ull));
    unsigned flags = OPTIX_GEOMETRY_FLAG_DISABLE_ANYHIT;
    OptixBuildInput input = {};
    input.type = OPTIX_BUILD_INPUT_TYPE_TRIANGLES;
    auto& triangles = input.triangleArray;
    triangles.vertexBuffers = &mesh;
    triangles.numVertices = vertex_count;
    triangles.vertexFormat = OPTIX_VERTEX_FORMAT_FLOAT3;
    triangles.flags = &flags;
    triangles.numSbtRecords = 1;
    OptixAccelBuildOptions build = {};
    build.buildFlags = OPTIX_BUILD_FLAG_PREFER_FAST_TRACE;
    build.operation = OPTIX_BUILD_OPERATION_BUILD;
    OptixAccelBufferSizes sizes = {};
    CHECK(optixAccelComputeMemoryUsage(s.device, &build, &input, 1, &sizes));
    CHECK(cuMemAlloc_v2(&scratch, sizes.tempSizeInBytes));
    CHECK(cuMemAlloc_v2(&gas, sizes.outputSizeInBytes));
    struct { OptixTraversableHandle world; CUdeviceptr rays, distances; } params;
    CHECK(optixAccelBuild(s.device, nullptr, &build, &input, 1, scratch, sizes.tempSizeInBytes,
                          gas, sizes.outputSizeInBytes, &params.world, nullptr, 0));
    CHECK(cuMemAlloc_v2(&params.rays, count * 32ull));
    CHECK(cuMemcpyHtoD_v2(params.rays, rays, count * 32ull));
    CHECK(cuMemAlloc_v2(&params.distances, count * 4ull));
    CHECK(cuMemAlloc_v2(&launch, sizeof(params)));
    CHECK(cuMemcpyHtoD_v2(launch, &params, sizeof(params)));
    LARGE_INTEGER freq, start, end;
    QueryPerformanceFrequency(&freq);
    for (unsigned i = 0; i <= rounds; ++i) {
        QueryPerformanceCounter(&start);
        CHECK(optixLaunch(s.pipeline, nullptr, launch, sizeof(params), &table, count, 1, 1));
        CHECK(cuCtxSynchronize());
        QueryPerformanceCounter(&end);
        if (i) timings[i-1] = 1000.0 * (end.QuadPart - start.QuadPart) / freq.QuadPart;
    }
    CHECK(cuMemcpyDtoH_v2(distances, params.distances, count * 4ull));
    return 0;
}
#endif
