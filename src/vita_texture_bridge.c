#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include <psp2/gxm.h>
#include <psp2/kernel/processmgr.h>
#include <psp2/kernel/sysmem.h>
#include <psp2/kernel/threadmgr.h>
#include <vita2d.h>

/* vita_heap_lock.c */
int nfsu2_own_priority(void);

/* Item 8: where a texture upload's time goes, in microseconds, accumulated
 * across every texture this file makes until nfsu2_take_upload_timing reads
 * and clears it. [0] the GPU allocation, [1] the swizzle into GPU memory,
 * [2] GXM's init and validate, [3] how many textures. The record upload
 * reads it once a frame and puts the totals in its record_visual line. */
static uint64_t upload_timing[4];

void nfsu2_take_upload_timing(uint32_t *out)
{
    for (unsigned int index = 0; index < 4; ++index) {
        uint64_t value = upload_timing[index];
        out[index] = value > 0xFFFFFFFFu ? 0xFFFFFFFFu : (uint32_t)value;
        upload_timing[index] = 0;
    }
}

static void count_upload(uint64_t t0, uint64_t t1, uint64_t t2, uint64_t t3)
{
    upload_timing[0] += t1 - t0;
    upload_timing[1] += t2 - t1;
    upload_timing[2] += t3 - t2;
    upload_timing[3] += 1;
}

/* The default/newlib heap used by the previous builds was 128 MiB even when
 * the Vita still reported ample free user memory.  v21 deliberately raises
 * it by 32 MiB; persistent GXM allocations remain outside this heap, so do
 * not consume the complete user-memory pool here.
 *
 * Raised by another 32 MiB on 2026-09-29: since v58 the heap reaches its
 * 160 MiB end in every long run (runs 0054 to 0059), and in run 0058 it
 * broke into 5,246 free pieces that could not hold an 8 MB merge or a car's
 * geometry. The memory outside it never fell below 110 MiB free in those
 * runs, so 80 MiB or more stays for the GPU's textures and the system.
 *
 * Raised by 16 MiB on 2026-10-31: v75's heap reached its 192 MiB end in
 * runs 0217, 0220 and 0224 (196,496 KiB at most) and run 0224 ran out of
 * memory entering a shop, its free part in 8,688 pieces. The memory outside
 * it never fell below 80 MiB free in runs 0215 to 0228 (`user_kib`), so
 * 64 MiB or more stays outside, and the merge's two buffers (16.3 MB each
 * since then, and gone with the merge on 2026-12-26) take 5.4 MB of the 16.
 *
 * Raised by 16 MiB on 2026-11-11: v77.2's races held the heap at its end
 * (arena 212,252 KiB) with 34 to 37 MiB free in up to 2,312 pieces, and 113
 * map loads were refused in runs 0246 and 0250 (item 193); the record
 * worker's kept read block (`KEPT_READ_BYTES`, 8 MiB) is made from it. The
 * memory outside never fell below 72 MiB free in v77.x's runs 0240 to 0260
 * (`user_kib` 73,728), 63 MiB in v76's 0232 to 0239; the periodic memory
 * line now carries the lowest between lines. The vertex heap (40 MiB), the
 * parameter buffer (32 MiB) and the GPU's targets are reserved at boot, the
 * movies' decoder is in phycont or CDRAM, so what stays outside, 56 MiB or
 * more, is for the kernel's fallbacks and the system.
 *
 * Raised by 16 MiB on 2026-12-26: v92 ran out of it twice (runs 0438 and
 * 0449, the arena at 226,932 of its 229,376 KiB), 223 MiB of it taken in run
 * 0436 while the city and a racer loaded together. The memory outside never
 * fell below 43 MiB free in v91's and v92's runs 0400 to 0449 (`user_kib`
 * 44,032), so 27 MiB or more stays there. */
unsigned int _newlib_heap_size_user = 240u * 1024u * 1024u;

/* The main thread's stack, which `vita-elf-create` reads into the process
 * parameters by this name (build.rs keeps it through --gc-sections). The
 * default is 256 KiB, and v76 ran out of it at Continue Career: `main`'s own
 * frame is 198,216 bytes, `load_opponent_car`'s 46,936 and
 * `load_player_car`'s 34,056 (three core dumps, 2026-11-08; v75's three were
 * 166,920, 38,720 and 28,088). 1 MiB comes out of the memory outside the
 * heap above. `nfsu2_main_stack` reads it, so the strip that comes before
 * `vita-elf-create` keeps the symbol for it to find. */
unsigned int sceUserMainThreadStackSize = 1024u * 1024u;

/* libvita2d uses these helpers internally. Keeping allocation and release on
 * the same path lets vita2d_free_texture own the returned texture normally. */
extern void *gpu_alloc(
    SceKernelMemBlockType type,
    unsigned int size,
    unsigned int alignment,
    unsigned int attribs,
    SceUID *uid);
extern void gpu_free(SceUID uid);

/* Persistent world vertices live in GPU-readable uncached memory. Unlike the
 * vita2d temporary pool, this allocation survives frame boundaries and is
 * rebuilt only when the streamed resident set changes. */
void *nfsu2_create_world_vertex_buffer(
    const void *source,
    unsigned int size,
    SceUID *uid_out)
{
    if (uid_out) {
        *uid_out = -1;
    }
    if (!source || !size || !uid_out) {
        return NULL;
    }

    void *destination = gpu_alloc(
        SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE,
        size,
        4u,
        SCE_GXM_MEMORY_ATTRIB_READ,
        uid_out);
    if (!destination) {
        *uid_out = -1;
        return NULL;
    }

    memcpy(destination, source, size);
    return destination;
}

void *nfsu2_allocate_world_vertex_buffer(
    unsigned int size,
    SceUID *uid_out)
{
    if (uid_out) {
        *uid_out = -1;
    }
    if (!size || !uid_out) {
        return NULL;
    }
    void *destination = gpu_alloc(
        SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE,
        size,
        4u,
        SCE_GXM_MEMORY_ATTRIB_READ,
        uid_out);
    if (!destination) {
        *uid_out = -1;
        return NULL;
    }
    return destination;
}

void nfsu2_free_world_vertex_buffer(void *data, SceUID uid)
{
    (void)data;
    if (uid >= 0) {
        gpu_free(uid);
    }
}

/* The textures' heap (item 8): one block of the textures' own memory type,
 * reserved once, which the runtime sub-allocates. vita2d gives every
 * texture a memory block of its own, one kernel call and one GXM mapping
 * each, and a CDRAM block is 256 KiB at the least, so run 0060's records
 * put 15 new textures of 624 KiB in about 3.8 MiB and the free CDRAM was 0
 * right after the first world. */
void *nfsu2_allocate_texture_heap(unsigned int size, SceUID *uid_out)
{
    if (uid_out) {
        *uid_out = -1;
    }
    if (!size || !uid_out) {
        return NULL;
    }
    void *block = gpu_alloc(
        vita2d_texture_get_alloc_memblock_type(),
        size,
        SCE_GXM_TEXTURE_ALIGNMENT,
        SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE,
        uid_out);
    if (!block) {
        *uid_out = -1;
    }
    return block;
}

/* A texture's storage: `given`, out of the heap, with no block of its own
 * (a UID of -1, which vita2d_free_texture's gpu_free passes over), or its
 * own block as vita2d allocates one. */
static void *texture_storage(void *given, unsigned int size, unsigned int alignment, SceUID *uid)
{
    if (given) {
        *uid = -1;
        return given;
    }
    return gpu_alloc(
        vita2d_texture_get_alloc_memblock_type(),
        size,
        alignment,
        SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE,
        uid);
}

static void release_storage(SceUID uid)
{
    if (uid >= 0) {
        gpu_free(uid);
    }
}

/* vita2d_create_empty_texture's RGBA texture over `memory`, ALIGN(w, 8) h 4
 * bytes out of the heap; NULL memory allocates as vita2d does. */
vita2d_texture *nfsu2_create_rgba_texture(void *memory, unsigned int width, unsigned int height)
{
    if (!width || !height) {
        return NULL;
    }
    if (!memory) {
        return vita2d_create_empty_texture(width, height);
    }
    vita2d_texture *texture = calloc(1, sizeof(*texture));
    if (!texture) {
        return NULL;
    }
    texture->data_UID = -1;
    memset(memory, 0, ((width + 7u) & ~7u) * height * 4u);
    if (sceGxmTextureInitLinear(
            &texture->gxm_tex,
            memory,
            SCE_GXM_TEXTURE_FORMAT_A8B8G8R8,
            width,
            height,
            0) < 0) {
        free(texture);
        return NULL;
    }
    return texture;
}

/* NFSU2 world meshes deliberately use UVs outside 0..1, especially long
 * road strips. libvita2d's empty RGBA texture path and our native UBC path do
 * not share an explicit address-mode policy, so apply the world sampler state
 * after either constructor. Clamp-to-edge turns one border texel into the
 * long streaks seen on hardware. */
int nfsu2_configure_world_texture(vita2d_texture *texture)
{
    if (!texture) {
        return SCE_GXM_ERROR_INVALID_POINTER;
    }
    int result = sceGxmTextureSetUAddrMode(
        &texture->gxm_tex,
        SCE_GXM_TEXTURE_ADDR_REPEAT);
    if (result < 0) {
        return result;
    }
    result = sceGxmTextureSetVAddrMode(
        &texture->gxm_tex,
        SCE_GXM_TEXTURE_ADDR_REPEAT);
    if (result < 0) {
        return result;
    }
    return sceGxmTextureValidate(&texture->gxm_tex);
}

enum {
    DIAG_STANDARD_INIT = 0,
    DIAG_STANDARD_INITIAL_VALIDATE,
    DIAG_STANDARD_MAG_FILTER,
    DIAG_STANDARD_MIN_FILTER,
    DIAG_STANDARD_MIP_FILTER,
    DIAG_STANDARD_MIP_COUNT,
    DIAG_STANDARD_FINAL_VALIDATE,
    DIAG_ARBITRARY_INIT,
    DIAG_ARBITRARY_INITIAL_VALIDATE,
    DIAG_ARBITRARY_MAG_FILTER,
    DIAG_ARBITRARY_MIN_FILTER,
    DIAG_ARBITRARY_MIP_FILTER,
    DIAG_ARBITRARY_MIP_COUNT,
    DIAG_ARBITRARY_FINAL_VALIDATE,
    DIAG_SELECTED_LAYOUT,
    DIAG_REPORTED_MIP_COUNT,
    DIAG_REPORTED_TYPE,
    DIAG_REPORTED_MIN_FILTER,
    DIAG_REPORTED_MIP_FILTER,
    DIAG_REPORTED_MAG_FILTER,
    DIAG_VALUE_COUNT
};

static void set_diagnostic(int *diagnostics, unsigned int count, unsigned int index, int value)
{
    if (diagnostics && index < count) {
        diagnostics[index] = value;
    }
}

/* `palette` must be non-NULL for palettised formats. GXM validates the
 * palette pointer as part of the texture, so binding it after validation
 * fails every time: the P8 road and sidewalk textures reported init 0 and
 * validate 0x805B001A on all 440 uploads of the v27 hardware run, fell back
 * to RGBA at four times the memory, and never reached the SetPalette call
 * that the caller made afterwards. */
static int configure_ubc_candidate(
    SceGxmTexture *texture,
    const void *texture_data,
    SceGxmTextureFormat format,
    unsigned int width,
    unsigned int height,
    unsigned int mip_levels,
    int arbitrary,
    const void *palette,
    int *diagnostics,
    unsigned int diagnostics_count)
{
    const unsigned int base = arbitrary ? DIAG_ARBITRARY_INIT : DIAG_STANDARD_INIT;
    int result = arbitrary
        ? sceGxmTextureInitSwizzledArbitrary(
              texture,
              texture_data,
              format,
              width,
              height,
              mip_levels)
        : sceGxmTextureInitSwizzled(
              texture,
              texture_data,
              format,
              width,
              height,
              mip_levels);
    set_diagnostic(diagnostics, diagnostics_count, base, result);
    if (result < 0) {
        return result;
    }

    if (palette) {
        result = sceGxmTextureSetPalette(texture, palette);
        if (result < 0) {
            return result;
        }
    }

    set_diagnostic(
        diagnostics,
        diagnostics_count,
        base + 1u,
        sceGxmTextureValidate(texture));
    set_diagnostic(
        diagnostics,
        diagnostics_count,
        base + 2u,
        sceGxmTextureSetMagFilter(texture, SCE_GXM_TEXTURE_FILTER_LINEAR));
    /* Minification and mip selection are separate GXM fields. Passing the
     * combined-looking MIPMAP_LINEAR enum here produced INVALID_VALUE on the
     * real Vita even though the constructor itself succeeded. */
    set_diagnostic(
        diagnostics,
        diagnostics_count,
        base + 3u,
        sceGxmTextureSetMinFilter(texture, SCE_GXM_TEXTURE_FILTER_LINEAR));
    set_diagnostic(
        diagnostics,
        diagnostics_count,
        base + 4u,
        sceGxmTextureSetMipFilter(
            texture,
            mip_levels > 1u
                ? SCE_GXM_TEXTURE_MIP_FILTER_ENABLED
                : SCE_GXM_TEXTURE_MIP_FILTER_DISABLED));
    set_diagnostic(
        diagnostics,
        diagnostics_count,
        base + 5u,
        sceGxmTextureSetMipmapCount(texture, mip_levels));
    result = sceGxmTextureValidate(texture);
    set_diagnostic(diagnostics, diagnostics_count, base + 6u, result);
    return result;
}

/* libvita2d normally starts GXM through sceGxmInitialize, whose public
 * contract only accepts the default flag set. UBC formats are extended
 * formats, so route that one initialization call through the flags-aware
 * entry point while preserving every parameter chosen by libvita2d. */
/* Item 62, REPORT-gpu A2: GXM's parameter buffer, Developer > Camera's
 * choice set before vita2d starts (0 keeps vita2d's, GXM's 16 MiB default).
 * A buffer a dense view at 4x fills renders the scene in parts, storing and
 * reloading colour and depth. A size GXM refuses falls back to vita2d's. */
static unsigned int parameter_buffer_wanted;
static unsigned int parameter_buffer_used;
static int parameter_buffer_refused;

void nfsu2_set_parameter_buffer_size(unsigned int bytes)
{
    parameter_buffer_wanted = bytes;
}

/* The size GXM started with (0 if it refused every one) and what refused
 * the wanted size, or 0. */
void nfsu2_parameter_buffer_state(unsigned int *used, int *refused)
{
    *used = parameter_buffer_used;
    *refused = parameter_buffer_refused;
}

int __wrap_sceGxmInitialize(const SceGxmInitializeParams *params)
{
    if (!params) {
        return SCE_GXM_ERROR_INVALID_POINTER;
    }

    SceGxmInitializeParams extended = *params;
    extended.flags |= SCE_GXM_INITIALIZE_FLAG_EXTENDED_FORMAT;
    if (parameter_buffer_wanted) {
        extended.parameterBufferSize = parameter_buffer_wanted;
    }
    int result = sceGxmVshInitialize(&extended);
    if (result < 0 && extended.parameterBufferSize != params->parameterBufferSize) {
        parameter_buffer_refused = result;
        extended.parameterBufferSize = params->parameterBufferSize;
        result = sceGxmVshInitialize(&extended);
    }
    parameter_buffer_used = result < 0 ? 0u : extended.parameterBufferSize;
    return result;
}

static uint32_t part1_by_1(uint32_t value)
{
    value &= 0x0000ffffu;
    value = (value ^ (value << 8)) & 0x00ff00ffu;
    value = (value ^ (value << 4)) & 0x0f0f0f0fu;
    value = (value ^ (value << 2)) & 0x33333333u;
    value = (value ^ (value << 1)) & 0x55555555u;
    return value;
}

static uint32_t minimum_u32(uint32_t left, uint32_t right)
{
    return left < right ? left : right;
}

/* The inverse of part1_by_1: the even bits of `value` packed down. */
static uint32_t compact1_by_1(uint32_t value)
{
    value &= 0x55555555u;
    value = (value ^ (value >> 1)) & 0x33333333u;
    value = (value ^ (value >> 2)) & 0x0f0f0f0fu;
    value = (value ^ (value >> 4)) & 0x00ff00ffu;
    value = (value ^ (value >> 8)) & 0x0000ffffu;
    return value;
}

/* A destination element's place in the source grid (REPORT-cpu 2.7): within
 * its square tile the element's x is in the odd bits and its y in the even
 * ones; the tiles lie side by side along the longer side, whichever it is. */
static void swizzle_place(
    uint32_t index,
    uint32_t tile_size,
    uint32_t tile_mask,
    uint32_t tile_shift,
    int tiles_across,
    uint32_t *x,
    uint32_t *y)
{
    const uint32_t within = index & tile_mask;
    const uint32_t tile = index >> tile_shift;
    *x = compact1_by_1(within >> 1);
    *y = compact1_by_1(within);
    if (tiles_across) {
        *x += tile * tile_size;
    } else {
        *y += tile * tile_size;
    }
}

static uint32_t log2_u32(uint32_t value)
{
    uint32_t shift = 0u;
    while ((1u << shift) < value) {
        ++shift;
    }
    return shift;
}

/* GXM's UBC samplers address each 4x4 BC block as one element in a
 * Morton-swizzled block grid. The source TPK stores those blocks row-major.
 * All dimensions in the selected test chain are powers of two, including the
 * block grid, so rectangular mips are handled as adjacent square Morton tiles.
 *
 * A side that is not a whole number of tiles would address its last, partial
 * tile as a whole one and write past the mip (80 by 64 texels: block 351 of
 * 320), so such a grid is refused and the texture takes the RGBA path. */
