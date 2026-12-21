/* The movies (item 170; src/movie_player.rs, src/movie_stream.rs): a ring
 * of picture slots, each VP6's three planes in memory the GPU reads as U8
 * textures, and the runtime's own program (shaders/movie_f.cg) that turns
 * them to colour as the original's tables do (0x7004F7, 0x6FFD4A), linked
 * with vita2d's texture vertex program.
 *
 * The original converts on the CPU into a BGRA texture (0x5BF9B0); here the
 * decode thread copies the planes into a free slot and the GPU converts as
 * it draws, which costs the CPU nothing. The picture is drawn into the
 * display's scene, opaque, over the movie screen's black backdrop; without
 * the program there is no movie, and the screen's player passes it. */

#include <string.h>

#include <psp2/gxm.h>
#include <psp2/kernel/sysmem.h>
#include <vita2d.h>

extern SceGxmContext *_vita2d_context;
extern SceGxmVertexProgram *_vita2d_textureVertexProgram;
extern const SceGxmProgramParameter *_vita2d_textureWvpParam;
extern const SceGxmProgram texture_v_gxp_start;
extern SceGxmMultisampleMode nfsu2_msaa_mode(void);
extern void *gpu_alloc(
    SceKernelMemBlockType type,
    unsigned int size,
    unsigned int alignment,
    unsigned int attribs,
    SceUID *uid);
extern void gpu_free(SceUID uid);

#define MOVIE_SLOTS_MAX 8u
#define SCREEN_HALF_WIDTH 480.0f
#define SCREEN_HALF_HEIGHT 272.0f

static SceGxmFragmentProgram *movie_program = NULL;
static SceUID ring_uid = -1;
static unsigned char *ring = NULL;
static unsigned int ring_slots = 0;
static unsigned int slot_bytes = 0;
static unsigned int plane_width[3];
static unsigned int plane_height[3];
static unsigned int plane_offset[3];
static SceGxmTexture planes[MOVIE_SLOTS_MAX][3];

static const float identity[16] = {
    1.0f, 0.0f, 0.0f, 0.0f,
    0.0f, 1.0f, 0.0f, 0.0f,
    0.0f, 0.0f, 1.0f, 0.0f,
    0.0f, 0.0f, 0.0f, 1.0f,
};

int nfsu2_movie_ready(void)
{
    return movie_program != NULL;
}

/* Made once: 0, or the first refusal. `fragment` is the compiled program,
 * which must stay alive while registered. */
int nfsu2_movie_create(const void *fragment)
{
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    const SceGxmProgram *program = (const SceGxmProgram *)fragment;
    SceGxmShaderPatcherId id;
    int result;

    if (movie_program) {
        return 0;
    }
    if (!program || !patcher || !_vita2d_textureVertexProgram || !_vita2d_textureWvpParam) {
        return -1;
    }
    result = sceGxmProgramCheck(program);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, program, &id);
    if (result < 0) {
        return result;
    }
    result = sceGxmShaderPatcherCreateFragmentProgram(patcher, id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4, nfsu2_msaa_mode(), NULL, &texture_v_gxp_start,
        &movie_program);
    if (result < 0) {
        movie_program = NULL;
    }
    return result;
}

void nfsu2_movie_free(void)
{
    if (ring_uid >= 0) {
        gpu_free(ring_uid);
    }
    ring_uid = -1;
    ring = NULL;
    ring_slots = 0;
    slot_bytes = 0;
}

static unsigned int align(unsigned int value, unsigned int to)
{
    return (value + to - 1u) & ~(to - 1u);
}

/* A ring of `slots` pictures in memory of `type`, its size a multiple of
 * `grain`. */
static int movie_alloc_typed(unsigned int width, unsigned int height, unsigned int slots,
    SceKernelMemBlockType type, unsigned int grain);

/* A ring of `slots` pictures `width` by `height` (the backing's rows, a
 * power of two), each plane cleared to black: 0, or a refusal. */
int nfsu2_movie_alloc(unsigned int width, unsigned int height, unsigned int slots)
{
    return movie_alloc_typed(width, height, slots, SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE,
        4096u);
}

/* The same ring in physically contiguous memory, which the hardware H.264
 * decoder writes into (it refuses the uncached heap, 0x80620007): its size
 * rounded to the 1 MiB phycont takes (vita2d rounds only to 4 KiB outside
 * CDRAM). Each slot's planes stand Y, U, V, so at a width and height that
 * are multiples of 16 the chroma is where the decoder's raster puts it. */
int nfsu2_movie_alloc_phycont(unsigned int width, unsigned int height, unsigned int slots)
{
    return movie_alloc_typed(width, height, slots,
        SCE_KERNEL_MEMBLOCK_TYPE_USER_MAIN_PHYCONT_NC_RW, 1024u * 1024u);
}

