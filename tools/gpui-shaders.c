#define COBJMACROS
#include <d3dcompiler.h>
#include <stdio.h>

// Match gpui_renderer_d3d11's release entry points, profiles and /O3 flag.
static int compile(const char *module, int is_pixel) {
    char entry[80], path[80];
    snprintf(entry, sizeof entry, "%s_%s", module, is_pixel ? "fragment" : "vertex");
    snprintf(path, sizeof path, "cso/%s_%s.cso", module, is_pixel ? "ps" : "vs");
    ID3DBlob *code = NULL, *messages = NULL;
    HRESULT result = D3DCompileFromFile(L"shaders.hlsl", NULL, NULL, entry,
        is_pixel ? "ps_4_1" : "vs_4_1", D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &code, &messages);
    if (messages) {
        fprintf(stderr, "%s", (const char *)ID3D10Blob_GetBufferPointer(messages));
        ID3D10Blob_Release(messages);
    }
    if (FAILED(result)) {
        fprintf(stderr, "Could not compile %s (0x%08lx)\n", entry, (unsigned long)result);
        return 1;
    }
    FILE *out = fopen(path, "wb");
    if (!out || fwrite(ID3D10Blob_GetBufferPointer(code), ID3D10Blob_GetBufferSize(code), 1, out) != 1
             || fclose(out)) {
        perror(path);
        return 1;
    }
    ID3D10Blob_Release(code);
    return 0;
}

int main(void) {
    const char *modules[] = {
        "quad", "opaque_quad", "shadow", "path_tile", "underline",
        "monochrome_sprite", "subpixel_sprite", "polychrome_sprite",
    };
    for (size_t i = 0; i < sizeof modules / sizeof *modules; ++i) {
        if (compile(modules[i], 0) || compile(modules[i], 1)) return 1;
    }
    return 0;
}