static int swizzle_ubc_mip(
    uint8_t *destination,
    const uint8_t *source,
    uint32_t width,
    uint32_t height,
    uint32_t block_bytes)
{
    const uint32_t blocks_wide = (width + 3u) / 4u;
    const uint32_t blocks_high = (height + 3u) / 4u;
    const uint32_t tile_size = minimum_u32(blocks_wide, blocks_high);
    if (!blocks_wide || !blocks_high || !tile_size ||
        (tile_size & (tile_size - 1u)) != 0u ||
        blocks_wide % tile_size != 0u || blocks_high % tile_size != 0u) {
        return -1;
    }

    /* The destination written in order, each block gathered from the
     * row-major source (REPORT-cpu 2.7). */
    const uint32_t tile_mask = tile_size * tile_size - 1u;
    const uint32_t tile_shift = 2u * log2_u32(tile_size);
    const int tiles_across = blocks_wide > blocks_high;
    const uint32_t blocks = blocks_wide * blocks_high;
    for (uint32_t index = 0; index < blocks; ++index) {
        uint32_t x;
        uint32_t y;
        swizzle_place(index, tile_size, tile_mask, tile_shift, tiles_across, &x, &y);
        memcpy(destination + index * block_bytes, source + (y * blocks_wide + x) * block_bytes,
            block_bytes);
    }

    return 0;
}

static int swizzle_ubc_chain(
    uint8_t *destination,
    const uint8_t *source,
    uint32_t width,
    uint32_t height,
    uint32_t mip_levels,
    uint32_t payload_size,
    uint32_t block_bytes)
{
    uint32_t offset = 0u;
    for (uint32_t level = 0; level < mip_levels; ++level) {
        const uint32_t blocks_wide = (width + 3u) / 4u;
        const uint32_t blocks_high = (height + 3u) / 4u;
        const uint32_t mip_size = blocks_wide * blocks_high * block_bytes;
        if (mip_size > payload_size - offset ||
            swizzle_ubc_mip(destination + offset, source + offset, width, height, block_bytes) < 0) {
            return -1;
        }
        offset += mip_size;
        width = width > 1u ? width / 2u : 1u;
        height = height > 1u ? height / 2u : 1u;
    }

    return offset == payload_size ? 0 : -1;
}

static int swizzle_p8_mip(
    uint8_t *destination,
    const uint8_t *source,
    uint32_t width,
    uint32_t height)
{
    const uint32_t tile_size = minimum_u32(width, height);
    /* As the UBC grid: a partial last tile would be written whole. */
    if (!width || !height || !tile_size ||
        (tile_size & (tile_size - 1u)) != 0u ||
        width % tile_size != 0u || height % tile_size != 0u) {
        return -1;
    }

    const uint32_t tile_mask = tile_size * tile_size - 1u;
    const uint32_t tile_shift = 2u * log2_u32(tile_size);
    const int tiles_across = width > height;
    const uint32_t texels = width * height;
    if (tile_size < 2u) {
        /* A row or a column: the element is the texel. */
        memcpy(destination, source, texels);
        return 0;
    }
    /* The destination written in order, four texels a word (REPORT-cpu
     * 2.7): from a word's first, (x, y), its others are (x, y + 1),
     * (x + 1, y) and (x + 1, y + 1). */
    uint32_t *words = (uint32_t *)destination;
    for (uint32_t index = 0; index < texels; index += 4u) {
        uint32_t x;
        uint32_t y;
        swizzle_place(index, tile_size, tile_mask, tile_shift, tiles_across, &x, &y);
        const uint8_t *row = source + y * width + x;
        words[index >> 2] = (uint32_t)row[0] | ((uint32_t)row[width] << 8) |
            ((uint32_t)row[1] << 16) | ((uint32_t)row[width + 1] << 24);
    }
    return 0;
}

static int swizzle_p8_chain(
    uint8_t *destination,
    const uint8_t *source,
    uint32_t width,
    uint32_t height,
    uint32_t mip_levels,
    uint32_t payload_size)
{
    uint32_t offset = 0u;
    for (uint32_t level = 0; level < mip_levels; ++level) {
        const uint32_t mip_size = width * height;
        if (mip_size > payload_size - offset ||
            swizzle_p8_mip(destination + offset, source + offset, width, height) < 0) {
            return -1;
        }
        offset += mip_size;
        width = width > 1u ? width / 2u : 1u;
        height = height > 1u ? height / 2u : 1u;
    }
    return offset == payload_size ? 0 : -1;
}

vita2d_texture *nfsu2_create_p8_texture(
    void *memory,
    void *palette_memory,
    unsigned int width,
    unsigned int height,
    unsigned int mip_levels,
    const void *indices,
    unsigned int indices_size,
    const void *palette_rgba,
    unsigned int palette_size,
    int *init_result,
    int *validate_result)
{
    if (init_result) {
        *init_result = -1;
    }
    if (validate_result) {
        *validate_result = -1;
    }
    if (!indices || !indices_size || !palette_rgba || palette_size != 1024u ||
        !width || !height || !mip_levels) {
        return NULL;
    }

    vita2d_texture *texture = calloc(1, sizeof(*texture));
    if (!texture) {
        return NULL;
    }
    uint64_t t0 = sceKernelGetProcessTimeWide();
    void *texture_data = texture_storage(
        memory, indices_size, SCE_GXM_TEXTURE_ALIGNMENT, &texture->data_UID);
    if (!texture_data) {
        free(texture);
        return NULL;
    }
    void *palette_data = texture_storage(
        memory ? palette_memory : NULL,
        palette_size,
        SCE_GXM_PALETTE_ALIGNMENT,
        &texture->palette_UID);
    if (!palette_data) {
        release_storage(texture->data_UID);
        free(texture);
        return NULL;
    }
    /* vita2d_free_texture frees a palette whose UID is not 0. */
    if (texture->palette_UID < 0) {
        texture->palette_UID = 0;
    }
    uint64_t t1 = sceKernelGetProcessTimeWide();
    memcpy(palette_data, palette_rgba, palette_size);
    if (swizzle_p8_chain(
            texture_data,
            (const uint8_t *)indices,
            width,
            height,
            mip_levels,
            indices_size) < 0) {
        release_storage(texture->palette_UID ? texture->palette_UID : -1);
        release_storage(texture->data_UID);
        free(texture);
        return NULL;
    }

    uint64_t t2 = sceKernelGetProcessTimeWide();
    int diagnostics[DIAG_VALUE_COUNT];
    for (unsigned int index = 0; index < DIAG_VALUE_COUNT; ++index) {
        diagnostics[index] = -1;
    }
    int result = configure_ubc_candidate(
        &texture->gxm_tex,
        texture_data,
        SCE_GXM_TEXTURE_FORMAT_P8_ABGR,
        width,
        height,
        mip_levels,
        0,
        palette_data,
        diagnostics,
        DIAG_VALUE_COUNT);
    count_upload(t0, t1, t2, sceKernelGetProcessTimeWide());
    if (init_result) {
        *init_result = diagnostics[DIAG_STANDARD_INIT];
    }
    if (validate_result) {
        *validate_result = result;
    }
    if (result < 0) {
        release_storage(texture->palette_UID ? texture->palette_UID : -1);
        release_storage(texture->data_UID);
        free(texture);
        return NULL;
    }
    return texture;
}

