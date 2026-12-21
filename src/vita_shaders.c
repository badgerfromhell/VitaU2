/* The runtime's own GXM programs (items 14, 57, 59, 60 and 92;
 * tools/research-shading/SHADERS.md). VitaSDK has the shader compiler's API
 * (psp2/shacccg.h) but not the compiler: that is the system's
 * libshacccg.suprx, which a user extracts on their own console with
 * ShaRKBR33D into ur0:data/. When it is there, this loads it and compiles
 * the runtime's Cg sources on the device; the runtime keeps each result on
 * the card, so the compile happens once. When it is not, nothing here is
 * called past nfsu2_shader_compiler_start, and every effect keeps the path
 * it had. Written against the SDK header alone, not vitaShaRK. */

#include <malloc.h>
#include <stdlib.h>
#include <string.h>

#include <psp2/kernel/modulemgr.h>
#include <psp2/shacccg.h>

static SceUID compiler = -1;
static SceShaccCgSourceFile source;

static SceShaccCgSourceFile *open_source(
    const char *name,
    const SceShaccCgSourceLocation *from,
    const SceShaccCgCompileOptions *options,
    const char **error)
{
    (void)name;
    (void)from;
    (void)options;
    (void)error;
    /* One file, in memory; the sources take no #include. */
    return &source;
}

static void *compiler_alloc(unsigned int size)
{
    return malloc(size);
}

/* Loads the compiler: >= 0 once loaded, else the loader's code, and then no
 * sceShaccCg call may be made. */
int nfsu2_shader_compiler_start(void)
{
    static const char *const paths[] = {
        "ur0:data/libshacccg.suprx",
        "ur0:data/external/libshacccg.suprx",
    };
    int result = -1;
    if (compiler >= 0) {
        return compiler;
    }
    for (unsigned int index = 0; index < 2 && compiler < 0; ++index) {
        result = sceKernelLoadStartModule(paths[index], 0, NULL, 0, NULL, NULL);
        if (result >= 0) {
            compiler = result;
        }
    }
    if (compiler < 0) {
        return result;
    }
    sceShaccCgSetDefaultAllocator(compiler_alloc, free);
    return compiler;
}

/* Compiles `text` as a vertex (fragment 0) or fragment program. On success
 * *program is a 16-byte aligned GXP the caller frees with
 * nfsu2_shader_free, and 0 is returned. The diagnostics, one a line, go
 * into `log` (NUL-terminated, cut to `log_size`). */
int nfsu2_shader_compile(
    const char *text,
    int fragment,
    unsigned char **program,
    unsigned int *size,
    char *log,
    unsigned int log_size)
{
    SceShaccCgCallbackList callbacks;
    SceShaccCgCompileOptions options;
    const SceShaccCgCompileOutput *output;
    unsigned int used = 0;
    int result = -1;

    *program = NULL;
    *size = 0;
    if (log && log_size) {
        log[0] = 0;
    }
    if (compiler < 0 || !text) {
        return -1;
    }
    source.fileName = "<built-in>";
    source.text = text;
    source.size = strlen(text);
    sceShaccCgInitializeCallbackList(&callbacks, SCE_SHACCCG_TRIVIAL);
    callbacks.openFile = open_source;
    sceShaccCgInitializeCompileOptions(&options);
    options.mainSourceFile = source.fileName;
    options.targetProfile = fragment ? SCE_SHACCCG_PROFILE_FP : SCE_SHACCCG_PROFILE_VP;
    options.entryFunctionName = "main";
    options.useFx = 1;
    options.optimizationLevel = 3;
    options.useFastmath = 1;
    options.useFastint = 1;
    output = sceShaccCgCompileProgram(&options, &callbacks, 0);
    if (!output) {
        return -2;
    }
    for (int index = 0; index < output->diagnosticCount && log && log_size; ++index) {
        const SceShaccCgDiagnosticMessage *diagnostic = &output->diagnostics[index];
        const char *level = diagnostic->level == SCE_SHACCCG_DIAGNOSTIC_LEVEL_ERROR
            ? "error"
            : diagnostic->level == SCE_SHACCCG_DIAGNOSTIC_LEVEL_WARNING ? "warning" : "info";
        unsigned int line = diagnostic->location ? diagnostic->location->lineNumber : 0;
        const char *message = diagnostic->message ? diagnostic->message : "";
        /* "level line: message; " without snprintf's weight. */
        const char *parts[4] = { level, " ", "", ": " };
        char number[12];
        unsigned int digits = 0;
        char reversed[12];
        do {
            reversed[digits++] = (char)('0' + line % 10);
            line /= 10;
        } while (line && digits < sizeof(reversed));
        for (unsigned int at = 0; at < digits; ++at) {
            number[at] = reversed[digits - 1 - at];
        }
        number[digits] = 0;
        parts[2] = number;
        for (unsigned int part = 0; part < 4; ++part) {
            for (const char *c = parts[part]; *c && used + 1 < log_size; ++c) {
                log[used++] = *c;
            }
        }
        for (const char *c = message; *c && used + 1 < log_size; ++c) {
            log[used++] = *c == '\n' ? ' ' : *c;
        }
        for (const char *c = "; "; *c && used + 1 < log_size; ++c) {
            log[used++] = *c;
        }
        log[used] = 0;
    }
    if (output->programData && output->programSize) {
        unsigned char *copy = memalign(16, output->programSize);
        if (copy) {
            memcpy(copy, output->programData, output->programSize);
            *program = copy;
            *size = output->programSize;
            result = 0;
        } else {
            result = -3;
        }
    }
    sceShaccCgDestroyCompileOutput(output);
    return result;
}

void nfsu2_shader_free(void *program)
{
    free(program);
}

/* Unloads the compiler once the last program is compiled. */
void nfsu2_shader_compiler_stop(void)
{
    if (compiler >= 0) {
        sceShaccCgReleaseCompiler();
        sceKernelStopUnloadModule(compiler, 0, NULL, 0, NULL, NULL);
        compiler = -1;
    }
}
