#include <optix.h>

struct Params {
    OptixTraversableHandle world;
    const float4* rays;
    float* distances;
};
extern "C" { __constant__ Params params; }

extern "C" __global__ void __raygen__trace() {
    unsigned i = optixGetLaunchIndex().x;
    float4 a = params.rays[2*i], b = params.rays[2*i+1];
    unsigned distance = 0;
    optixTrace(params.world, make_float3(a.x,a.y,a.z), make_float3(b.x,b.y,b.z),
               0.0001f, 100.f, 0.f, 1, OPTIX_RAY_FLAG_DISABLE_ANYHIT, 0, 1, 0, distance);
    params.distances[i] = __uint_as_float(distance);
}

extern "C" __global__ void __closesthit__distance() {
    optixSetPayload_0(__float_as_uint(optixGetRayTmax()));
}

extern "C" __global__ void __miss__empty() {}