vita2d_texture *nfsu2_create_ubc_texture(
    void *memory,
    unsigned int width,
    unsigned int height,
    unsigned int mip_levels,
    unsigned int format_code,
    const void *payload,
    unsigned int payload_size,
    int *init_result,
    int *validate_result,
    int *diagnostics,
    unsigned int diagnostics_count)
{
    if (init_result) {
        *init_result = -1;
    }
    if (validate_result) {
        *validate_result = -1;
    }
    if (diagnostics) {
        for (unsigned int index = 0; index < diagnostics_count; ++index) {
            diagnostics[index] = -1;
        }
    }
    SceGxmTextureFormat format;
    uint32_t block_bytes;
    switch (format_code) {
    case 1u:
        format = SCE_GXM_TEXTURE_FORMAT_UBC1_ABGR;
        block_bytes = 8u;
        break;
    case 3u:
        format = SCE_GXM_TEXTURE_FORMAT_UBC2_ABGR;
        block_bytes = 16u;
        break;
    case 5u:
        format = SCE_GXM_TEXTURE_FORMAT_UBC3_ABGR;
        block_bytes = 16u;
        break;
    default:
        return NULL;
    }
    if (!payload || !payload_size || !width || !height || !mip_levels) {
        return NULL;
    }

    vita2d_texture *texture = calloc(1, sizeof(*texture));
    if (!texture) {
        return NULL;
    }

    uint64_t t0 = sceKernelGetProcessTimeWide();
    void *texture_data = texture_storage(
        memory, payload_size, SCE_GXM_TEXTURE_ALIGNMENT, &texture->data_UID);
    if (!texture_data) {
        free(texture);
        return NULL;
    }

    uint64_t t1 = sceKernelGetProcessTimeWide();
    if (swizzle_ubc_chain(
            texture_data,
            (const uint8_t *)payload,
            width,
            height,
            mip_levels,
            payload_size,
            block_bytes) < 0) {
        release_storage(texture->data_UID);
        free(texture);
        return NULL;
    }

    uint64_t t2 = sceKernelGetProcessTimeWide();
    int result = configure_ubc_candidate(
        &texture->gxm_tex,
        texture_data,
        format,
        width,
        height,
        mip_levels,
        0,
        NULL,
        diagnostics,
        diagnostics_count);
    if (result >= 0) {
        set_diagnostic(diagnostics, diagnostics_count, DIAG_SELECTED_LAYOUT, 1);
        if (init_result) {
            *init_result = diagnostics && DIAG_STANDARD_INIT < diagnostics_count
                ? diagnostics[DIAG_STANDARD_INIT]
                : 0;
        }
        if (validate_result) {
            *validate_result = result;
        }
    } else {
        result = configure_ubc_candidate(
            &texture->gxm_tex,
            texture_data,
            format,
            width,
            height,
            mip_levels,
            1,
            NULL,
            diagnostics,
            diagnostics_count);
        if (init_result) {
            *init_result = diagnostics && DIAG_ARBITRARY_INIT < diagnostics_count
                ? diagnostics[DIAG_ARBITRARY_INIT]
                : result;
        }
        if (validate_result) {
            *validate_result = result;
        }
        if (result >= 0) {
            set_diagnostic(diagnostics, diagnostics_count, DIAG_SELECTED_LAYOUT, 2);
        }
    }
    count_upload(t0, t1, t2, sceKernelGetProcessTimeWide());

    if (result < 0) {
        release_storage(texture->data_UID);
        free(texture);
        return NULL;
    }

    set_diagnostic(
        diagnostics,
        diagnostics_count,
        DIAG_REPORTED_MIP_COUNT,
        (int)sceGxmTextureGetMipmapCount(&texture->gxm_tex));
    set_diagnostic(
        diagnostics,
        diagnostics_count,
        DIAG_REPORTED_TYPE,
        (int)sceGxmTextureGetType(&texture->gxm_tex));
    set_diagnostic(
        diagnostics,
        diagnostics_count,
        DIAG_REPORTED_MIN_FILTER,
        (int)sceGxmTextureGetMinFilter(&texture->gxm_tex));
    set_diagnostic(
        diagnostics,
        diagnostics_count,
        DIAG_REPORTED_MIP_FILTER,
        (int)sceGxmTextureGetMipFilter(&texture->gxm_tex));
    set_diagnostic(
        diagnostics,
        diagnostics_count,
        DIAG_REPORTED_MAG_FILTER,
        (int)sceGxmTextureGetMagFilter(&texture->gxm_tex));

    /* Reassert the selected sampler state after recording its getters. */
    sceGxmTextureSetMagFilter(&texture->gxm_tex, SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetMinFilter(
        &texture->gxm_tex,
        SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetMipFilter(
        &texture->gxm_tex,
        mip_levels > 1u
            ? SCE_GXM_TEXTURE_MIP_FILTER_ENABLED
            : SCE_GXM_TEXTURE_MIP_FILTER_DISABLED);

    return texture;
}

/* libvita2d's own globals, which its source files share through its private
 * shared.h. The two draws below read exactly what vita2d_draw_array and
 * vita2d_draw_array_textured read, so vita2d_set_blend_mode_add, which swaps
 * these fragment programs, and the projection the runtime writes into
 * _vita2d_ortho_matrix both carry over unchanged. */
extern SceGxmContext *_vita2d_context;
extern SceGxmVertexProgram *_vita2d_colorVertexProgram;
extern SceGxmFragmentProgram *_vita2d_colorFragmentProgram;
extern SceGxmVertexProgram *_vita2d_textureVertexProgram;
extern SceGxmFragmentProgram *_vita2d_textureTintFragmentProgram;
extern const SceGxmProgramParameter *_vita2d_colorWvpParam;
extern const SceGxmProgramParameter *_vita2d_textureWvpParam;
extern const SceGxmProgramParameter *_vita2d_textureTintColorParam;
extern float _vita2d_ortho_matrix[4 * 4];

/* Item 86: run 0070's switch to the Hummer ended every later frame's scene,
 * and the log could say only that each draw was refused (NOT_WITHIN_SCENE):
 * vita2d_start_drawing and vita2d_end_drawing throw away what
 * sceGxmBeginScene and sceGxmEndScene return. Both are wrapped at link time
 * (build.rs, as sceGxmInitialize is) and keep their last result for the
 * frame's end to read. */
int __real_sceGxmBeginScene(
    SceGxmContext *context,
    unsigned int flags,
    const SceGxmRenderTarget *renderTarget,
    const SceGxmValidRegion *validRegion,
    SceGxmSyncObject *vertexSyncObject,
    SceGxmSyncObject *fragmentSyncObject,
    const SceGxmColorSurface *colorSurface,
    const SceGxmDepthStencilSurface *depthStencil);
int __real_sceGxmEndScene(
    SceGxmContext *context,
    const SceGxmNotification *vertexNotification,
    const SceGxmNotification *fragmentNotification);

static int scene_begin_result;
static int scene_end_result;

/* Over Bright's (vita_bloom.c, item 57): a display scene's render target,
 * surface and depth modes. */
extern const SceGxmRenderTarget *nfsu2_bloom_scene_begins(
    const SceGxmRenderTarget *render_target,
    const SceGxmColorSurface *colour,
    const SceGxmDepthStencilSurface **depth_in_out);

int __wrap_sceGxmBeginScene(
    SceGxmContext *context,
    unsigned int flags,
    const SceGxmRenderTarget *renderTarget,
    const SceGxmValidRegion *validRegion,
    SceGxmSyncObject *vertexSyncObject,
    SceGxmSyncObject *fragmentSyncObject,
    const SceGxmColorSurface *colorSurface,
    const SceGxmDepthStencilSurface *depthStencil)
{
    /* Item 62, A5a: a display scene may take the CDRAM depth instead. */
    renderTarget = nfsu2_bloom_scene_begins(renderTarget, colorSurface, &depthStencil);
    scene_begin_result = __real_sceGxmBeginScene(
        context,
        flags,
        renderTarget,
        validRegion,
        vertexSyncObject,
        fragmentSyncObject,
        colorSurface,
        depthStencil);
    return scene_begin_result;
}

/* Item 62, REPORT-gpu A1 (`gpu_timer.rs`): each scene's GPU time. With the
 * timer on, a scene ended without a fragment notification of its own takes
 * one of ours, a slot of GXM's notification region past anything vita2d or
 * this runtime uses; a waiter thread (`nfsu2_gpu_timer_wait_loop`, on its
 * own Rust thread) stamps each as the GPU writes it. A scene's time is its
 * end less the later of the previous scene's end and its own submission. */
#define GPU_TIMER_SLOTS 64u
#define GPU_TIMER_FIRST_SLOT 448u /* of SCE_GXM_NOTIFICATION_COUNT, 512 */
#define GPU_TIMER_SCENES 24u      /* gpu_timer::SCENES */

typedef struct {
    SceGxmNotification notification;
    SceUInt64 submitted;
    unsigned int frame;
    unsigned int index;
} GpuTimerScene;

/* gpu_timer::GpuTimes. */
typedef struct {
    unsigned int frames;
    unsigned int ring_full;
    unsigned int foreign;
    unsigned int frame_us_max;
    unsigned long long frame_us_sum;
    unsigned int scenes[GPU_TIMER_SCENES];
    unsigned long long scene_us[GPU_TIMER_SCENES];
} GpuTimes;

static volatile int gpu_timer_on;
static volatile unsigned int *gpu_timer_region;
static GpuTimerScene gpu_timer_ring[GPU_TIMER_SLOTS];
/* The render thread's alone: the head, the values, the frame and scene. */
static volatile unsigned int gpu_timer_head;
static unsigned int gpu_timer_value;
static unsigned int gpu_timer_frame;
static unsigned int gpu_timer_scene;
static unsigned int gpu_timer_ring_full;
static unsigned int gpu_timer_foreign;
/* The waiter's: the tail, and the window under the lock. */
static volatile unsigned int gpu_timer_tail;
static volatile unsigned int gpu_timer_last_frame_us;
static SceUID gpu_timer_sema = -1;
static SceKernelLwMutexWork gpu_timer_lock;
static GpuTimes gpu_timer_window;

/* The semaphore, the lock and the region; negative if any is refused, and
 * the timer then never attaches a notification. */
int nfsu2_gpu_timer_start(void)
{
    int result = sceKernelCreateLwMutex(&gpu_timer_lock, "gpu-timer", 0, 0, NULL);
    if (result < 0) {
        return result;
    }
    gpu_timer_region = sceGxmGetNotificationRegion();
    if (!gpu_timer_region) {
        return SCE_GXM_ERROR_INVALID_POINTER;
    }
    gpu_timer_sema = sceKernelCreateSema("gpu-timer", 0, 0, (int)GPU_TIMER_SLOTS, NULL);
    return gpu_timer_sema < 0 ? gpu_timer_sema : 0;
}

void nfsu2_gpu_timer_enable(int on)
{
    gpu_timer_on = on && gpu_timer_sema >= 0;
}

/* The main loop's swap: the next scene is the next frame's first. */
void nfsu2_gpu_timer_frame(void)
{
    gpu_timer_frame++;
    gpu_timer_scene = 0;
}

/* The waiter: never returns while its semaphore stands. */
void nfsu2_gpu_timer_wait_loop(void)
{
    SceUInt64 previous_done = 0;
    unsigned int frame = 0;
    unsigned int frame_us = 0;
    int frame_open = 0;
    while (gpu_timer_sema >= 0 && sceKernelWaitSema(gpu_timer_sema, 1, NULL) >= 0) {
        GpuTimerScene *scene = &gpu_timer_ring[gpu_timer_tail % GPU_TIMER_SLOTS];
        sceGxmNotificationWait(&scene->notification);
        SceUInt64 done = sceKernelGetProcessTimeWide();
        SceUInt64 start = scene->submitted > previous_done ? scene->submitted : previous_done;
        unsigned int busy = done > start ? (unsigned int)(done - start) : 0u;
        unsigned int index = scene->index < GPU_TIMER_SCENES ? scene->index : GPU_TIMER_SCENES - 1u;
        unsigned int scene_frame = scene->frame;
        previous_done = done;
        gpu_timer_tail = gpu_timer_tail + 1u;

        sceKernelLockLwMutex(&gpu_timer_lock, 1, NULL);
        if (frame_open && scene_frame != frame) {
            gpu_timer_window.frames++;
            gpu_timer_window.frame_us_sum += frame_us;
            if (frame_us > gpu_timer_window.frame_us_max) {
                gpu_timer_window.frame_us_max = frame_us;
            }
            gpu_timer_last_frame_us = frame_us;
            frame_us = 0;
        }
        frame = scene_frame;
        frame_open = 1;
        frame_us += busy;
        gpu_timer_window.scenes[index]++;
        gpu_timer_window.scene_us[index] += busy;
        sceKernelUnlockLwMutex(&gpu_timer_lock, 1);
    }
}

/* The window since the last take, cleared as read. */
void nfsu2_gpu_timer_take(GpuTimes *out)
{
    if (gpu_timer_sema < 0) {
        memset(out, 0, sizeof(*out));
        return;
    }
    sceKernelLockLwMutex(&gpu_timer_lock, 1, NULL);
    *out = gpu_timer_window;
    memset(&gpu_timer_window, 0, sizeof(gpu_timer_window));
    sceKernelUnlockLwMutex(&gpu_timer_lock, 1);
    out->ring_full = gpu_timer_ring_full;
    out->foreign = gpu_timer_foreign;
    gpu_timer_ring_full = 0;
    gpu_timer_foreign = 0;
}

/* The last whole frame's GPU time, microseconds, for each sample row. */
unsigned int nfsu2_gpu_timer_last_frame_us(void)
{
    return gpu_timer_last_frame_us;
}

int __wrap_sceGxmEndScene(
    SceGxmContext *context,
    const SceGxmNotification *vertexNotification,
    const SceGxmNotification *fragmentNotification)
{
    GpuTimerScene *timed = NULL;
    if (gpu_timer_on) {
        if (fragmentNotification) {
            gpu_timer_foreign++;
        } else if (gpu_timer_head - gpu_timer_tail >= GPU_TIMER_SLOTS) {
            gpu_timer_ring_full++;
        } else {
            unsigned int slot = gpu_timer_head % GPU_TIMER_SLOTS;
            timed = &gpu_timer_ring[slot];
            if (++gpu_timer_value == 0u) {
                gpu_timer_value = 1u;
            }
            timed->notification.address = gpu_timer_region + GPU_TIMER_FIRST_SLOT + slot;
            timed->notification.value = gpu_timer_value;
            timed->submitted = sceKernelGetProcessTimeWide();
            timed->frame = gpu_timer_frame;
            timed->index = gpu_timer_scene;
            fragmentNotification = &timed->notification;
        }
    }
    gpu_timer_scene++;
    scene_end_result = __real_sceGxmEndScene(context, vertexNotification, fragmentNotification);
    /* Only a scene GXM took will ever write its notification. */
    if (timed && scene_end_result >= 0) {
        gpu_timer_head = gpu_timer_head + 1u;
        sceKernelSignalSema(gpu_timer_sema, 1);
    }
    return scene_end_result;
}

/* The frame's two results, [0] begin and [1] end, cleared as read. */
void nfsu2_take_scene_results(int *out)
{
    out[0] = scene_begin_result;
    out[1] = scene_end_result;
    scene_begin_result = 0;
    scene_end_result = 0;
}

/* The GXM context's host memory: vita2d_init mallocs it, the minimum size,
 * from the heap every other allocation in the runtime shares, and GXM keeps
 * the context's state in it. A copy is kept whenever GXM last had it (after
 * a frame's swap, after a wait for the GPU) and compared at checkpoints
 * before the next scene begins: between those nothing but a stray write
 * should change it. */
#define CONTEXT_WATCH_BYTES SCE_GXM_MINIMUM_CONTEXT_HOST_MEM_SIZE
static unsigned char context_copy[CONTEXT_WATCH_BYTES];
static int context_copy_kept;

void nfsu2_context_keep(void)
{
    if (_vita2d_context) {
        memcpy(context_copy, _vita2d_context, CONTEXT_WATCH_BYTES);
        context_copy_kept = 1;
    }
}

/* How many bytes differ from the copy. With any, the first's offset and the
 * 16-byte line holding it, before and after. */
unsigned int nfsu2_context_compare(unsigned int *first, unsigned char *before, unsigned char *after)
{
    if (!_vita2d_context || !context_copy_kept) {
        return 0u;
    }
    const unsigned char *now = (const unsigned char *)_vita2d_context;
    unsigned int count = 0u;
    unsigned int found = CONTEXT_WATCH_BYTES;
    for (unsigned int index = 0; index < CONTEXT_WATCH_BYTES; ++index) {
        if (now[index] != context_copy[index]) {
            if (found == CONTEXT_WATCH_BYTES) {
                found = index;
            }
            ++count;
        }
    }
    if (count) {
        const unsigned int line = found & ~15u;
        memcpy(before, context_copy + line, 16u);
        memcpy(after, now + line, 16u);
        *first = found;
    }
    return count;
}

/* The context's address and the heap's size word just before it, which a
 * write running off the block below would reach first. */
unsigned int nfsu2_context_address(void)
{
    return (unsigned int)_vita2d_context;
}

unsigned int nfsu2_context_header(void)
{
    return _vita2d_context ? ((const unsigned int *)_vita2d_context)[-1] : 0u;
}

/* The whole watched context, CONTEXT_WATCH_BYTES of it, for the log. */
void nfsu2_context_dump(unsigned char *out)
{
    if (_vita2d_context) {
        memcpy(out, _vita2d_context, CONTEXT_WATCH_BYTES);
    }
}

/* The multisample mode vita2d was started with, which every fragment
 * program made here must be patched with (item 94; SHADERS.md 2c). Set once
 * by the runtime before any program is made. */
static SceGxmMultisampleMode msaa_mode = SCE_GXM_MULTISAMPLE_NONE;

void nfsu2_set_msaa_mode(int mode)
{
    msaa_mode = (SceGxmMultisampleMode)mode;
}

SceGxmMultisampleMode nfsu2_msaa_mode(void)
{
    return msaa_mode;
}

/* Which call refused a draw. Numbered to match draw_refusals.rs. */
enum {
    NFSU2_DRAW_DRAWN = 0,
    NFSU2_DRAW_VERTEX_UNIFORMS = 1,
    NFSU2_DRAW_FRAGMENT_UNIFORMS = 2,
    NFSU2_DRAW_SUBMIT = 3
};

/* A reservation GXM reported as made but handed back no memory for. Not a
 * GXM code, which are all 0x805Bxxxx. */
#define NFSU2_DRAW_EMPTY_RESERVATION (-1)

static int refuse(unsigned int *failed_call, unsigned int call, int result)
{
    if (failed_call) {
        *failed_call = call;
    }
    return result < 0 ? result : NFSU2_DRAW_EMPTY_RESERVATION;
}

/* vita2d_draw_array_textured, with its two reservations checked.
 *
 * libvita2d discards what sceGxmReserveVertexDefaultUniformBuffer returns and
 * writes the 16-float projection through the pointer regardless. When the
 * reservation is refused, that pointer is whatever its stack slot last held,
 * and sceGxmSetUniformDataF faults inside SceGxm. Every data abort in
 * sceGxmSetUniformDataF among the core dumps kept since 2026-08-30 is that
 * write: 27 of them, the slot holding a float such as 0x3F800000 in run 0013
 * and 0x3D4CCCCD in run 0036, or a stale integer.
 *
 * Here a refusal skips the draw, and the return says with what code while
 * failed_call says which call refused. Returns 0 once the draw is submitted. */
/* The factor the tint's colour is drawn at. The original's world shaders
 * double the baked colour (IDI_WORLD_FX's ps_1_1 is `mul r0,t0,v0; add
 * r0.xyz,r0,r0`), which an 8-bit tint cannot carry, so the world's passes
 * set 2 here and everything else 1. The tint shader's colour is a float, so
 * the product may exceed 1 and the framebuffer clamps it, as the original's
 * did. */
static float tint_scale = 1.0f;

void nfsu2_set_tint_scale(float scale)
{
    tint_scale = scale;
}

/* The original's added pass is SRCALPHA/ONE (0x5BCC30, a texture's blend
 * byte 2): what it adds is scaled by the texture's alpha. vita2d's add mode
 * is ONE/ONE. This is vita2d's own texture-tint program linked with the
 * original's blend, made once after vita2d_init; the world's added materials
 * draw through it while nfsu2_set_added_alpha is on. If GXM refuses it, the
 * pointer stays NULL and they draw in vita2d's ONE/ONE as v54 did. */
extern const SceGxmProgram texture_v_gxp_start;
extern const SceGxmProgram texture_tint_f_gxp_start;
static SceGxmFragmentProgram *added_alpha_program = NULL;
static int added_alpha = 0;
/* The car skin's opaque program, below. */
static int make_fragment_program(
    const SceGxmProgram *fragment,
    const SceGxmProgram *vertex,
    const SceGxmBlendInfo *blend,
    SceGxmFragmentProgram **out);

int nfsu2_create_added_alpha_program(void)
{
    static const SceGxmBlendInfo blend = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId id;
    int result;

    if (added_alpha_program) {
        return 0;
    }
    if (!patcher) {
        return -1;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, &texture_tint_f_gxp_start, &id);
    if (result < 0) {
        return result;
    }
    /* In vita2d's own mode (item 94). */
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        nfsu2_msaa_mode(),
        &blend,
        &texture_v_gxp_start,
        &added_alpha_program);
    if (result < 0) {
        added_alpha_program = NULL;
        return result;
    }
    return 0;
}

void nfsu2_set_added_alpha(int enable)
{
    added_alpha = enable;
}

/* The car's skin, drawn with blending off. Its alpha is the paint's and each
 * vinyl's gloss (tools/research-vinyls/VINYLS.md 3.7), which IDI_CAR_FX
 * multiplies the specular by; DUMMY_SKIN's own pack bytes say blend 0.
 * Through vita2d's blending program a vinyl's gloss of 100 drew the body 61%
 * see-through (run 0057, mark 8). vita2d's texture-tint program with no
 * blend info writes the colour whole and the texel's alpha into the frame,
 * where the specular pass weighs by it. Made once after vita2d_init; NULL if
 * GXM refuses it, and the skin blends as before. */
static SceGxmFragmentProgram *opaque_program = NULL;
static int opaque_texture = 0;

int nfsu2_create_opaque_program(void)
{
    if (opaque_program) {
        return 0;
    }
    return make_fragment_program(&texture_tint_f_gxp_start, &texture_v_gxp_start, NULL,
        &opaque_program);
}

void nfsu2_set_opaque(int enable)
{
    opaque_texture = enable;
}

/* The road reflection (item 57): IDI_WORLDREFLECT_FX adds the mirrored
 * coronas at the road's reflectivity, t0.a v0.a, which the frame's alpha
 * holds here. The roads draw through the opaque program above, their texel
 * alpha being that reflectivity; every other opaque world batch draws
 * through this one, vita2d's blend with the alpha left alone, so the frame
 * keeps 0 there from the clear before the pass. Made once after vita2d_init;
 * NULL if GXM refuses, and the reflection is not drawn. */
static SceGxmFragmentProgram *world_rgb_program = NULL;
static int world_rgb = 0;

int nfsu2_create_world_rgb_program(void)
{
    static const SceGxmBlendInfo blend = {
        .colorMask = SCE_GXM_COLOR_MASK_R | SCE_GXM_COLOR_MASK_G | SCE_GXM_COLOR_MASK_B,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ZERO,
    };
    if (world_rgb_program) {
        return 0;
    }
    return make_fragment_program(&texture_tint_f_gxp_start, &texture_v_gxp_start, &blend,
        &world_rgb_program);
}

int nfsu2_world_rgb_ready(void)
{
    return world_rgb_program != NULL;
}

void nfsu2_set_world_rgb(int enable)
{
    world_rgb = enable;
}

/* The world's alpha-cut materials (run 0165): the runtime's own program
 * (shaders/cutout_f.cg), vita2d's texture tint with the original's alpha
 * test at 95/255 (0x5BCC30), so a clear texel of a tree writes no depth and
 * the fog's layers drawn after reach what is behind it. vita2d's blend over
 * the frame otherwise. Linked once at boot from the compiled program, which
 * must stay alive while registered; without it the cutouts draw through
 * vita2d's program as before. */
static SceGxmFragmentProgram *cutout_program = NULL;
/* The car's coverage textures (research note N48): the same test with blending
 * off, as the original draws a pack whose alpha-test byte is 1 and blend
 * byte 0 (every stock tyre's, HUMMER_TIRE's): what passes overwrites. */
static SceGxmFragmentProgram *cutout_solid_program = NULL;
static const SceGxmProgramParameter *cutout_tint_param = NULL;
static int cutout = 0;

int nfsu2_create_cutout_program(const void *compiled)
{
    static const SceGxmBlendInfo blend = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
    };
    static const SceGxmBlendInfo solid = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .colorDst = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ZERO,
    };
    const SceGxmProgram *fragment = (const SceGxmProgram *)compiled;
    int result;

    if (cutout_program) {
        return 0;
    }
    if (!fragment) {
        return -1;
    }
    result = sceGxmProgramCheck(fragment);
    if (result < 0) {
        return result;
    }
    cutout_tint_param = sceGxmProgramFindParameterByName(fragment, "uTintColor");
    if (!cutout_tint_param) {
        return -2;
    }
    result = make_fragment_program(fragment, &texture_v_gxp_start, &blend, &cutout_program);
    if (result < 0) {
        cutout_program = NULL;
        return result;
    }
    if (make_fragment_program(fragment, &texture_v_gxp_start, &solid, &cutout_solid_program) < 0) {
        cutout_solid_program = NULL;
    }
    return result;
}

int nfsu2_cutout_ready(void)
{
    return cutout_program != NULL;
}

/* 0 off, 1 the world's (blended), 2 the car's coverage (blending off). */
void nfsu2_set_cutout(int enable)
{
    cutout = enable;
}

/* The headlamps' pool (IDI_WORLDHEADLIGHT_FX, item 57). The original adds
 * t1 t2 HeadlightColor to the vertex colour before its doubling, so a lit
 * surface is 2 t0 (v0 + pool): what the light pass leaves plus 2 t0 pool.
 * vita2d's programs take one texture, so the pool comes after the light
 * pass in three draws that hold its strength in the frame's alpha:
 *   pool_clear  the beam's batches' alpha to 0, through the light pass's
 *               vertex program (their positions, no copy);
 *   pool_alpha  the pool's strength into alpha, on a mesh laid over the
 *               surfaces it falls on, through vita2d's colour program;
 *   pool_add    the batches again through vita2d's texture-tint program,
 *               adding texel x tint x that alpha, the tint carrying
 *               2 HeadlightColor.
 * Exact while the pool's two textures are grey. Made once after
 * vita2d_init; a refused program stays NULL and the pool is not drawn. */
extern const SceGxmProgram color_v_gxp_start;
extern const SceGxmProgram color_f_gxp_start;
static SceGxmFragmentProgram *pool_clear_program = NULL;
static SceGxmFragmentProgram *pool_alpha_program = NULL;
static SceGxmFragmentProgram *pool_add_program = NULL;
static int pool_add = 0;

static int make_fragment_program(
    const SceGxmProgram *fragment,
    const SceGxmProgram *vertex,
    const SceGxmBlendInfo *blend,
    SceGxmFragmentProgram **out)
{
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId id;
    int result;

    if (!patcher) {
        return -1;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, fragment, &id);
    if (result < 0) {
        return result;
    }
    /* In vita2d's own mode (item 94). */
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        nfsu2_msaa_mode(),
        blend,
        vertex,
        out);
    if (result < 0) {
        *out = NULL;
    }
    return result;
}

int nfsu2_create_pool_programs(void)
{
    static const SceGxmBlendInfo clear = {
        .colorMask = SCE_GXM_COLOR_MASK_A,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ZERO,
    };
    static const SceGxmBlendInfo strength = {
        .colorMask = SCE_GXM_COLOR_MASK_A,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ZERO,
    };
    static const SceGxmBlendInfo add = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_DST_ALPHA,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    int result;

    if (pool_clear_program && pool_alpha_program && pool_add_program) {
        return 0;
    }
    result = make_fragment_program(&color_f_gxp_start, &color_v_gxp_start, &clear,
        &pool_clear_program);
    if (result < 0) {
        return result;
    }
    result = make_fragment_program(&color_f_gxp_start, &color_v_gxp_start, &strength,
        &pool_alpha_program);
    if (result < 0) {
        return result;
    }
    return make_fragment_program(&texture_tint_f_gxp_start, &texture_v_gxp_start, &add,
        &pool_add_program);
}

void nfsu2_set_pool_add(int enable)
{
    pool_add = enable;
}

/* The front end's masks (tools/research-run46-51/FENG.md 1.12): the
 * textures MINIMAP_MASK and NOS_MASK write the frame's alpha, added
 * SRCALPHA/ONE as their pack byte 2 says, and the art they mask reads it,
 * DESTALPHA/INVDESTALPHA (a pack byte of 5) or DESTALPHA/ONE (6, the pool's
 * add). vita2d's texture-tint program under each; made once after
 * vita2d_init. nfsu2_set_fe_blend picks one for the textured draws: 7 the
 * mask, 5, 6, 2 added (the added-alpha program), 9 the rain's tint, 8 the
 * rearview mirror's mask, 0 vita2d's own. */