static int movie_alloc_typed(unsigned int width, unsigned int height, unsigned int slots,
    SceKernelMemBlockType type, unsigned int grain)
{
    unsigned int offset = 0;
    nfsu2_movie_free();
    if (!width || !height || (width & 15u) || (height & 1u) || !slots || slots > MOVIE_SLOTS_MAX) {
        return -1;
    }
    for (unsigned int plane = 0; plane < 3; ++plane) {
        plane_width[plane] = plane ? width / 2u : width;
        plane_height[plane] = plane ? height / 2u : height;
        plane_offset[plane] = offset;
        offset = align(offset + plane_width[plane] * plane_height[plane],
            SCE_GXM_TEXTURE_ALIGNMENT);
    }
    slot_bytes = offset;
    ring = gpu_alloc(type, align(slot_bytes * slots, grain),
        SCE_GXM_TEXTURE_ALIGNMENT, SCE_GXM_MEMORY_ATTRIB_READ, &ring_uid);
    if (!ring) {
        ring_uid = -1;
        return -2;
    }
    ring_slots = slots;
    for (unsigned int slot = 0; slot < slots; ++slot) {
        unsigned char *base = ring + slot * slot_bytes;
        for (unsigned int plane = 0; plane < 3; ++plane) {
            SceGxmTexture *texture = &planes[slot][plane];
            int result;
            memset(base + plane_offset[plane], plane ? 128 : 0,
                plane_width[plane] * plane_height[plane]);
            result = sceGxmTextureInitLinear(texture, base + plane_offset[plane],
                SCE_GXM_TEXTURE_FORMAT_U8_RRRR, plane_width[plane], plane_height[plane], 0);
            if (result < 0) {
                nfsu2_movie_free();
                return result;
            }
            sceGxmTextureSetMinFilter(texture, SCE_GXM_TEXTURE_FILTER_LINEAR);
            sceGxmTextureSetMagFilter(texture, SCE_GXM_TEXTURE_FILTER_LINEAR);
            sceGxmTextureSetUAddrMode(texture, SCE_GXM_TEXTURE_ADDR_CLAMP);
            sceGxmTextureSetVAddrMode(texture, SCE_GXM_TEXTURE_ADDR_CLAMP);
        }
    }
    return 0;
}

/* The ring's memory: slot `slot`'s plane `plane` (Y, U, V), its rows
 * `nfsu2_movie_stride(plane)` bytes apart; NULL out of range. */
unsigned char *nfsu2_movie_plane(unsigned int slot, unsigned int plane)
{
    if (!ring || slot >= ring_slots || plane > 2u) {
        return NULL;
    }
    return ring + slot * slot_bytes + plane_offset[plane];
}

unsigned int nfsu2_movie_stride(unsigned int plane)
{
    return plane > 2u ? 0u : plane_width[plane];
}

/* Slot `slot` into the display's scene over `corners` (screen pixels: top
 * left, top right, bottom right, bottom left), U from 0 to 1 and V from
 * `v_top` to `v_bottom`. 0, or the first refusal. */
int nfsu2_movie_draw(unsigned int slot, const float *corners, float v_top, float v_bottom)
{
    vita2d_texture_vertex *vertices;
    void *uniforms = NULL;
    /* The strip's order: top left, top right, bottom left, bottom right. */
    static const unsigned int order[4] = { 0, 1, 3, 2 };
    static const float u[4] = { 0.0f, 1.0f, 0.0f, 1.0f };
    int result;

    if (!movie_program || !ring || slot >= ring_slots || !corners) {
        return -1;
    }
    vertices = (vita2d_texture_vertex *)vita2d_pool_memalign(
        4 * sizeof(vita2d_texture_vertex), sizeof(vita2d_texture_vertex));
    if (!vertices) {
        return -2;
    }
    for (unsigned int i = 0; i < 4; ++i) {
        const float *point = corners + 2u * order[i];
        vertices[i].x = point[0] / SCREEN_HALF_WIDTH - 1.0f;
        vertices[i].y = 1.0f - point[1] / SCREEN_HALF_HEIGHT;
        vertices[i].z = 0.5f;
        vertices[i].u = u[i];
        vertices[i].v = i < 2 ? v_top : v_bottom;
    }
    sceGxmSetFrontDepthFunc(_vita2d_context, SCE_GXM_DEPTH_FUNC_ALWAYS);
    sceGxmSetBackDepthFunc(_vita2d_context, SCE_GXM_DEPTH_FUNC_ALWAYS);
    sceGxmSetFrontDepthWriteEnable(_vita2d_context, SCE_GXM_DEPTH_WRITE_DISABLED);
    sceGxmSetBackDepthWriteEnable(_vita2d_context, SCE_GXM_DEPTH_WRITE_DISABLED);
    sceGxmSetFrontPolygonMode(_vita2d_context, SCE_GXM_POLYGON_MODE_TRIANGLE_FILL);
    sceGxmSetBackPolygonMode(_vita2d_context, SCE_GXM_POLYGON_MODE_TRIANGLE_FILL);
    sceGxmSetVertexProgram(_vita2d_context, _vita2d_textureVertexProgram);
    sceGxmSetFragmentProgram(_vita2d_context, movie_program);
    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &uniforms);
    if (result < 0 || !uniforms) {
        return result < 0 ? result : -3;
    }
    sceGxmSetUniformDataF(uniforms, _vita2d_textureWvpParam, 0, 16, identity);
    for (unsigned int plane = 0; plane < 3; ++plane) {
        sceGxmSetFragmentTexture(_vita2d_context, plane, &planes[slot][plane]);
    }
    sceGxmSetVertexStream(_vita2d_context, 0, vertices);
    return sceGxmDraw(_vita2d_context, SCE_GXM_PRIMITIVE_TRIANGLE_STRIP,
        SCE_GXM_INDEX_FORMAT_U16, vita2d_get_linear_indices(), 4);
}
