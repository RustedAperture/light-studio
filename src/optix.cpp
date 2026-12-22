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
    decltype(&cuCtxDestroy_v2) destroy = nullptr;

    ~Session() {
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

extern "C" int denoise_hdr(float* pixels, unsigned width, unsigned height) {
    Session s;
    if (!s.cuda) return -1;
    LOAD(cuInit);
    LOAD(cuDeviceGet);
    LOAD(cuCtxCreate_v2);
    LOAD(cuCtxDestroy_v2);
    LOAD(cuMemAlloc_v2);
    LOAD(cuMemcpyHtoD_v2);
    LOAD(cuMemcpyDtoH_v2);
    s.destroy = cuCtxDestroy_v2;
    CHECK(cuInit(0));
    CUdevice gpu;
    CHECK(cuDeviceGet(&gpu, 0));
    CHECK(cuCtxCreate_v2(&s.context, 0, gpu));
    CHECK(optixInitWithHandle(&s.library));
    CHECK(optixDeviceContextCreate(s.context, nullptr, &s.device));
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