static SceGxmFragmentProgram *fe_mask_program = NULL;
/* The mirror's mask (item 108, 0x5CAFAA): the texture's alpha in place of the
 * target's, its colour kept. Mode 8. */
static SceGxmFragmentProgram *fe_shape_program = NULL;
static SceGxmFragmentProgram *fe_dest_over_program = NULL;
/* The rain's tint (N7, 0x5C7140): DESTCOLOR/SRCCOLOR, `2 src dst`, drawn over
 * the frame's colour with its alpha kept (the original's colour write flag 15
 * writes 0 there; the alpha here is the front end's mask). Mode 9. */
static SceGxmFragmentProgram *fe_tint_program = NULL;
static int fe_blend = 0;

int nfsu2_create_fe_programs(void)
{
    static const SceGxmBlendInfo mask = {
        .colorMask = SCE_GXM_COLOR_MASK_A,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    static const SceGxmBlendInfo dest_over = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_DST_ALPHA,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE_MINUS_DST_ALPHA,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    static const SceGxmBlendInfo shape = {
        .colorMask = SCE_GXM_COLOR_MASK_A,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ZERO,
    };
    static const SceGxmBlendInfo tint = {
        .colorMask = SCE_GXM_COLOR_MASK_R | SCE_GXM_COLOR_MASK_G | SCE_GXM_COLOR_MASK_B,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_DST_COLOR,
        .colorDst = SCE_GXM_BLEND_FACTOR_SRC_COLOR,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    int result;

    if (fe_mask_program && fe_dest_over_program && fe_tint_program) {
        return 0;
    }
    result = make_fragment_program(&texture_tint_f_gxp_start, &texture_v_gxp_start, &mask,
        &fe_mask_program);
    if (result < 0) {
        return result;
    }
    result = make_fragment_program(&texture_tint_f_gxp_start, &texture_v_gxp_start, &dest_over,
        &fe_dest_over_program);
    if (result < 0) {
        return result;
    }
    /* A refusal of the shape or the tint leaves only it undrawn (a NULL
     * program draws with vita2d's own blend, so main.rs checks it first). */
    make_fragment_program(&texture_tint_f_gxp_start, &texture_v_gxp_start, &shape,
        &fe_shape_program);
    return make_fragment_program(&texture_tint_f_gxp_start, &texture_v_gxp_start, &tint,
        &fe_tint_program);
}

int nfsu2_fe_tint_ready(void)
{
    return fe_tint_program != NULL;
}

int nfsu2_fe_shape_ready(void)
{
    return fe_shape_program != NULL;
}

void nfsu2_set_fe_blend(int mode)
{
    fe_blend = mode;
}

static const SceGxmFragmentProgram *fe_program(void)
{
    switch (fe_blend) {
    case 7:
        return fe_mask_program;
    case 5:
        return fe_dest_over_program;
    case 6:
        return pool_add_program;
    case 2:
        return added_alpha_program;
    case 8:
        return fe_shape_program;
    case 9:
        return fe_tint_program;
    default:
        return NULL;
    }
}

/* The lean draw path (item 62). Run 0043's city frames spent about 3.4 us of
 * CPU a world draw, and every draw here set both programs, the back polygon
 * mode and the texture again although a pass's draws share most of them.
 * With lean on, a draw sets only what differs from the draw before it. It is
 * on only between nfsu2_begin_lean and nfsu2_end_lean, which main.rs puts
 * around the world's passes: nothing but these two draws runs there, so
 * nothing else can change the state behind the cache. vita2d's own draws (the
 * text, the rectangles, the clear) set their own programs and run outside it.
 * The world-lit draw's uniforms too: while its matrix and tint are the ones
 * the last world-lit draw reserved, that reservation is set again
 * (sceGxmSet*DefaultUniformBuffer) instead of reserving and writing the same
 * 16 and 4 floats, for at most LEAN_UNIFORM_REUSES draws, so the ring never
 * comes round to a buffer still in use. Off by default: the pause menu's
 * World > Streaming page turns it on, so the two can be compared on the
 * device. */
static int lean_enabled = 0;
static int lean_active = 0;
static const SceGxmVertexProgram *lean_vertex_program = NULL;
static const SceGxmFragmentProgram *lean_fragment_program = NULL;
static const vita2d_texture *lean_texture = NULL;
static int lean_polygon_mode = 0;
/* The world-lit draw's last uniforms: its reservations and what they hold. */
#define LEAN_UNIFORM_REUSES 64
static void *lean_lit_vertex_uniforms = NULL;
static float lean_lit_wvp[16];
static unsigned int lean_lit_vertex_uses = 0;
static void *lean_lit_fragment_uniforms = NULL;
static float lean_lit_tint[4];
static unsigned int lean_lit_fragment_uses = 0;
/* The tint parameter the fragment reservation was written for: the
 * cutouts' program lays its uniforms out on its own, so a reservation is
 * set again only for the program family that wrote it (item 60's rest). */
static const SceGxmProgramParameter *lean_lit_tint_param = NULL;

static void lean_forget(void)
{
    lean_vertex_program = NULL;
    lean_fragment_program = NULL;
    lean_texture = NULL;
    lean_polygon_mode = 0;
    lean_lit_vertex_uniforms = NULL;
    lean_lit_fragment_uniforms = NULL;
}

void nfsu2_set_lean(int enable)
{
    lean_enabled = enable;
}

void nfsu2_begin_lean(void)
{
    lean_forget();
    lean_active = lean_enabled;
}

void nfsu2_end_lean(void)
{
    lean_forget();
    lean_active = 0;
}

/* Each is set unless lean is on and the same one is set already. */
static void set_vertex_program(const SceGxmVertexProgram *program)
{
    if (!lean_active || lean_vertex_program != program) {
        sceGxmSetVertexProgram(_vita2d_context, program);
        lean_vertex_program = program;
    }
}

static void set_fragment_program(const SceGxmFragmentProgram *program)
{
    if (!lean_active || lean_fragment_program != program) {
        sceGxmSetFragmentProgram(_vita2d_context, program);
        lean_fragment_program = program;
        /* Bound again under a new program, to be safe. */
        lean_texture = NULL;
    }
}

static void set_fill(void)
{
    if (!lean_active || !lean_polygon_mode) {
        sceGxmSetBackPolygonMode(_vita2d_context, SCE_GXM_POLYGON_MODE_TRIANGLE_FILL);
        lean_polygon_mode = 1;
    }
}

static void set_texture(const vita2d_texture *texture)
{
    if (!lean_active || lean_texture != texture) {
        sceGxmSetFragmentTexture(_vita2d_context, 0, &texture->gxm_tex);
        lean_texture = texture;
    }
}

int nfsu2_draw_array_textured(
    const vita2d_texture *texture,
    SceGxmPrimitiveType mode,
    const vita2d_texture_vertex *vertices,
    size_t count,
    unsigned int color,
    unsigned int *failed_call)
{
    void *vertex_uniforms = NULL;
    void *fragment_uniforms = NULL;
    float tint[4];
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    const SceGxmFragmentProgram *program = fe_program()
        ? fe_program()
        : pool_add && pool_add_program
            ? pool_add_program
            : added_alpha && added_alpha_program
                ? added_alpha_program
                : opaque_texture && opaque_program
                    ? opaque_program
                    : cutout == 2 && cutout_solid_program
                        ? cutout_solid_program
                    : cutout && cutout_program
                        ? cutout_program
                        : world_rgb && world_rgb_program
                            ? world_rgb_program
                            : _vita2d_textureTintFragmentProgram;

    set_vertex_program(_vita2d_textureVertexProgram);
    set_fragment_program(program);

    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, _vita2d_textureWvpParam, 0, 16, _vita2d_ortho_matrix);

    result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &fragment_uniforms);
    if (result < 0 || !fragment_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_FRAGMENT_UNIFORMS, result);
    }
    /* vita2d copies the tint out of its frame pool; GXM copies it into the
     * reservation here and now, so the stack does as well. */
    tint[0] = ((color >> 0) & 0xFFu) / 255.0f * tint_scale;
    tint[1] = ((color >> 8) & 0xFFu) / 255.0f * tint_scale;
    tint[2] = ((color >> 16) & 0xFFu) / 255.0f * tint_scale;
    tint[3] = ((color >> 24) & 0xFFu) / 255.0f;
    sceGxmSetUniformDataF(fragment_uniforms,
        program == cutout_program || program == cutout_solid_program
            ? cutout_tint_param
            : _vita2d_textureTintColorParam,
        0, 4,
        tint);

    set_fill();
    set_texture(texture);
    sceGxmSetVertexStream(_vita2d_context, 0, vertices);
    result = sceGxmDraw(
        _vita2d_context,
        mode,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

/* vita2d_draw_array, checked the same way. */
int nfsu2_draw_array(
    SceGxmPrimitiveType mode,
    const vita2d_color_vertex *vertices,
    size_t count,
    unsigned int *failed_call)
{
    void *vertex_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    set_vertex_program(_vita2d_colorVertexProgram);
    set_fragment_program(_vita2d_colorFragmentProgram);

    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, _vita2d_colorWvpParam, 0, 16, _vita2d_ortho_matrix);

    set_fill();
    sceGxmSetVertexStream(_vita2d_context, 0, vertices);
    result = sceGxmDraw(
        _vita2d_context,
        mode,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

/* Item 60: the world's light, per vertex. The original's world shaders draw
 * `texture x vertex colour x 2` (IDI_WORLD_FX: `mul r0,t0,v0; add
 * r0.xyz,r0,r0`), and vita2d's textured program takes one colour a draw, so
 * the cook banded the light and a shadow was a few flat steps. The card has
 * no shader compiler (run 0044's `shader_compiler absent`), so this is done
 * with the programs vita2d already ships: the opaque world is drawn plain,
 * then its triangles again through vita2d's colour program with the baked
 * light per vertex, blended DST_COLOR/SRC_COLOR, which is `2 x light x
 * what is there`: the original's formula, interpolated per pixel.
 *
 * The positions come from the world's textured vertices (stream 0, stride
 * 20) and the light from a parallel buffer of RGBA8 (stream 1, stride 4), so
 * the pass needs no copy of the geometry. Made once after vita2d_init; if
 * GXM refuses, the programs stay NULL and the world keeps one colour a
 * draw. */
static SceGxmVertexProgram *light_vertex_program = NULL;
static SceGxmFragmentProgram *light_fragment_program = NULL;
/* The world's, which also multiplies the frame's alpha by the vertex's
 * (item 57): over a road that leaves t0.a v0.a, its reflectivity. The car's
 * keeps the skin's gloss in the alpha for its specular and uses the one
 * above. */
static SceGxmFragmentProgram *light_alpha_fragment_program = NULL;
static int light_alpha = 0;

void nfsu2_set_light_alpha(int enable)
{
    light_alpha = enable;
}

int nfsu2_create_light_program(void)
{
    static const SceGxmBlendInfo blend = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_DST_COLOR,
        .colorDst = SCE_GXM_BLEND_FACTOR_SRC_COLOR,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId vertex_id;
    SceGxmShaderPatcherId fragment_id;
    SceGxmVertexAttribute attributes[2];
    SceGxmVertexStream streams[2];
    const SceGxmProgramParameter *position;
    const SceGxmProgramParameter *colour;
    int result;

    if (light_vertex_program && light_fragment_program) {
        return 0;
    }
    if (!patcher) {
        return -1;
    }
    position = sceGxmProgramFindParameterByName(&color_v_gxp_start, "aPosition");
    colour = sceGxmProgramFindParameterByName(&color_v_gxp_start, "aColor");
    if (!position || !colour) {
        return -2;
    }
    attributes[0].streamIndex = 0;
    attributes[0].offset = 0;
    attributes[0].format = SCE_GXM_ATTRIBUTE_FORMAT_F32;
    attributes[0].componentCount = 3;
    attributes[0].regIndex = sceGxmProgramParameterGetResourceIndex(position);
    attributes[1].streamIndex = 1;
    attributes[1].offset = 0;
    attributes[1].format = SCE_GXM_ATTRIBUTE_FORMAT_U8N;
    attributes[1].componentCount = 4;
    attributes[1].regIndex = sceGxmProgramParameterGetResourceIndex(colour);
    streams[0].stride = sizeof(vita2d_texture_vertex);
    streams[0].indexSource = SCE_GXM_INDEX_SOURCE_INDEX_16BIT;
    streams[1].stride = sizeof(uint32_t);
    streams[1].indexSource = SCE_GXM_INDEX_SOURCE_INDEX_16BIT;

    result = sceGxmShaderPatcherRegisterProgram(patcher, &color_v_gxp_start, &vertex_id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, &color_f_gxp_start, &fragment_id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherCreateVertexProgram(
        patcher,
        vertex_id,
        attributes,
        2,
        streams,
        2,
        &light_vertex_program);
    if (result < 0) {
        light_vertex_program = NULL;
        return result;
    }
    /* In vita2d's own mode (item 94). */
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        fragment_id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        nfsu2_msaa_mode(),
        &blend,
        &color_v_gxp_start,
        &light_fragment_program);
    if (result < 0) {
        light_fragment_program = NULL;
        return result;
    }
    {
        static const SceGxmBlendInfo alpha_blend = {
            .colorMask = SCE_GXM_COLOR_MASK_ALL,
            .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
            .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
            .colorSrc = SCE_GXM_BLEND_FACTOR_DST_COLOR,
            .colorDst = SCE_GXM_BLEND_FACTOR_SRC_COLOR,
            .alphaSrc = SCE_GXM_BLEND_FACTOR_DST_ALPHA,
            .alphaDst = SCE_GXM_BLEND_FACTOR_ZERO,
        };
        result = sceGxmShaderPatcherCreateFragmentProgram(
            patcher,
            fragment_id,
            SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
            nfsu2_msaa_mode(),
            &alpha_blend,
            &color_v_gxp_start,
            &light_alpha_fragment_program);
        if (result < 0) {
            light_alpha_fragment_program = NULL;
        }
    }
    return 0;
}

/* The light pass's depth bias, on around the pass and off after it. The
 * pass redraws the opaque pass's own triangles through another vertex
 * program, and a position that rounds a unit deeper would fail LESS_EQUAL
 * and leave the pixel unlit; two units towards the eye cover that and are
 * well under the centimetre that parts a decal from the road beneath it out
 * to 150 m. */
void nfsu2_set_light_bias(int enable)
{
    int units = enable ? -2 : 0;
    sceGxmSetFrontDepthBias(_vita2d_context, 0, units);
    sceGxmSetBackDepthBias(_vita2d_context, 0, units);
}

/* The car's specular over its textured faces. IDI_CAR_FX sums `texture x
 * diffuse` and `texA x alpha x specular`, and the light pass can only
 * multiply, so the specular is a second draw of the same triangles through
 * the light pass's vertex program, each vertex's specular added and the
 * frame's alpha kept. It is added at the frame's alpha, DST_ALPHA/ONE: the
 * faces it redraws are opaque, so that alpha is their texel's, 1 on a whole
 * texture and the gloss on the skin (nfsu2_create_opaque_program), which
 * makes texA the texel's own, a vinyl shining less than the paint. Made
 * after the light program; NULL if GXM refuses, and the specular then
 * rides in the multiply as before. */
static SceGxmFragmentProgram *light_add_fragment_program = NULL;
/* A damaged window's specular (item 192): each vertex's `alpha x specular`
 * added ONE/ONE, the frame's alpha kept. NULL if GXM refuses. */
static SceGxmFragmentProgram *glass_add_fragment_program = NULL;

int nfsu2_create_light_add_program(void)
{
    static const SceGxmBlendInfo glass_add = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    static const SceGxmBlendInfo add = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_DST_ALPHA,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    if (light_add_fragment_program) {
        return 0;
    }
    if (!light_vertex_program) {
        return -1;
    }
    if (!glass_add_fragment_program
        && make_fragment_program(
               &color_f_gxp_start, &color_v_gxp_start, &glass_add, &glass_add_fragment_program)
            < 0) {
        glass_add_fragment_program = NULL;
    }
    return make_fragment_program(
        &color_f_gxp_start, &color_v_gxp_start, &add, &light_add_fragment_program);
}

/* One run through the light pass's vertex program and `fragment`: `count`
 * vertices from `positions` (the textured buffer) with their colour from
 * `lights`. */
static int draw_light_run(
    SceGxmFragmentProgram *fragment,
    const vita2d_texture_vertex *positions,
    const uint32_t *lights,
    size_t count,
    unsigned int *failed_call)
{
    void *vertex_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    if (!light_vertex_program || !fragment || !positions || !lights) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    set_vertex_program(light_vertex_program);
    set_fragment_program(fragment);

    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, _vita2d_colorWvpParam, 0, 16, _vita2d_ortho_matrix);

    set_fill();
    sceGxmSetVertexStream(_vita2d_context, 0, positions);
    sceGxmSetVertexStream(_vita2d_context, 1, lights);
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

/* One run of the world's opaque triangles through the light pass: `count`
 * vertices from `positions` (the textured buffer) with their light from
 * `lights`. The caller has depth writes off and the depth test at
 * LESS_EQUAL, so only what the opaque pass left in front is lit. Checked as
 * the other two draws are. */
int nfsu2_draw_light(
    const vita2d_texture_vertex *positions,
    const uint32_t *lights,
    size_t count,
    unsigned int *failed_call)
{
    return draw_light_run(
        light_alpha && light_alpha_fragment_program ? light_alpha_fragment_program
                                                    : light_fragment_program,
        positions,
        lights,
        count,
        failed_call);
}

/* The car's specular added over the same run (above). */
int nfsu2_draw_light_add(
    const vita2d_texture_vertex *positions,
    const uint32_t *speculars,
    size_t count,
    unsigned int *failed_call)
{
    return draw_light_run(light_add_fragment_program, positions, speculars, count, failed_call);
}

/* The pool's first draw: a run of the beam's opaque batches, their alpha set
 * to 0. The light pass's vertex program, so `positions` is the world's own
 * textured buffer and `lights` its light buffer; the colour is not written. */
int nfsu2_draw_pool_clear(
    const vita2d_texture_vertex *positions,
    const uint32_t *lights,
    size_t count,
    unsigned int *failed_call)
{
    void *vertex_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    if (!light_vertex_program || !pool_clear_program || !positions || !lights) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    set_vertex_program(light_vertex_program);
    set_fragment_program(pool_clear_program);

    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, _vita2d_colorWvpParam, 0, 16, _vita2d_ortho_matrix);

    set_fill();
    sceGxmSetVertexStream(_vita2d_context, 0, positions);
    sceGxmSetVertexStream(_vita2d_context, 1, lights);
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

/* The pool's second draw: its strength per vertex, in each vertex colour's
 * alpha, written to the frame's alpha where the mesh is in front. */
int nfsu2_draw_pool_alpha(
    const vita2d_color_vertex *vertices,
    size_t count,
    unsigned int *failed_call)
{
    void *vertex_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    if (!pool_alpha_program || !vertices) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    set_vertex_program(_vita2d_colorVertexProgram);
    set_fragment_program(pool_alpha_program);

    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, _vita2d_colorWvpParam, 0, 16, _vita2d_ortho_matrix);

    set_fill();
    sceGxmSetVertexStream(_vita2d_context, 0, vertices);
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

/* The horizon's depth back to the far plane before the world is drawn
 * (item 90). The panoramas draw with depth among themselves through the
 * backdrop's projection, kilometres deep, which the world's 300 m one cannot
 * test against: a quad over the whole frame at the far plane, depth always
 * passing and written, no colour (made from vita2d's colour program with its
 * colour masked off, once, in vita2d's multisample mode). */
static SceGxmFragmentProgram *depth_only_program = NULL;

int nfsu2_reset_depth(unsigned int *failed_call)
{
    static const SceGxmBlendInfo none = {
        .colorMask = SCE_GXM_COLOR_MASK_NONE,
        .colorFunc = SCE_GXM_BLEND_FUNC_NONE,
        .alphaFunc = SCE_GXM_BLEND_FUNC_NONE,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .colorDst = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ZERO,
    };
    static const float identity[16] = {
        1.0f, 0.0f, 0.0f, 0.0f,
        0.0f, 1.0f, 0.0f, 0.0f,
        0.0f, 0.0f, 1.0f, 0.0f,
        0.0f, 0.0f, 0.0f, 1.0f,
    };
    /* Just inside the far plane: the world's 300 m loses its last half
     * metre at most, and a vertex on the plane itself is never clipped. */
    const float far = 0.999999f;
    vita2d_color_vertex *quad;
    void *vertex_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    if (!depth_only_program) {
        result = make_fragment_program(&color_f_gxp_start, &color_v_gxp_start, &none,
            &depth_only_program);
        if (result < 0 || !depth_only_program) {
            return refuse(failed_call, NFSU2_DRAW_SUBMIT, result < 0 ? result : -1);
        }
    }
    quad = (vita2d_color_vertex *)vita2d_pool_memalign(
        6 * sizeof(vita2d_color_vertex), sizeof(vita2d_color_vertex));
    if (!quad) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    quad[0] = (vita2d_color_vertex){ -1.0f, -1.0f, far, 0 };
    quad[1] = (vita2d_color_vertex){ 1.0f, -1.0f, far, 0 };
    quad[2] = (vita2d_color_vertex){ 1.0f, 1.0f, far, 0 };
    quad[3] = (vita2d_color_vertex){ -1.0f, -1.0f, far, 0 };
    quad[4] = (vita2d_color_vertex){ 1.0f, 1.0f, far, 0 };
    quad[5] = (vita2d_color_vertex){ -1.0f, 1.0f, far, 0 };

    sceGxmSetFrontDepthFunc(_vita2d_context, SCE_GXM_DEPTH_FUNC_ALWAYS);
    sceGxmSetBackDepthFunc(_vita2d_context, SCE_GXM_DEPTH_FUNC_ALWAYS);
    sceGxmSetFrontDepthWriteEnable(_vita2d_context, SCE_GXM_DEPTH_WRITE_ENABLED);
    sceGxmSetBackDepthWriteEnable(_vita2d_context, SCE_GXM_DEPTH_WRITE_ENABLED);
    set_vertex_program(_vita2d_colorVertexProgram);
    set_fragment_program(depth_only_program);
    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, _vita2d_colorWvpParam, 0, 16, identity);
    set_fill();
    sceGxmSetVertexStream(_vita2d_context, 0, quad);
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        6);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

/* The coronas of the light trails (item 215, src/light_trails.rs). Staged
 * once a frame from the world's scene: every corona's code written into the
 * frame's alpha where it is in view (nfsu2_trails_mask), and then, inside
 * the target's scene (vita_bloom.c), the coronas themselves
 * (nfsu2_trails_draw), one draw a texture. `positions` has four corners a
 * corona and `lights` their colour and code; `indices` twelve a corona, the
 * nearest first and then the textures' order. All of it stays in the
 * frame's pool until the GPU is done with it, as every draw's vertices do.
 * The two programs are made the first time the row is on. */
static SceGxmVertexProgram *trail_vertex_program = NULL;
static SceGxmFragmentProgram *trail_fragment_program = NULL;
static const SceGxmProgramParameter *trail_wvp_param = NULL;
static const SceGxmProgramParameter *trail_scale_param = NULL;

#define TRAIL_TEXTURES 3
static struct {
    const vita2d_texture_vertex *positions;
    const uint32_t *lights;
    const uint16_t *indices;
    const vita2d_texture *textures[TRAIL_TEXTURES];
    unsigned int counts[TRAIL_TEXTURES];
    float matrix[16];
    float scale[4];
    int staged;
} trails;

static int make_lit_vertex_program(
    const SceGxmProgram *vertex,
    SceGxmShaderPatcherId vertex_id,
    SceGxmVertexProgram **out);

int nfsu2_trails_ready(void)
{
    return trail_vertex_program && trail_fragment_program;
}

int nfsu2_trails_create(const void *vertex_gxp, const void *fragment_gxp)
{
    static const SceGxmBlendInfo add = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    const SceGxmProgram *vertex = (const SceGxmProgram *)vertex_gxp;
    const SceGxmProgram *fragment = (const SceGxmProgram *)fragment_gxp;
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId vertex_id;
    SceGxmShaderPatcherId fragment_id;
    int result;

    if (nfsu2_trails_ready()) {
        return 0;
    }
    /* The codes' draw is the pool's (color_v with a light stream, the
     * alpha alone written). */
    if (!patcher || !vertex || !fragment || !light_vertex_program || !pool_alpha_program) {
        return -1;
    }
    result = sceGxmProgramCheck(vertex);
    if (result < 0) {
        return result;
    }
    result = sceGxmProgramCheck(fragment);
    if (result < 0) {
        return result;
    }
    trail_wvp_param = sceGxmProgramFindParameterByName(vertex, "wvp");
    trail_scale_param = sceGxmProgramFindParameterByName(fragment, "uScale");
    if (!trail_wvp_param || !trail_scale_param) {
        return -2;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, vertex, &vertex_id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, fragment, &fragment_id);
    if (result < 0) {
        return result;
    }
    result = make_lit_vertex_program(vertex, vertex_id, &trail_vertex_program);
    if (result < 0) {
        return result;
    }
    /* The target has no multisampling. */
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        fragment_id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        SCE_GXM_MULTISAMPLE_NONE,
        &add,
        vertex,
        &trail_fragment_program);
    if (result < 0) {
        trail_fragment_program = NULL;
    }
    return result;
}

