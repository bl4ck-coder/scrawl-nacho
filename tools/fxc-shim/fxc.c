/* fxc-shim: lo mínimo de fxc.exe que usa el build.rs de gpui (/T /E /Fh /Vn /O3 archivo),
   con d3dcompiler_47.dll de Windows. Hace falta porque VS BuildTools no trae el Windows SDK
   (y con él fxc.exe). Salida: header con "const BYTE <Vn>[] = { 0x.., ... };" como fxc /Fh. */
#include <windows.h>
#include <d3dcompiler.h>
#include <stdio.h>
#include <wchar.h>
#pragma comment(lib, "d3dcompiler.lib")
int wmain(int argc, wchar_t **argv) {
    const wchar_t *target = 0, *entry = 0, *out = 0, *var = 0, *file = 0;
    for (int i = 1; i < argc; i++) {
        if (!wcscmp(argv[i], L"/T") && i + 1 < argc) target = argv[++i];
        else if (!wcscmp(argv[i], L"/E") && i + 1 < argc) entry = argv[++i];
        else if (!wcscmp(argv[i], L"/Fh") && i + 1 < argc) out = argv[++i];
        else if (!wcscmp(argv[i], L"/Vn") && i + 1 < argc) var = argv[++i];
        else if (argv[i][0] == L'/') {}
        else file = argv[i];
    }
    if (!target || !entry || !out || !var || !file) { fwprintf(stderr, L"fxc-shim: faltan argumentos\n"); return 2; }
    char t[64], e[256];
    WideCharToMultiByte(CP_UTF8, 0, target, -1, t, sizeof t, 0, 0);
    WideCharToMultiByte(CP_UTF8, 0, entry, -1, e, sizeof e, 0, 0);
    ID3DBlob *code = 0, *errs = 0;
    HRESULT hr = D3DCompileFromFile(file, 0, D3D_COMPILE_STANDARD_FILE_INCLUDE, e, t,
                                    D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &code, &errs);
    if (errs) { fprintf(stderr, "%.*s", (int)errs->lpVtbl->GetBufferSize(errs), (char *)errs->lpVtbl->GetBufferPointer(errs)); }
    if (FAILED(hr)) { fprintf(stderr, "fxc-shim: fallo 0x%08lx\n", hr); return 1; }
    FILE *f = _wfopen(out, L"wb");
    if (!f) return 3;
    const unsigned char *p = code->lpVtbl->GetBufferPointer(code);
    size_t n = code->lpVtbl->GetBufferSize(code);
    char vn[256]; WideCharToMultiByte(CP_UTF8, 0, var, -1, vn, sizeof vn, 0, 0);
    fprintf(f, "const BYTE %s[] =\n{\n", vn);
    for (size_t i = 0; i < n; i++) fprintf(f, "%s0x%02x%s", (i % 16) ? "" : "    ", p[i], i + 1 < n ? ((i % 16 == 15) ? ",\n" : ", ") : "\n");
    fprintf(f, "};\n");
    fclose(f);
    return 0;
}