/* The codes of `quads` coronas into the frame's alpha, which the caller has
 * at 0, under the world's matrix with the depth test at less or equal and
 * the writes off; and the coronas staged for the target: `textures` and
 * `counts` the three textures' and how many coronas each has, `scale` the
 * colour's. */
int nfsu2_trails_mask(
    const vita2d_texture_vertex *positions,
    const uint32_t *lights,
    const uint16_t *indices,
    size_t quads,
    const vita2d_texture *const *textures,
    const unsigned int *counts,
    const float *scale,
    unsigned int *failed_call)
{
    void *vertex_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    trails.staged = 0;
    if (!nfsu2_trails_ready() || !positions || !lights || !indices) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    set_vertex_program(light_vertex_program);
    set_fragment_program(pool_alpha_program);
    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, _vita2d_colorWvpParam, 0, 16, _vita2d_ortho_matrix);
    set_fill();
    sceGxmSetVertexStream(_vita2d_context, 0, positions);
    sceGxmSetVertexStream(_vita2d_context, 1, lights);
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        indices,
        quads * 6);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    trails.positions = positions;
    trails.lights = lights;
    trails.indices = indices + quads * 6;
    for (unsigned int index = 0; index < TRAIL_TEXTURES; ++index) {
        trails.textures[index] = textures[index];
        trails.counts[index] = counts[index];
    }
    memcpy(trails.matrix, _vita2d_ortho_matrix, sizeof(trails.matrix));
    memcpy(trails.scale, scale, sizeof(trails.scale));
    trails.staged = 1;
    return 0;
}

int nfsu2_trails_staged(void)
{
    return trails.staged;
}

/* After the target's scene, begun or refused: nothing is staged into the
 * next frame, whose pool the pointers would be stale in. */
void nfsu2_trails_drop(void)
{
    trails.staged = 0;
}

/* The staged coronas into the target's scene, `frame` the display surface
 * their codes are in. Outside the lean path: the scene's own state. 0, or
 * the first refusal; staged for this once. */
int nfsu2_trails_draw(const SceGxmTexture *frame)
{
    const uint16_t *indices = trails.indices;
    int first = 0;

    if (!trails.staged) {
        return 0;
    }
    trails.staged = 0;
    for (unsigned int index = 0; index < TRAIL_TEXTURES; ++index) {
        const unsigned int count = trails.counts[index] * 6u;
        void *vertex_uniforms = NULL;
        void *fragment_uniforms = NULL;
        int result;

        if (!count || !trails.textures[index]) {
            indices += count;
            continue;
        }
        sceGxmSetVertexProgram(_vita2d_context, trail_vertex_program);
        sceGxmSetFragmentProgram(_vita2d_context, trail_fragment_program);
        result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
        if (result < 0 || !vertex_uniforms) {
            return first ? first : (result < 0 ? result : -1);
        }
        sceGxmSetUniformDataF(vertex_uniforms, trail_wvp_param, 0, 16, trails.matrix);
        result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &fragment_uniforms);
        if (result < 0 || !fragment_uniforms) {
            return first ? first : (result < 0 ? result : -1);
        }
        sceGxmSetUniformDataF(fragment_uniforms, trail_scale_param, 0, 4, trails.scale);
        sceGxmSetFragmentTexture(_vita2d_context, 0, &trails.textures[index]->gxm_tex);
        sceGxmSetFragmentTexture(_vita2d_context, 1, frame);
        sceGxmSetVertexStream(_vita2d_context, 0, trails.positions);
        sceGxmSetVertexStream(_vita2d_context, 1, trails.lights);
        result = sceGxmDraw(
            _vita2d_context,
            SCE_GXM_PRIMITIVE_TRIANGLES,
            SCE_GXM_INDEX_FORMAT_U16,
            indices,
            count);
        if (result < 0 && !first) {
            first = result;
        }
        indices += count;
    }
    return first;
}

/* The city's glow in the sky (item 215, src/horizon_fog.rs): `count`
 * vertices in the clip space, their colour added by their alpha over the
 * frame's colour alone (IDI_HORIZON_FOG_FX: vertex colour, no texture,
 * SRCALPHA / ONE, COLORWRITEENABLE RGB). The caller has the depth test at
 * less or equal and the writes off. Its program is vita2d's colour program
 * with that blend, made the first time it is drawn, in the display's
 * multisample mode. */
static SceGxmFragmentProgram *horizon_fog_program = NULL;

int nfsu2_draw_horizon_fog(
    const vita2d_color_vertex *vertices,
    size_t count,
    unsigned int *failed_call)
{
    static const SceGxmBlendInfo add = {
        .colorMask = SCE_GXM_COLOR_MASK_R | SCE_GXM_COLOR_MASK_G | SCE_GXM_COLOR_MASK_B,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    static const float identity[16] = {
        1.0f, 0.0f, 0.0f, 0.0f,
        0.0f, 1.0f, 0.0f, 0.0f,
        0.0f, 0.0f, 1.0f, 0.0f,
        0.0f, 0.0f, 0.0f, 1.0f,
    };
    void *vertex_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    if (!horizon_fog_program) {
        result = make_fragment_program(&color_f_gxp_start, &color_v_gxp_start, &add,
            &horizon_fog_program);
        if (result < 0 || !horizon_fog_program) {
            return refuse(failed_call, NFSU2_DRAW_SUBMIT, result < 0 ? result : -1);
        }
    }
    set_vertex_program(_vita2d_colorVertexProgram);
    set_fragment_program(horizon_fog_program);
    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, _vita2d_colorWvpParam, 0, 16, identity);
    set_fill();
    sceGxmSetVertexStream(_vita2d_context, 0, vertices);
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

/* The headlamps' pool by the runtime's own program (items 57 and 92):
 * shaders/pool_v.cg and pool_f.cg, compiled on the device when the card has
 * the system's compiler (vita_shaders.c) and kept on the card. It draws the
 * beam's batches once more, adding 2 t0 t1 t2 HeadlightColor at ONE/ONE,
 * `t1` the HEADLIGHTS texture projected per pixel and `t2` the clip: the
 * original's sat(2 t0 (t1 t2 HeadlightColor + v0)) over what the world's
 * passes left, with no mesh to build and no alpha staged. Made once after
 * vita2d_init from the two GXPs, which must stay alive while registered;
 * NULL when they are absent or refused, and the pool keeps its three draws. */
static SceGxmVertexProgram *pool_shader_vertex = NULL;
static SceGxmFragmentProgram *pool_shader_fragment = NULL;
static const SceGxmProgramParameter *pool_shader_wvp = NULL;
static const SceGxmProgramParameter *pool_shader_beam = NULL;
static const SceGxmProgramParameter *pool_shader_colour = NULL;
static const SceGxmProgramParameter *pool_shader_bias = NULL;
static const SceGxmProgramParameter *pool_shader_alpha = NULL;
static const SceGxmProgramParameter *pool_shader_fog = NULL;
static SceGxmShaderPatcherId pool_shader_fragment_id;
/* The same with the world's light stream (shaders/pool_lit_v.cg), for a
 * translucent surface: its term weighed by the vertex's alpha too. The
 * fragment program is pool_f's, linked again; its parameters are the same. */
static SceGxmVertexProgram *pool_lit_vertex = NULL;
static SceGxmFragmentProgram *pool_lit_fragment = NULL;
static const SceGxmProgramParameter *pool_lit_wvp = NULL;
static const SceGxmProgramParameter *pool_lit_beam = NULL;
static const SceGxmProgramParameter *pool_lit_bias = NULL;
static const SceGxmProgramParameter *pool_lit_fog = NULL;
static const SceGxmProgram *pool_lit_vertex_gxp = NULL;
/* An alpha-tested surface's (shaders/pool_cutout_f.cg, linked with the light
 * stream's vertex program): the term whole where t0.a v0.a passes the
 * original's test, nothing elsewhere. */
static SceGxmFragmentProgram *pool_cutout_fragment = NULL;
static const SceGxmProgramParameter *pool_cutout_colour = NULL;

int nfsu2_create_pool_shader(const void *vertex_gxp, const void *fragment_gxp)
{
    static const SceGxmBlendInfo add = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    const SceGxmProgram *vertex = (const SceGxmProgram *)vertex_gxp;
    const SceGxmProgram *fragment = (const SceGxmProgram *)fragment_gxp;
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId vertex_id;
    SceGxmShaderPatcherId fragment_id;
    SceGxmVertexAttribute attributes[2];
    SceGxmVertexStream stream;
    const SceGxmProgramParameter *position;
    const SceGxmProgramParameter *texcoord;
    int result;

    if (pool_shader_vertex && pool_shader_fragment) {
        return 0;
    }
    if (!patcher || !vertex || !fragment) {
        return -1;
    }
    result = sceGxmProgramCheck(vertex);
    if (result < 0) {
        return result;
    }
    result = sceGxmProgramCheck(fragment);
    if (result < 0) {
        return result;
    }
    position = sceGxmProgramFindParameterByName(vertex, "aPosition");
    texcoord = sceGxmProgramFindParameterByName(vertex, "aTexcoord");
    pool_shader_wvp = sceGxmProgramFindParameterByName(vertex, "wvp");
    pool_shader_beam = sceGxmProgramFindParameterByName(vertex, "uBeam");
    pool_shader_colour = sceGxmProgramFindParameterByName(fragment, "uColour");
    pool_shader_bias = sceGxmProgramFindParameterByName(vertex, "uBias");
    pool_shader_alpha = sceGxmProgramFindParameterByName(fragment, "uAlpha");
    pool_shader_fog = sceGxmProgramFindParameterByName(vertex, "uFog");
    if (!position || !texcoord || !pool_shader_wvp || !pool_shader_beam || !pool_shader_colour
        || !pool_shader_bias || !pool_shader_alpha || !pool_shader_fog) {
        return -2;
    }
    attributes[0].streamIndex = 0;
    attributes[0].offset = 0;
    attributes[0].format = SCE_GXM_ATTRIBUTE_FORMAT_F32;
    attributes[0].componentCount = 3;
    attributes[0].regIndex = sceGxmProgramParameterGetResourceIndex(position);
    attributes[1].streamIndex = 0;
    attributes[1].offset = 12;
    attributes[1].format = SCE_GXM_ATTRIBUTE_FORMAT_F32;
    attributes[1].componentCount = 2;
    attributes[1].regIndex = sceGxmProgramParameterGetResourceIndex(texcoord);
    stream.stride = sizeof(vita2d_texture_vertex);
    stream.indexSource = SCE_GXM_INDEX_SOURCE_INDEX_16BIT;

    result = sceGxmShaderPatcherRegisterProgram(patcher, vertex, &vertex_id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, fragment, &fragment_id);
    if (result < 0) {
        return result;
    }
    pool_shader_fragment_id = fragment_id;
    result = sceGxmShaderPatcherCreateVertexProgram(
        patcher, vertex_id, attributes, 2, &stream, 1, &pool_shader_vertex);
    if (result < 0) {
        pool_shader_vertex = NULL;
        return result;
    }
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        fragment_id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        nfsu2_msaa_mode(),
        &add,
        vertex,
        &pool_shader_fragment);
    if (result < 0) {
        pool_shader_fragment = NULL;
        return result;
    }
    return 0;
}

int nfsu2_pool_shader_ready(void)
{
    return pool_shader_vertex && pool_shader_fragment;
}

/* A texture sampled at its edge past it, as the pool's two are. */
void nfsu2_texture_clamp(vita2d_texture *texture)
{
    if (texture) {
        sceGxmTextureSetUAddrMode(&texture->gxm_tex, SCE_GXM_TEXTURE_ADDR_CLAMP);
        sceGxmTextureSetVAddrMode(&texture->gxm_tex, SCE_GXM_TEXTURE_ADDR_CLAMP);
    }
}

/* One batch of the beam through the pool's program: `count` vertices of the
 * world's textured buffer, its texture, the pool's two, the beam's matrix
 * (16 floats, as the world's), the bulb's colour with the clip's scale in
 * its fourth, the clip depth's bias toward the eye and the alpha's weight
 * (1 for a cutout), and the fog at the surface's depth (pool_v.cg's uFog;
 * NULL for none). The caller has depth writes off and the light pass's
 * bias on. Checked as the other draws are. */
/* The pool's draw through a vertex program and its parameters: the plain
 * one, or the light stream's with `lights` as stream 1. */
static int draw_pool_through(
    SceGxmVertexProgram *vertex_program,
    SceGxmFragmentProgram *fragment_program,
    const SceGxmProgramParameter *wvp_param,
    const SceGxmProgramParameter *beam_param,
    const SceGxmProgramParameter *bias_param,
    const SceGxmProgramParameter *fog_param,
    const SceGxmProgramParameter *colour_param,
    const SceGxmProgramParameter *alpha_param,
    const vita2d_texture *texture,
    const vita2d_texture *headlights,
    const vita2d_texture *clip,
    const vita2d_texture_vertex *vertices,
    const uint32_t *lights,
    size_t count,
    const float *beam,
    const float *colour,
    float bias,
    float alpha_weight,
    const float *fog,
    unsigned int *failed_call)
{
    /* The fog's factor 1 at every depth: the layers fog the term after. */
    static const float unfogged[4] = { 0.0f, 0.0f, 1.0f, 0.0f };
    void *vertex_uniforms = NULL;
    void *fragment_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    if (!vertex_program || !fragment_program || !texture || !headlights || !clip
        || !vertices) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    set_vertex_program(vertex_program);
    set_fragment_program(fragment_program);

    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, wvp_param, 0, 16, _vita2d_ortho_matrix);
    sceGxmSetUniformDataF(vertex_uniforms, beam_param, 0, 16, beam);
    sceGxmSetUniformDataF(vertex_uniforms, bias_param, 0, 1, &bias);
    sceGxmSetUniformDataF(vertex_uniforms, fog_param, 0, 4, fog ? fog : unfogged);

    result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &fragment_uniforms);
    if (result < 0 || !fragment_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_FRAGMENT_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(fragment_uniforms, colour_param, 0, 4, colour);
    if (alpha_param) {
        sceGxmSetUniformDataF(fragment_uniforms, alpha_param, 0, 1, &alpha_weight);
    }

    set_fill();
    set_texture(texture);
    sceGxmSetFragmentTexture(_vita2d_context, 1, &headlights->gxm_tex);
    sceGxmSetFragmentTexture(_vita2d_context, 2, &clip->gxm_tex);
    sceGxmSetVertexStream(_vita2d_context, 0, vertices);
    if (lights) {
        sceGxmSetVertexStream(_vita2d_context, 1, lights);
    }
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

int nfsu2_draw_pool_shader(
    const vita2d_texture *texture,
    const vita2d_texture *headlights,
    const vita2d_texture *clip,
    const vita2d_texture_vertex *vertices,
    size_t count,
    const float *beam,
    const float *colour,
    float bias,
    float alpha_weight,
    const float *fog,
    unsigned int *failed_call)
{
    return draw_pool_through(
        pool_shader_vertex,
        pool_shader_fragment,
        pool_shader_wvp,
        pool_shader_beam,
        pool_shader_bias,
        pool_shader_fog,
        pool_shader_colour,
        pool_shader_alpha,
        texture,
        headlights,
        clip,
        vertices,
        NULL,
        count,
        beam,
        colour,
        bias,
        alpha_weight,
        fog,
        failed_call);
}

/* The same with the vertex's alpha, `lights` its run of the world's light
 * buffer (one RGBA8 a vertex): over a translucent surface (`tested` 0) the
 * term weighed by t0.a v0.a, over an alpha-tested one (`tested` 1) whole
 * where t0.a v0.a passes the test. */
int nfsu2_draw_pool_lit(
    const vita2d_texture *texture,
    const vita2d_texture *headlights,
    const vita2d_texture *clip,
    const vita2d_texture_vertex *vertices,
    const uint32_t *lights,
    size_t count,
    const float *beam,
    const float *colour,
    float bias,
    float alpha_weight,
    const float *fog,
    int tested,
    unsigned int *failed_call)
{
    if (!lights) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    return draw_pool_through(
        pool_lit_vertex,
        tested ? pool_cutout_fragment : pool_lit_fragment,
        pool_lit_wvp,
        pool_lit_beam,
        pool_lit_bias,
        pool_lit_fog,
        tested ? pool_cutout_colour : pool_shader_colour,
        tested ? NULL : pool_shader_alpha,
        texture,
        headlights,
        clip,
        vertices,
        lights,
        count,
        beam,
        colour,
        bias,
        alpha_weight,
        fog,
        failed_call);
}

/* The world's opaque faces in one pass (item 62, A3; shaders/world_lit_v.cg
 * and world_lit_f.cg, compiled on the device): the texture and the cook's
 * light per vertex together, IDI_WORLD_FX's sat(2 t0 v0), patched with no
 * blend so GXM draws it opaque and the tile's hidden surface removal applies.
 * It replaces the opaque pass's plain draw and the light pass's second draw
 * of the same triangles (item 60), and with them the light pass's depth
 * bias. Stream 0 is the world's textured buffer, stream 1 its light buffer,
 * as the light pass reads them. The beam variant (A4; world_beam_v.cg and
 * world_beam_f.cg) adds the headlamps' pool, IDI_WORLDHEADLIGHT_FX's
 * sat(2 t0 (v0 + t1 t2 HeadlightColor)), for the batches the beam reaches,
 * which were drawn once more by the pool's program. Made once after
 * vita2d_init from the GXPs, which must stay alive while registered; NULL
 * when absent or refused, and the world keeps its passes. */
static SceGxmVertexProgram *world_lit_vertex = NULL;
static SceGxmFragmentProgram *world_lit_fragment = NULL;
/* A damaged window's glass (item 192): the same program blended over the
 * frame as vita2d blends the glass it stands in for. NULL if GXM refuses,
 * and the window keeps its glass. */
static SceGxmFragmentProgram *world_glass_fragment = NULL;
static const SceGxmProgramParameter *world_lit_wvp = NULL;
static const SceGxmProgramParameter *world_lit_tint = NULL;
/* The rest of the world lit per vertex (item 60's rest; IDI_WORLD_FX lights
 * every world draw from v0, the port drew these at one colour a batch):
 *   translucent  a material of pack blend byte 1, 3 or 4, world_lit_f.cg
 *                blended SRCALPHA/INVSRCALPHA over the frame at its
 *                t0.a v0.a, not alpha-tested (no such texture has the test
 *                byte), the caller writing no depth (0x5BCC30);
 *   cutout       blend byte 0 with the test byte 1, world_cutout_f.cg: the
 *                test at 95/255 on t0.a v0.a, no blend, depth written.
 * Both through world_lit_v.cg, whose GXP is kept here to link the second.
 * NULL when refused or absent, and those batches keep their one colour. */
static const SceGxmProgram *world_lit_vertex_gxp = NULL;
static SceGxmFragmentProgram *world_translucent_fragment = NULL;
/* added  a material of pack blend byte 2, world_lit_f.cg added
 *        SRCALPHA/ONE, sat(2 t0 v0) x t0.a v0.a, no depth written and no
 *        fog: IDI_WORLDNOFOG_FX, which every added world material takes
 *        (0x5C5930), passes v1 as IDI_WORLD_FX does (LIGHTS.md 1.1). */
static SceGxmFragmentProgram *world_added_fragment = NULL;
/* A translucent material fogged at its own depth (item 60's rest): blend
 * 1 writes no depth, so the port's fog layers (N7) would fog it by the
 * surface behind it; while the fog is drawn its batches are drawn after
 * the layers through world_fog_v.cg and world_fog_f.cg, the fog factor of
 * the clip's w as the original's vertex program takes view Z (0x5BDDE0),
 * and the colour mixed toward the fog's before the blend, as D3D's fog
 * does. Blended as the translucent program. */
static SceGxmVertexProgram *world_fog_vertex = NULL;
static SceGxmFragmentProgram *world_fog_fragment = NULL;
static const SceGxmProgramParameter *world_fog_wvp = NULL;
static const SceGxmProgramParameter *world_fog_params = NULL;
static const SceGxmProgramParameter *world_fog_tint = NULL;
static const SceGxmProgramParameter *world_fog_colour = NULL;
static SceGxmFragmentProgram *world_cutout_fragment = NULL;
static const SceGxmProgramParameter *world_cutout_tint = NULL;
static SceGxmVertexProgram *world_beam_vertex = NULL;
static SceGxmFragmentProgram *world_beam_fragment = NULL;
static const SceGxmProgramParameter *world_beam_wvp = NULL;
static const SceGxmProgramParameter *world_beam_beam = NULL;
static const SceGxmProgramParameter *world_beam_tint = NULL;
static const SceGxmProgramParameter *world_beam_colour = NULL;

/* The two attributes of the textured buffer and the light's, for both. */
static int make_lit_vertex_program(
    const SceGxmProgram *vertex,
    SceGxmShaderPatcherId vertex_id,
    SceGxmVertexProgram **out)
{
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmVertexAttribute attributes[3];
    SceGxmVertexStream streams[2];
    const SceGxmProgramParameter *position;
    const SceGxmProgramParameter *texcoord;
    const SceGxmProgramParameter *light;
    int result;

    position = sceGxmProgramFindParameterByName(vertex, "aPosition");
    texcoord = sceGxmProgramFindParameterByName(vertex, "aTexcoord");
    light = sceGxmProgramFindParameterByName(vertex, "aLight");
    if (!patcher || !position || !texcoord || !light) {
        return -2;
    }
    attributes[0].streamIndex = 0;
    attributes[0].offset = 0;
    attributes[0].format = SCE_GXM_ATTRIBUTE_FORMAT_F32;
    attributes[0].componentCount = 3;
    attributes[0].regIndex = sceGxmProgramParameterGetResourceIndex(position);
    attributes[1].streamIndex = 0;
    attributes[1].offset = 12;
    attributes[1].format = SCE_GXM_ATTRIBUTE_FORMAT_F32;
    attributes[1].componentCount = 2;
    attributes[1].regIndex = sceGxmProgramParameterGetResourceIndex(texcoord);
    attributes[2].streamIndex = 1;
    attributes[2].offset = 0;
    attributes[2].format = SCE_GXM_ATTRIBUTE_FORMAT_U8N;
    attributes[2].componentCount = 4;
    attributes[2].regIndex = sceGxmProgramParameterGetResourceIndex(light);
    streams[0].stride = sizeof(vita2d_texture_vertex);
    streams[0].indexSource = SCE_GXM_INDEX_SOURCE_INDEX_16BIT;
    streams[1].stride = sizeof(uint32_t);
    streams[1].indexSource = SCE_GXM_INDEX_SOURCE_INDEX_16BIT;
    result = sceGxmShaderPatcherCreateVertexProgram(
        patcher, vertex_id, attributes, 3, streams, 2, out);
    if (result < 0) {
        *out = NULL;
    }
    return result;
}

/* The pool's light-stream variant (pool_lit_v.cg with pool_f's fragment
 * program, already registered by nfsu2_create_pool_shader), blended as the
 * pool's: ONE/ONE on colour, alpha kept. */
int nfsu2_create_pool_lit_shader(const void *vertex_gxp)
{
    static const SceGxmBlendInfo add = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    const SceGxmProgram *vertex = (const SceGxmProgram *)vertex_gxp;
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId vertex_id;
    int result;

    if (pool_lit_vertex && pool_lit_fragment) {
        return 0;
    }
    if (!patcher || !vertex || !pool_shader_fragment) {
        return -1;
    }
    result = sceGxmProgramCheck(vertex);
    if (result < 0) {
        return result;
    }
    pool_lit_wvp = sceGxmProgramFindParameterByName(vertex, "wvp");
    pool_lit_beam = sceGxmProgramFindParameterByName(vertex, "uBeam");
    pool_lit_bias = sceGxmProgramFindParameterByName(vertex, "uBias");
    pool_lit_fog = sceGxmProgramFindParameterByName(vertex, "uFog");
    if (!pool_lit_wvp || !pool_lit_beam || !pool_lit_bias || !pool_lit_fog) {
        return -2;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, vertex, &vertex_id);
    if (result < 0) {
        return result;
    }
    result = make_lit_vertex_program(vertex, vertex_id, &pool_lit_vertex);
    if (result < 0) {
        return result;
    }
    pool_lit_vertex_gxp = vertex;
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        pool_shader_fragment_id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        nfsu2_msaa_mode(),
        &add,
        vertex,
        &pool_lit_fragment);
    if (result < 0) {
        pool_lit_fragment = NULL;
        return result;
    }
    return 0;
}

int nfsu2_pool_lit_ready(void)
{
    return pool_lit_vertex && pool_lit_fragment;
}

/* The alpha-tested surface's pool program (pool_cutout_f.cg) against the
 * light stream's vertex program, which must be made first; blended as the
 * pool's. */
int nfsu2_create_pool_cutout_shader(const void *fragment_gxp)
{
    static const SceGxmBlendInfo add = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    const SceGxmProgram *fragment = (const SceGxmProgram *)fragment_gxp;
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId fragment_id;
    int result;

    if (pool_cutout_fragment) {
        return 0;
    }
    if (!patcher || !fragment || !pool_lit_vertex || !pool_lit_vertex_gxp) {
        return -1;
    }
    result = sceGxmProgramCheck(fragment);
    if (result < 0) {
        return result;
    }
    pool_cutout_colour = sceGxmProgramFindParameterByName(fragment, "uColour");
    if (!pool_cutout_colour) {
        return -2;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, fragment, &fragment_id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        fragment_id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        nfsu2_msaa_mode(),
        &add,
        pool_lit_vertex_gxp,
        &pool_cutout_fragment);
    if (result < 0) {
        pool_cutout_fragment = NULL;
        return result;
    }
    return 0;
}

int nfsu2_pool_cutout_ready(void)
{
    return pool_lit_vertex && pool_cutout_fragment;
}

int nfsu2_create_world_lit_program(const void *vertex_gxp, const void *fragment_gxp)
{
    const SceGxmProgram *vertex = (const SceGxmProgram *)vertex_gxp;
    const SceGxmProgram *fragment = (const SceGxmProgram *)fragment_gxp;
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId vertex_id;
    SceGxmShaderPatcherId fragment_id;
    int result;

    if (world_lit_vertex && world_lit_fragment) {
        return 0;
    }
    if (!patcher || !vertex || !fragment) {
        return -1;
    }
    result = sceGxmProgramCheck(vertex);
    if (result < 0) {
        return result;
    }
    result = sceGxmProgramCheck(fragment);
    if (result < 0) {
        return result;
    }
    world_lit_wvp = sceGxmProgramFindParameterByName(vertex, "wvp");
    world_lit_tint = sceGxmProgramFindParameterByName(fragment, "uTint");
    if (!world_lit_wvp || !world_lit_tint) {
        return -2;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, vertex, &vertex_id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, fragment, &fragment_id);
    if (result < 0) {
        return result;
    }
    result = make_lit_vertex_program(vertex, vertex_id, &world_lit_vertex);
    if (result < 0) {
        return result;
    }
    /* No blend: opaque, in vita2d's multisample mode (item 94). */
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        fragment_id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        nfsu2_msaa_mode(),
        NULL,
        vertex,
        &world_lit_fragment);
    if (result < 0) {
        world_lit_fragment = NULL;
        return result;
    }
    {
        static const SceGxmBlendInfo glass = {
            .colorMask = SCE_GXM_COLOR_MASK_ALL,
            .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
            .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
            .colorSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
            .colorDst = SCE_GXM_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
            .alphaSrc = SCE_GXM_BLEND_FACTOR_ONE,
            .alphaDst = SCE_GXM_BLEND_FACTOR_ZERO,
        };
        if (sceGxmShaderPatcherCreateFragmentProgram(
                patcher,
                fragment_id,
                SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
                nfsu2_msaa_mode(),
                &glass,
                vertex,
                &world_glass_fragment) < 0) {
            world_glass_fragment = NULL;
        }
    }
    {
        /* Blend 1's SRCALPHA/INVSRCALPHA on all four channels, the alpha
         * as the cutout program it replaces left it. */
        static const SceGxmBlendInfo over = {
            .colorMask = SCE_GXM_COLOR_MASK_ALL,
            .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
            .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
            .colorSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
            .colorDst = SCE_GXM_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
            .alphaSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
            .alphaDst = SCE_GXM_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
        };
        if (sceGxmShaderPatcherCreateFragmentProgram(
                patcher,
                fragment_id,
                SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
                nfsu2_msaa_mode(),
                &over,
                vertex,
                &world_translucent_fragment) < 0) {
            world_translucent_fragment = NULL;
        }
    }
    {
        /* Blend 2's SRCALPHA/ONE, the alpha as the added program's. */
        static const SceGxmBlendInfo added = {
            .colorMask = SCE_GXM_COLOR_MASK_ALL,
            .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
            .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
            .colorSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
            .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
            .alphaSrc = SCE_GXM_BLEND_FACTOR_ONE,
            .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
        };
        if (sceGxmShaderPatcherCreateFragmentProgram(
                patcher,
                fragment_id,
                SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
                nfsu2_msaa_mode(),
                &added,
                vertex,
                &world_added_fragment) < 0) {
            world_added_fragment = NULL;
        }
    }
    world_lit_vertex_gxp = vertex;
    return 0;
}

int nfsu2_world_added_ready(void)
{
    return world_lit_vertex && world_added_fragment;
}

/* The fogged translucent pair (above), from world_fog_v.cg's and
 * world_fog_f.cg's GXPs, which must stay alive while registered. */
int nfsu2_create_world_fog_program(const void *vertex_gxp, const void *fragment_gxp)
{
    const SceGxmProgram *vertex = (const SceGxmProgram *)vertex_gxp;
    const SceGxmProgram *fragment = (const SceGxmProgram *)fragment_gxp;
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId vertex_id;
    SceGxmShaderPatcherId fragment_id;
    int result;
    static const SceGxmBlendInfo over = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
    };

    if (world_fog_vertex && world_fog_fragment) {
        return 0;
    }
    if (!patcher || !vertex || !fragment) {
        return -1;
    }
    result = sceGxmProgramCheck(vertex);
    if (result < 0) {
        return result;
    }
    result = sceGxmProgramCheck(fragment);
    if (result < 0) {
        return result;
    }
    world_fog_wvp = sceGxmProgramFindParameterByName(vertex, "wvp");
    world_fog_params = sceGxmProgramFindParameterByName(vertex, "uFog");
    world_fog_tint = sceGxmProgramFindParameterByName(fragment, "uTint");
    world_fog_colour = sceGxmProgramFindParameterByName(fragment, "uFogColour");
    if (!world_fog_wvp || !world_fog_params || !world_fog_tint || !world_fog_colour) {
        return -2;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, vertex, &vertex_id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, fragment, &fragment_id);
    if (result < 0) {
        return result;
    }
    result = make_lit_vertex_program(vertex, vertex_id, &world_fog_vertex);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        fragment_id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        nfsu2_msaa_mode(),
        &over,
        vertex,
        &world_fog_fragment);
    if (result < 0) {
        world_fog_fragment = NULL;
        return result;
    }
    return 0;
}

int nfsu2_world_fog_ready(void)
{
    return world_fog_vertex && world_fog_fragment;
}

/* One translucent batch fogged at its own depth: as the translucent draw,
 * with `fog` the factor's far, 1 / (far - near), lowest factor and
 * strength (rain::FogDraw) and `fog_colour` the fog's colour, 0 to 1. The
 * caller has depth writes off. Checked as the other draws are; no lean
 * reuse, a few draws a frame. */
int nfsu2_draw_world_fog(
    const vita2d_texture *texture,
    const vita2d_texture_vertex *vertices,
    const uint32_t *lights,
    size_t count,
    const float *tint,
    const float *fog,
    const float *fog_colour,
    unsigned int *failed_call)
{
    void *vertex_uniforms = NULL;
    void *fragment_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    if (!world_fog_vertex || !world_fog_fragment || !texture || !vertices || !lights || !tint
        || !fog || !fog_colour) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    set_vertex_program(world_fog_vertex);
    set_fragment_program(world_fog_fragment);
    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, world_fog_wvp, 0, 16, _vita2d_ortho_matrix);
    sceGxmSetUniformDataF(vertex_uniforms, world_fog_params, 0, 4, fog);
    result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &fragment_uniforms);
    if (result < 0 || !fragment_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_FRAGMENT_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(fragment_uniforms, world_fog_tint, 0, 4, tint);
    sceGxmSetUniformDataF(fragment_uniforms, world_fog_colour, 0, 4, fog_colour);
    /* The lit draw's kept reservations are not this program's. */
    lean_lit_vertex_uniforms = NULL;
    lean_lit_fragment_uniforms = NULL;

    set_fill();
    set_texture(texture);
    sceGxmSetVertexStream(_vita2d_context, 0, vertices);
    sceGxmSetVertexStream(_vita2d_context, 1, lights);
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

int nfsu2_world_lit_ready(void)
{
    return world_lit_vertex && world_lit_fragment;
}

int nfsu2_world_translucent_ready(void)
{
    return world_lit_vertex && world_translucent_fragment;
}

/* The cutouts' program (above), from world_cutout_f.cg's GXP, which must
 * stay alive while registered; after nfsu2_create_world_lit_program. */
int nfsu2_create_world_cutout_program(const void *fragment_gxp)
{
    const SceGxmProgram *fragment = (const SceGxmProgram *)fragment_gxp;
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId fragment_id;
    int result;

    if (world_cutout_fragment) {
        return 0;
    }
    if (!patcher || !fragment || !world_lit_vertex || !world_lit_vertex_gxp) {
        return -1;
    }
    result = sceGxmProgramCheck(fragment);
    if (result < 0) {
        return result;
    }
    world_cutout_tint = sceGxmProgramFindParameterByName(fragment, "uTint");
    if (!world_cutout_tint) {
        return -2;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, fragment, &fragment_id);
    if (result < 0) {
        return result;
    }
    /* No blend: blend byte 0 writes what passes the test whole. */
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        fragment_id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        nfsu2_msaa_mode(),
        NULL,
        world_lit_vertex_gxp,
        &world_cutout_fragment);
    if (result < 0) {
        world_cutout_fragment = NULL;
        return result;
    }
    return 0;
}

int nfsu2_world_cutout_ready(void)
{
    return world_lit_vertex && world_cutout_fragment;
}

int nfsu2_create_world_beam_program(const void *vertex_gxp, const void *fragment_gxp)
{
    const SceGxmProgram *vertex = (const SceGxmProgram *)vertex_gxp;
    const SceGxmProgram *fragment = (const SceGxmProgram *)fragment_gxp;
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId vertex_id;
    SceGxmShaderPatcherId fragment_id;
    int result;

    if (world_beam_vertex && world_beam_fragment) {
        return 0;
    }
    if (!patcher || !vertex || !fragment) {
        return -1;
    }
    result = sceGxmProgramCheck(vertex);
    if (result < 0) {
        return result;
    }
    result = sceGxmProgramCheck(fragment);
    if (result < 0) {
        return result;
    }
    world_beam_wvp = sceGxmProgramFindParameterByName(vertex, "wvp");
    world_beam_beam = sceGxmProgramFindParameterByName(vertex, "uBeam");
    world_beam_tint = sceGxmProgramFindParameterByName(fragment, "uTint");
    world_beam_colour = sceGxmProgramFindParameterByName(fragment, "uColour");
    if (!world_beam_wvp || !world_beam_beam || !world_beam_tint || !world_beam_colour) {
        return -2;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, vertex, &vertex_id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, fragment, &fragment_id);
    if (result < 0) {
        return result;
    }
    result = make_lit_vertex_program(vertex, vertex_id, &world_beam_vertex);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        fragment_id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        nfsu2_msaa_mode(),
        NULL,
        vertex,
        &world_beam_fragment);
    if (result < 0) {
        world_beam_fragment = NULL;
        return result;
    }
    return 0;
}

int nfsu2_world_beam_ready(void)
{
    return world_beam_vertex && world_beam_fragment;
}

/* One batch of the world through a per-vertex program: `count` vertices of
 * the world's textured buffer with their light from `lights`, its texture
 * and `tint` (the level in rgb, the alpha's weight in a). `program` is 0
 * the opaque one, 1 the cutouts', 2 the translucent one, 3 the added one
 * (above). The caller sets the depth writes: on for 0 and 1, off for 2
 * and 3. Checked as the other
 * draws are. */
int nfsu2_draw_world_lit_as(
    int program,
    const vita2d_texture *texture,
    const vita2d_texture_vertex *vertices,
    const uint32_t *lights,
    size_t count,
    const float *tint,
    unsigned int *failed_call)
{
    void *vertex_uniforms = NULL;
    void *fragment_uniforms = NULL;
    const SceGxmFragmentProgram *fragment = program == 1 ? world_cutout_fragment
        : program == 2                                   ? world_translucent_fragment
        : program == 3                                   ? world_added_fragment
                                                         : world_lit_fragment;
    const SceGxmProgramParameter *tint_param = program == 1 ? world_cutout_tint : world_lit_tint;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    if (!world_lit_vertex || !fragment || !tint_param || !texture || !vertices || !lights
        || !tint) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    set_vertex_program(world_lit_vertex);
    set_fragment_program(fragment);

    /* Lean: the last reservation again while it holds the same floats. */
    if (lean_active && lean_lit_vertex_uniforms
        && lean_lit_vertex_uses < LEAN_UNIFORM_REUSES
        && memcmp(lean_lit_wvp, _vita2d_ortho_matrix, sizeof(lean_lit_wvp)) == 0) {
        result = sceGxmSetVertexDefaultUniformBuffer(_vita2d_context, lean_lit_vertex_uniforms);
        if (result < 0) {
            lean_lit_vertex_uniforms = NULL;
            return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
        }
        lean_lit_vertex_uses++;
    } else {
        result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
        if (result < 0 || !vertex_uniforms) {
            lean_lit_vertex_uniforms = NULL;
            return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
        }
        sceGxmSetUniformDataF(vertex_uniforms, world_lit_wvp, 0, 16, _vita2d_ortho_matrix);
        lean_lit_vertex_uniforms = lean_active ? vertex_uniforms : NULL;
        memcpy(lean_lit_wvp, _vita2d_ortho_matrix, sizeof(lean_lit_wvp));
        lean_lit_vertex_uses = 0;
    }

    if (lean_active && lean_lit_fragment_uniforms
        && lean_lit_fragment_uses < LEAN_UNIFORM_REUSES
        && lean_lit_tint_param == tint_param
        && memcmp(lean_lit_tint, tint, sizeof(lean_lit_tint)) == 0) {
        result = sceGxmSetFragmentDefaultUniformBuffer(_vita2d_context, lean_lit_fragment_uniforms);
        if (result < 0) {
            lean_lit_fragment_uniforms = NULL;
            return refuse(failed_call, NFSU2_DRAW_FRAGMENT_UNIFORMS, result);
        }
        lean_lit_fragment_uses++;
    } else {
        result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &fragment_uniforms);
        if (result < 0 || !fragment_uniforms) {
            lean_lit_fragment_uniforms = NULL;
            return refuse(failed_call, NFSU2_DRAW_FRAGMENT_UNIFORMS, result);
        }
        sceGxmSetUniformDataF(fragment_uniforms, tint_param, 0, 4, tint);
        lean_lit_fragment_uniforms = lean_active ? fragment_uniforms : NULL;
        lean_lit_tint_param = tint_param;
        memcpy(lean_lit_tint, tint, sizeof(lean_lit_tint));
        lean_lit_fragment_uses = 0;
    }

    set_fill();
    set_texture(texture);
    sceGxmSetVertexStream(_vita2d_context, 0, vertices);
    sceGxmSetVertexStream(_vita2d_context, 1, lights);
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

int nfsu2_glass_ready(void)
{
    return world_lit_vertex && world_glass_fragment && glass_add_fragment_program
        && light_vertex_program;
}

/* A damaged window (item 192), as IDI_CAR_FX draws a window's texture:
 * `texture x diffuse` at the glass's alpha, blended over the frame as the
 * glass is (`lights`: half the diffuse without the glass's colour, the
 * alpha), then `alpha x specular` added (`speculars`), over `count`
 * vertices of `vertices`, the window's own positions and texture
 * coordinates. `tint` is the world-lit program's (its rgb doubled). */
int nfsu2_draw_glass(
    const vita2d_texture *texture,
    const vita2d_texture_vertex *vertices,
    const uint32_t *lights,
    const uint32_t *speculars,
    size_t count,
    const float *tint,
    unsigned int *failed_call)
{
    void *vertex_uniforms = NULL;
    void *fragment_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    if (!nfsu2_glass_ready() || !texture || !vertices || !lights || !speculars || !tint) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    set_vertex_program(world_lit_vertex);
    set_fragment_program(world_glass_fragment);

    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, world_lit_wvp, 0, 16, _vita2d_ortho_matrix);

    result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &fragment_uniforms);
    if (result < 0 || !fragment_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_FRAGMENT_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(fragment_uniforms, world_lit_tint, 0, 4, tint);

    set_fill();
    set_texture(texture);
    sceGxmSetVertexStream(_vita2d_context, 0, vertices);
    sceGxmSetVertexStream(_vita2d_context, 1, lights);
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return draw_light_run(glass_add_fragment_program, vertices, speculars, count, failed_call);
}

/* Depth of Field's depth (N86, src/depth_of_field.rs): IDI_WORLD_FX's and
 * IDI_CAR_FX's second pass, the view's depth at FocalRange into the frame's
 * alpha alone, over a world or car buffer's positions, textured (stride of
 * vita2d_texture_vertex) or coloured (vita2d_color_vertex). Made once from
 * the compiled GXPs, which must stay alive while registered; NULL when
 * refused, and the effect is not drawn. */
static SceGxmVertexProgram *depth_alpha_textured = NULL;
static SceGxmVertexProgram *depth_alpha_colored = NULL;
static SceGxmFragmentProgram *depth_alpha_fragment = NULL;
static const SceGxmProgramParameter *depth_alpha_wvp = NULL;
static const SceGxmProgramParameter *depth_alpha_range = NULL;

static int make_depth_alpha_vertex(
    const SceGxmProgram *vertex,
    SceGxmShaderPatcherId vertex_id,
    unsigned int stride,
    SceGxmVertexProgram **out)
{
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmVertexAttribute attribute;
    SceGxmVertexStream stream;
    const SceGxmProgramParameter *position =
        sceGxmProgramFindParameterByName(vertex, "aPosition");
    int result;

    if (!patcher || !position) {
        return -2;
    }
    attribute.streamIndex = 0;
    attribute.offset = 0;
    attribute.format = SCE_GXM_ATTRIBUTE_FORMAT_F32;
    attribute.componentCount = 3;
    attribute.regIndex = sceGxmProgramParameterGetResourceIndex(position);
    stream.stride = stride;
    stream.indexSource = SCE_GXM_INDEX_SOURCE_INDEX_16BIT;
    result = sceGxmShaderPatcherCreateVertexProgram(
        patcher, vertex_id, &attribute, 1, &stream, 1, out);
    if (result < 0) {
        *out = NULL;
    }
    return result;
}

int nfsu2_create_depth_alpha_program(const void *vertex_gxp, const void *fragment_gxp)
{
    static const SceGxmBlendInfo alpha_only = {
        .colorMask = SCE_GXM_COLOR_MASK_A,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .colorDst = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ZERO,
    };
    const SceGxmProgram *vertex = (const SceGxmProgram *)vertex_gxp;
    const SceGxmProgram *fragment = (const SceGxmProgram *)fragment_gxp;
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId vertex_id;
    SceGxmShaderPatcherId fragment_id;
    int result;

    if (depth_alpha_textured && depth_alpha_colored && depth_alpha_fragment) {
        return 0;
    }
    if (!patcher || !vertex || !fragment) {
        return -1;
    }
    result = sceGxmProgramCheck(vertex);
    if (result >= 0) {
        result = sceGxmProgramCheck(fragment);
    }
    if (result < 0) {
        return result;
    }
    depth_alpha_wvp = sceGxmProgramFindParameterByName(vertex, "wvp");
    depth_alpha_range = sceGxmProgramFindParameterByName(vertex, "uRange");
    if (!depth_alpha_wvp || !depth_alpha_range) {
        return -2;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, vertex, &vertex_id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, fragment, &fragment_id);
    if (result < 0) {
        return result;
    }
    result = make_depth_alpha_vertex(
        vertex, vertex_id, sizeof(vita2d_texture_vertex), &depth_alpha_textured);
    if (result >= 0) {
        result = make_depth_alpha_vertex(
            vertex, vertex_id, sizeof(vita2d_color_vertex), &depth_alpha_colored);
    }
    if (result < 0) {
        return result;
    }
    /* The frame's alpha alone, in vita2d's multisample mode (item 94). */
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        fragment_id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        nfsu2_msaa_mode(),
        &alpha_only,
        vertex,
        &depth_alpha_fragment);
    if (result < 0) {
        depth_alpha_fragment = NULL;
    }
    return result;
}

int nfsu2_depth_alpha_ready(void)
{
    return depth_alpha_textured && depth_alpha_colored && depth_alpha_fragment;
}

/* `count` vertices of `vertices`, a textured buffer's or (`colored`) a
 * coloured one's, under `matrix` (16 floats, vita2d's), their depth at
 * `range` into the frame's alpha. The caller sets the depth test. */
int nfsu2_draw_depth_alpha(
    const void *vertices,
    int colored,
    size_t count,
    const float *matrix,
    float range,
    unsigned int *failed_call)
{
    const float ranges[4] = { range, 0.0f, 0.0f, 0.0f };
    void *vertex_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    if (!nfsu2_depth_alpha_ready() || !vertices || !matrix) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    set_vertex_program(colored ? depth_alpha_colored : depth_alpha_textured);
    set_fragment_program(depth_alpha_fragment);
    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, depth_alpha_wvp, 0, 16, matrix);
    sceGxmSetUniformDataF(vertex_uniforms, depth_alpha_range, 0, 4, ranges);
    set_fill();
    sceGxmSetVertexStream(_vita2d_context, 0, vertices);
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

/* The same with the pool: the pool's two textures, the beam's matrix (16
 * floats, as the world's) and the bulb's colour with the clip's scale in its
 * fourth, as nfsu2_draw_pool_shader takes them. */
int nfsu2_draw_world_beam(
    const vita2d_texture *texture,
    const vita2d_texture *headlights,
    const vita2d_texture *clip,
    const vita2d_texture_vertex *vertices,
    const uint32_t *lights,
    size_t count,
    const float *tint,
    const float *beam,
    const float *colour,
    unsigned int *failed_call)
{
    void *vertex_uniforms = NULL;
    void *fragment_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    if (!world_beam_vertex || !world_beam_fragment || !texture || !headlights || !clip
        || !vertices || !lights || !tint || !beam || !colour) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    set_vertex_program(world_beam_vertex);
    set_fragment_program(world_beam_fragment);

    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, world_beam_wvp, 0, 16, _vita2d_ortho_matrix);
    sceGxmSetUniformDataF(vertex_uniforms, world_beam_beam, 0, 16, beam);

    result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &fragment_uniforms);
    if (result < 0 || !fragment_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_FRAGMENT_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(fragment_uniforms, world_beam_tint, 0, 4, tint);
    sceGxmSetUniformDataF(fragment_uniforms, world_beam_colour, 0, 4, colour);

    set_fill();
    set_texture(texture);
    sceGxmSetFragmentTexture(_vita2d_context, 1, &headlights->gxm_tex);
    sceGxmSetFragmentTexture(_vita2d_context, 2, &clip->gxm_tex);
    sceGxmSetVertexStream(_vita2d_context, 0, vertices);
    sceGxmSetVertexStream(_vita2d_context, 1, lights);
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

/* The car in one pass (item 62, A6; shaders/car_lit_v.cg and car_lit_f.cg,
 * compiled on the device): IDI_CAR_FX's sum where a part's lit batches were
 * drawn plain, then multiplied by the light pass, then the specular and the
 * cube added in two more passes (items 60 and 14). Stream 0 is the part's
 * textured buffer, 1 its light, 2 its specular, 3 its weight and reflected
 * vector, as the three passes read them; the cube on unit 1 (the part's own
 * texture when there is none, at scale 0). Patched with no blend, opaque.
 * Made once after vita2d_init from the GXPs, which must stay alive while
 * registered; NULL when absent or refused, and the car keeps its passes. */
static SceGxmVertexProgram *car_lit_vertex = NULL;
static SceGxmFragmentProgram *car_lit_fragment = NULL;
static const SceGxmProgramParameter *car_lit_wvp = NULL;
static const SceGxmProgramParameter *car_lit_turn = NULL;
static const SceGxmProgramParameter *car_lit_tint = NULL;
static const SceGxmProgramParameter *car_lit_scale = NULL;

int nfsu2_create_car_lit_program(const void *vertex_gxp, const void *fragment_gxp)
{
    const SceGxmProgram *vertex = (const SceGxmProgram *)vertex_gxp;
    const SceGxmProgram *fragment = (const SceGxmProgram *)fragment_gxp;
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId vertex_id;
    SceGxmShaderPatcherId fragment_id;
    SceGxmVertexAttribute attributes[6];
    SceGxmVertexStream streams[4];
    const SceGxmProgramParameter *names[6];
    static const char *const attribute_names[6] = {
        "aPosition", "aTexcoord", "aLight", "aSpecular", "aWeight", "aReflect"
    };
    int result;

    if (car_lit_vertex && car_lit_fragment) {
        return 0;
    }
    if (!patcher || !vertex || !fragment) {
        return -1;
    }
    result = sceGxmProgramCheck(vertex);
    if (result < 0) {
        return result;
    }
    result = sceGxmProgramCheck(fragment);
    if (result < 0) {
        return result;
    }
    for (unsigned int index = 0; index < 6; ++index) {
        names[index] = sceGxmProgramFindParameterByName(vertex, attribute_names[index]);
        if (!names[index]) {
            return -2;
        }
    }
    car_lit_wvp = sceGxmProgramFindParameterByName(vertex, "wvp");
    car_lit_turn = sceGxmProgramFindParameterByName(vertex, "uTurn");
    car_lit_tint = sceGxmProgramFindParameterByName(fragment, "uTint");
    car_lit_scale = sceGxmProgramFindParameterByName(fragment, "uScale");
    if (!car_lit_wvp || !car_lit_turn || !car_lit_tint || !car_lit_scale) {
        return -2;
    }
    /* The textured buffer: position and texcoord. */
    attributes[0].streamIndex = 0;
    attributes[0].offset = 0;
    attributes[0].format = SCE_GXM_ATTRIBUTE_FORMAT_F32;
    attributes[0].componentCount = 3;
    attributes[0].regIndex = sceGxmProgramParameterGetResourceIndex(names[0]);
    attributes[1].streamIndex = 0;
    attributes[1].offset = 12;
    attributes[1].format = SCE_GXM_ATTRIBUTE_FORMAT_F32;
    attributes[1].componentCount = 2;
    attributes[1].regIndex = sceGxmProgramParameterGetResourceIndex(names[1]);
    /* The light and the specular, RGBA8 each. */
    attributes[2].streamIndex = 1;
    attributes[2].offset = 0;
    attributes[2].format = SCE_GXM_ATTRIBUTE_FORMAT_U8N;
    attributes[2].componentCount = 4;
    attributes[2].regIndex = sceGxmProgramParameterGetResourceIndex(names[2]);
    attributes[3].streamIndex = 2;
    attributes[3].offset = 0;
    attributes[3].format = SCE_GXM_ATTRIBUTE_FORMAT_U8N;
    attributes[3].componentCount = 4;
    attributes[3].regIndex = sceGxmProgramParameterGetResourceIndex(names[3]);
    /* The environment's two words: the weight, then the vector. */
    attributes[4].streamIndex = 3;
    attributes[4].offset = 0;
    attributes[4].format = SCE_GXM_ATTRIBUTE_FORMAT_U8N;
    attributes[4].componentCount = 4;
    attributes[4].regIndex = sceGxmProgramParameterGetResourceIndex(names[4]);
    attributes[5].streamIndex = 3;
    attributes[5].offset = 4;
    attributes[5].format = SCE_GXM_ATTRIBUTE_FORMAT_S8N;
    attributes[5].componentCount = 4;
    attributes[5].regIndex = sceGxmProgramParameterGetResourceIndex(names[5]);
    streams[0].stride = sizeof(vita2d_texture_vertex);
    streams[0].indexSource = SCE_GXM_INDEX_SOURCE_INDEX_16BIT;
    streams[1].stride = sizeof(uint32_t);
    streams[1].indexSource = SCE_GXM_INDEX_SOURCE_INDEX_16BIT;
    streams[2].stride = sizeof(uint32_t);
    streams[2].indexSource = SCE_GXM_INDEX_SOURCE_INDEX_16BIT;
    streams[3].stride = 2 * sizeof(uint32_t);
    streams[3].indexSource = SCE_GXM_INDEX_SOURCE_INDEX_16BIT;

    result = sceGxmShaderPatcherRegisterProgram(patcher, vertex, &vertex_id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, fragment, &fragment_id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherCreateVertexProgram(
        patcher, vertex_id, attributes, 6, streams, 4, &car_lit_vertex);
    if (result < 0) {
        car_lit_vertex = NULL;
        return result;
    }
    /* No blend: opaque, in vita2d's multisample mode (item 94). */
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        fragment_id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        nfsu2_msaa_mode(),
        NULL,
        vertex,
        &car_lit_fragment);
    if (result < 0) {
        car_lit_fragment = NULL;
        return result;
    }
    return 0;
}

int nfsu2_car_lit_ready(void)
{
    return car_lit_vertex && car_lit_fragment;
}

/* One batch of a car part through the one-pass program: `count` vertices of
 * its textured buffer with their light, specular and environment from the
 * three parallel buffers, its texture, the cube (NULL for none: the texture
 * stands in at `scale` 0), the draw's tint (RGBA, 0 to 1), the turn from
 * the part's space to the cube's (16 floats, row vectors) and the cube's
 * scale. The caller has depth writes on. Checked as the other draws are. */
int nfsu2_draw_car_lit(
    const vita2d_texture *texture,
    const vita2d_texture *cube,
    const vita2d_texture_vertex *vertices,
    const uint32_t *lights,
    const uint32_t *speculars,
    const uint32_t *envmap,
    size_t count,
    const float *tint,
    const float *turn,
    float scale,
    unsigned int *failed_call)
{
    void *vertex_uniforms = NULL;
    void *fragment_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    if (!car_lit_vertex || !car_lit_fragment || !texture || !vertices || !lights || !speculars
        || !envmap || !tint || !turn) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    set_vertex_program(car_lit_vertex);
    set_fragment_program(car_lit_fragment);

    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, car_lit_wvp, 0, 16, _vita2d_ortho_matrix);
    sceGxmSetUniformDataF(vertex_uniforms, car_lit_turn, 0, 16, turn);

    result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &fragment_uniforms);
    if (result < 0 || !fragment_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_FRAGMENT_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(fragment_uniforms, car_lit_tint, 0, 4, tint);
    sceGxmSetUniformDataF(fragment_uniforms, car_lit_scale, 0, 1, &scale);

    set_fill();
    set_texture(texture);
    sceGxmSetFragmentTexture(_vita2d_context, 1, cube ? &cube->gxm_tex : &texture->gxm_tex);
    sceGxmSetVertexStream(_vita2d_context, 0, vertices);
    sceGxmSetVertexStream(_vita2d_context, 1, lights);
    sceGxmSetVertexStream(_vita2d_context, 2, speculars);
    sceGxmSetVertexStream(_vita2d_context, 3, envmap);
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

/* The car's environment pass (item 14, src/car_envmap.rs): the runtime's own
 * programs (shaders/envmap_v.cg, envmap_f.cg), compiled on the device. It
 * draws the car's opaque textured runs once more after the specular, each
 * vertex's weight and reflected vector from a parallel stream of two words
 * (stream 1: RGBA8 weight, then the vector as signed bytes), and adds the
 * cube's texel along the interpolated vector at DST_ALPHA/ONE, the frame's
 * alpha being the texel's texA as the specular pass takes it; the frame's
 * alpha is kept. Made once after vita2d_init from the two GXPs, which must
 * stay alive while registered; NULL when they are absent or refused, and the
 * car keeps its reflection per vertex. */
static SceGxmVertexProgram *envmap_vertex = NULL;
static SceGxmFragmentProgram *envmap_fragment = NULL;
static const SceGxmProgramParameter *envmap_wvp = NULL;
static const SceGxmProgramParameter *envmap_turn = NULL;
static const SceGxmProgramParameter *envmap_bias = NULL;
static const SceGxmProgramParameter *envmap_scale = NULL;

int nfsu2_create_envmap_program(const void *vertex_gxp, const void *fragment_gxp)
{
    static const SceGxmBlendInfo add = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_DST_ALPHA,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    const SceGxmProgram *vertex = (const SceGxmProgram *)vertex_gxp;
    const SceGxmProgram *fragment = (const SceGxmProgram *)fragment_gxp;
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId vertex_id;
    SceGxmShaderPatcherId fragment_id;
    SceGxmVertexAttribute attributes[3];
    SceGxmVertexStream streams[2];
    const SceGxmProgramParameter *position;
    const SceGxmProgramParameter *weight;
    const SceGxmProgramParameter *reflect;
    int result;

    if (envmap_vertex && envmap_fragment) {
        return 0;
    }
    if (!patcher || !vertex || !fragment) {
        return -1;
    }
    result = sceGxmProgramCheck(vertex);
    if (result < 0) {
        return result;
    }
    result = sceGxmProgramCheck(fragment);
    if (result < 0) {
        return result;
    }
    position = sceGxmProgramFindParameterByName(vertex, "aPosition");
    weight = sceGxmProgramFindParameterByName(vertex, "aWeight");
    reflect = sceGxmProgramFindParameterByName(vertex, "aReflect");
    envmap_wvp = sceGxmProgramFindParameterByName(vertex, "wvp");
    envmap_turn = sceGxmProgramFindParameterByName(vertex, "uTurn");
    envmap_bias = sceGxmProgramFindParameterByName(vertex, "uBias");
    envmap_scale = sceGxmProgramFindParameterByName(fragment, "uScale");
    if (!position || !weight || !reflect || !envmap_wvp || !envmap_turn || !envmap_bias
        || !envmap_scale) {
        return -2;
    }
    attributes[0].streamIndex = 0;
    attributes[0].offset = 0;
    attributes[0].format = SCE_GXM_ATTRIBUTE_FORMAT_F32;
    attributes[0].componentCount = 3;
    attributes[0].regIndex = sceGxmProgramParameterGetResourceIndex(position);
    attributes[1].streamIndex = 1;
    attributes[1].offset = 0;
    attributes[1].format = SCE_GXM_ATTRIBUTE_FORMAT_U8N;
    attributes[1].componentCount = 4;
    attributes[1].regIndex = sceGxmProgramParameterGetResourceIndex(weight);
    attributes[2].streamIndex = 1;
    attributes[2].offset = 4;
    attributes[2].format = SCE_GXM_ATTRIBUTE_FORMAT_S8N;
    attributes[2].componentCount = 4;
    attributes[2].regIndex = sceGxmProgramParameterGetResourceIndex(reflect);
    streams[0].stride = sizeof(vita2d_texture_vertex);
    streams[0].indexSource = SCE_GXM_INDEX_SOURCE_INDEX_16BIT;
    streams[1].stride = 2 * sizeof(uint32_t);
    streams[1].indexSource = SCE_GXM_INDEX_SOURCE_INDEX_16BIT;

    result = sceGxmShaderPatcherRegisterProgram(patcher, vertex, &vertex_id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, fragment, &fragment_id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherCreateVertexProgram(
        patcher, vertex_id, attributes, 3, streams, 2, &envmap_vertex);
    if (result < 0) {
        envmap_vertex = NULL;
        return result;
    }
    /* In vita2d's own mode (item 94). */
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher,
        fragment_id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
        nfsu2_msaa_mode(),
        &add,
        vertex,
        &envmap_fragment);
    if (result < 0) {
        envmap_fragment = NULL;
        return result;
    }
    return 0;
}

int nfsu2_envmap_program_ready(void)
{
    return envmap_vertex && envmap_fragment;
}

/* One run of the car's textured faces through the environment pass: `count`
 * vertices from `positions` (the part's textured buffer) with their weight
 * and vector from `envmap` (two words a vertex), the cube's faces in `cube`,
 * `turn` the part's space to the cube's (16 floats, row vectors), the clip
 * depth's bias toward the eye and the term's scale. The caller has depth
 * writes off and the light pass's bias on. Checked as the other draws are. */
int nfsu2_draw_envmap(
    const vita2d_texture *cube,
    const vita2d_texture_vertex *positions,
    const uint32_t *envmap,
    size_t count,
    const float *turn,
    float bias,
    float scale,
    unsigned int *failed_call)
{
    void *vertex_uniforms = NULL;
    void *fragment_uniforms = NULL;
    int result;

    if (failed_call) {
        *failed_call = NFSU2_DRAW_DRAWN;
    }
    if (!envmap_vertex || !envmap_fragment || !cube || !positions || !envmap || !turn) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, NFSU2_DRAW_EMPTY_RESERVATION);
    }
    set_vertex_program(envmap_vertex);
    set_fragment_program(envmap_fragment);

    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
    if (result < 0 || !vertex_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_VERTEX_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(vertex_uniforms, envmap_wvp, 0, 16, _vita2d_ortho_matrix);
    sceGxmSetUniformDataF(vertex_uniforms, envmap_turn, 0, 16, turn);
    sceGxmSetUniformDataF(vertex_uniforms, envmap_bias, 0, 1, &bias);

    result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &fragment_uniforms);
    if (result < 0 || !fragment_uniforms) {
        return refuse(failed_call, NFSU2_DRAW_FRAGMENT_UNIFORMS, result);
    }
    sceGxmSetUniformDataF(fragment_uniforms, envmap_scale, 0, 1, &scale);

    set_fill();
    set_texture(cube);
    sceGxmSetVertexStream(_vita2d_context, 0, positions);
    sceGxmSetVertexStream(_vita2d_context, 1, envmap);
    result = sceGxmDraw(
        _vita2d_context,
        SCE_GXM_PRIMITIVE_TRIANGLES,
        SCE_GXM_INDEX_FORMAT_U16,
        vita2d_get_linear_indices(),
        count);
    if (result < 0) {
        return refuse(failed_call, NFSU2_DRAW_SUBMIT, result);
    }
    return 0;
}

/* Moves the calling thread off the main thread's core and below its priority.
 * `priority_delta` is added to the caller's current priority (a larger number
 * is a lower priority on the Vita); `cpu_mask` is a SCE_KERNEL_CPU_MASK_USER_*
 * value or a union of them. Returns the first failing result, or 0. */
int nfsu2_place_current_thread(int priority_delta, unsigned int cpu_mask) {
    SceUID thread = sceKernelGetThreadId();
    int current = nfsu2_own_priority();
    int result = 0;
    if (current >= 0) {
        result = sceKernelChangeThreadPriority(thread, current + priority_delta);
        if (result < 0) {
            return result;
        }
    }
    result = sceKernelChangeThreadCpuAffinityMask(thread, (int)cpu_mask);
    return result < 0 ? result : 0;
}

/* The calling thread's id, for the run log's `thread` lines. */
int nfsu2_current_thread(void) {
    return sceKernelGetThreadId();
}

/* The main thread's stack: what the process parameters asked
 * (`sceUserMainThreadStackSize`) and, called on the main thread, what the
 * kernel made (-1 when it does not say), for the run log's `build` line. */
int nfsu2_main_stack(unsigned int *asked) {
    SceKernelThreadInfo info;
    memset(&info, 0, sizeof(info));
    info.size = sizeof(info);
    *asked = sceUserMainThreadStackSize;
    if (sceKernelGetThreadInfo(sceKernelGetThreadId(), &info) < 0) {
        return -1;
    }
    return info.stackSize;
}

/* The calling thread's own priority and its CPU affinity mask: for the run
 * log's `thread` lines, for a helper's record of what it goes back to and for
 * a placement beside the caller. Not the kernel's plain reading: the main
 * thread may have this thread lifted for the heap just then
 * (`vita_heap_lock.c`), and a helper that kept that as its own stood over the
 * sound for the rest of the run. */
void nfsu2_current_thread_placement(int *priority, int *cpu_mask) {
    *priority = nfsu2_own_priority();
    *cpu_mask = sceKernelGetThreadCpuAffinityMask(sceKernelGetThreadId());
}
