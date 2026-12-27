/* The original's Over Bright (g_OverBrightEnable, 0x870CFC; item 57). The
 * chain and its constants are src/bloom.rs's, read from SPEED2.EXE's
 * executable; this draws it on GXM.
 *
 * The world's scene ends before the coronas, its depth stored
 * (nfsu2_bloom_display_depth). The frame the display surface then holds is
 * taken at half size into C; its bright pass into A; A filtered across into
 * B and down into A, twice; A less C at `subtract`; S, the glow kept from
 * frame to frame, faded and A added at `strength` (nfsu2_bloom_run). The
 * display's scene begins again with its depth loaded, the coronas are drawn
 * as before, and S is added over the frame (nfsu2_bloom_composite). With
 * Light Trails on (item 215; src/light_trails.rs) the coronas are drawn into
 * S instead, after its fade and before the glow, whether or not Over Bright
 * is on (nfsu2_trails_run).
 *
 * The four targets are 480 x 272 A8B8G8R8, one block and one render target
 * with no depth. The display's scenes are begun on a render target of this
 * file's, made as vita2d makes its own but for two scenes a frame, since
 * vita2d's is made for one. The programs are vita2d's own (texture, texture
 * tint, clear) under the chain's blends, and the bright pass and the filter,
 * compiled on the device (shaders/bloom_*.cg); those drawn into the targets
 * are patched for no multisampling, the composite for the display's mode. */

#include <string.h>

#include <psp2/gxm.h>
#include <psp2/kernel/sysmem.h>
#include <vita2d.h>

extern SceGxmContext *_vita2d_context;
extern SceGxmVertexProgram *_vita2d_textureVertexProgram;
extern const SceGxmProgramParameter *_vita2d_textureWvpParam;
extern const SceGxmProgram texture_v_gxp_start;
extern const SceGxmProgram texture_f_gxp_start;
extern const SceGxmProgram texture_tint_f_gxp_start;
extern const SceGxmProgram clear_v_gxp_start;
extern const SceGxmProgram clear_f_gxp_start;
extern SceGxmMultisampleMode nfsu2_msaa_mode(void);
/* The frame's coronas for S (vita_texture_bridge.c). */
extern int nfsu2_trails_staged(void);
extern int nfsu2_trails_draw(const SceGxmTexture *frame);
extern const SceGxmRenderTarget *nfsu2_mirror_render_target(void);
extern const SceGxmRenderTarget *nfsu2_envmap_render_target(void);
extern const SceGxmRenderTarget *nfsu2_drops_render_target(void);
extern void *gpu_alloc(
    SceKernelMemBlockType type,
    unsigned int size,
    unsigned int alignment,
    unsigned int attribs,
    SceUID *uid);
extern void gpu_free(SceUID uid);

#define BLOOM_WIDTH 480u
#define BLOOM_HEIGHT 272u
#define FRAME_WIDTH 960u
#define FRAME_HEIGHT 544u
#define BLOOM_BYTES (BLOOM_WIDTH * BLOOM_HEIGHT * 4u)

enum { BLOOM_A, BLOOM_B, BLOOM_C, BLOOM_S, BLOOM_TARGETS };

static SceGxmRenderTarget *bloom_target = NULL;
static SceGxmRenderTarget *display_target = NULL;
static SceGxmColorSurface bloom_surfaces[BLOOM_TARGETS];
static SceGxmTexture bloom_textures[BLOOM_TARGETS];
static SceGxmTexture frame_texture;
static SceUID bloom_memory_uid = -1;
static SceUID bloom_quad_uid = -1;
static unsigned int bloom_memory_type = 0;
static vita2d_texture_vertex *bloom_quad = NULL;
static float *bloom_clear_quad = NULL;

static SceGxmVertexProgram *clear_vertex = NULL;
static SceGxmFragmentProgram *copy_program = NULL;
static SceGxmFragmentProgram *bright_program = NULL;
static SceGxmFragmentProgram *blur_program = NULL;
static SceGxmFragmentProgram *subtract_program = NULL;
static SceGxmFragmentProgram *fade_program = NULL;
static SceGxmFragmentProgram *add_program = NULL;
static SceGxmFragmentProgram *composite_program = NULL;
static const SceGxmProgramParameter *tint_param = NULL;
static const SceGxmProgramParameter *taps_param = NULL;
/* The bright pass's offset, the cutoff 0x5BC180 leaves each frame (N60). */
static const SceGxmProgramParameter *offset_param = NULL;
static const SceGxmProgramParameter *clear_colour_param = NULL;

/* Motion Blur's render target (N60, at the end), declared here for the
 * scene wrapper. */
static SceGxmRenderTarget *motion_target = NULL;
/* Enhanced Contrast's (layer 3, at the end), and its graded frame while
 * this frame's break has made one: what Over Bright and Motion Blur read in
 * place of the display's surface, as the original's chain runs after the
 * filter. */
static SceGxmRenderTarget *contrast_target = NULL;
static void *contrast_graded = NULL;
/* Depth of Field's (N86, at the end), and its frame while this frame's
 * break has made one: what Enhanced Contrast, Motion Blur and Over Bright
 * read in place of the display's surface, the original's coming after it. */
static SceGxmRenderTarget *dof_target = NULL;
static void *dof_frame = NULL;

/* The display's scene as the wrapper saw it last: its surface's memory, and
 * what the next display scene does with its depth. */
static void *display_data = NULL;
static int display_depth_load = 0;
static int display_depth_store = 0;

static const float identity[16] = {
    1.0f, 0.0f, 0.0f, 0.0f,
    0.0f, 1.0f, 0.0f, 0.0f,
    0.0f, 0.0f, 1.0f, 0.0f,
    0.0f, 0.0f, 0.0f, 1.0f,
};

/* 0x7FF1CC across and 0x7FF19C down: (du, dv, weight, 0) a tap, the
 * offsets over the half size (src/bloom.rs taps()). */
static const float across[16] = {
    1.0f / BLOOM_WIDTH, 0.0f, 1.0f / 3.0f, 0.0f,
    3.0f / BLOOM_WIDTH, 0.0f, 1.0f / 6.0f, 0.0f,
    -1.0f / BLOOM_WIDTH, 0.0f, 1.0f / 3.0f, 0.0f,
    -3.0f / BLOOM_WIDTH, 0.0f, 1.0f / 6.0f, 0.0f,
};
static const float down[16] = {
    0.0f, 1.0f / BLOOM_HEIGHT, 1.0f / 3.0f, 0.0f,
    0.0f, 3.0f / BLOOM_HEIGHT, 1.0f / 6.0f, 0.0f,
    0.0f, -1.0f / BLOOM_HEIGHT, 1.0f / 3.0f, 0.0f,
    0.0f, -3.0f / BLOOM_HEIGHT, 1.0f / 6.0f, 0.0f,
};

/* The filter's passes, 0x7FF110. */
#define BLOOM_PASSES 2

/* Item 62, REPORT-gpu A5a: a depth of this file's own for the display's
 * scenes, in CDRAM. vita2d puts the display's depth in uncached main
 * memory, and Over Bright's break stores it at the world's scene's end and
 * loads it again for the display's second scene: at 4x, 960 x 544 x 4
 * samples x 4 bytes, 8.4 MB written and 8.4 MB read a frame over the
 * memory bus. Made once after vita2d_init, before the textures' heap takes
 * the rest of CDRAM, as vita2d makes its own (S8D24, tiled, the stride and
 * sample count by the multisample mode; the stencil is packed in S8D24, so
 * no separate buffer); swapped in by the scene wrapper for every display
 * scene while Developer > World light > Over Bright depth in CDRAM is on,
 * with the modes the break asks for set on it. Refused, the display keeps
 * vita2d's depth. */
static SceGxmDepthStencilSurface display_depth;
static SceUID display_depth_uid = -1;
static int display_depth_made = 0;
static int display_depth_wanted = 0;
static unsigned int display_depth_bytes = 0;

int nfsu2_display_depth_create(void)
{
    const unsigned int aligned_width =
        (FRAME_WIDTH + SCE_GXM_TILE_SIZEX - 1u) & ~(SCE_GXM_TILE_SIZEX - 1u);
    const unsigned int aligned_height =
        (FRAME_HEIGHT + SCE_GXM_TILE_SIZEY - 1u) & ~(SCE_GXM_TILE_SIZEY - 1u);
    unsigned int samples = aligned_width * aligned_height;
    unsigned int stride = aligned_width;
    void *memory;
    int result;

    if (display_depth_made) {
        return 0;
    }
    switch (nfsu2_msaa_mode()) {
    case SCE_GXM_MULTISAMPLE_4X:
        samples *= 4u;
        stride *= 2u;
        break;
    case SCE_GXM_MULTISAMPLE_2X:
        samples *= 2u;
        break;
    default:
        break;
    }
    memory = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_CDRAM_RW, 4u * samples,
        SCE_GXM_DEPTHSTENCIL_SURFACE_ALIGNMENT,
        SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE, &display_depth_uid);
    if (!memory) {
        display_depth_uid = -1;
        return -1;
    }
    result = sceGxmDepthStencilSurfaceInit(&display_depth, SCE_GXM_DEPTH_STENCIL_FORMAT_S8D24,
        SCE_GXM_DEPTH_STENCIL_SURFACE_TILED, stride, memory, NULL);
    if (result < 0) {
        gpu_free(display_depth_uid);
        display_depth_uid = -1;
        return result;
    }
    display_depth_bytes = 4u * samples;
    display_depth_made = 1;
    return 0;
}

/* The bytes it took, 0 if it was not made. */
unsigned int nfsu2_display_depth_bytes(void)
{
    return display_depth_made ? display_depth_bytes : 0u;
}

/* Whether the display's scenes take it, from the next scene. */
void nfsu2_display_depth_use(int on)
{
    display_depth_wanted = on;
}

/* Called by the scene wrapper (vita_texture_bridge.c) before every scene
 * begins. A display scene takes this file's render target once there is
 * one, notes its surface's memory, swaps in the CDRAM depth when asked and
 * sets that depth's modes as asked, once. The targets' own scenes pass
 * through. */
const SceGxmRenderTarget *nfsu2_bloom_scene_begins(
    const SceGxmRenderTarget *render_target,
    const SceGxmColorSurface *colour,
    const SceGxmDepthStencilSurface **depth_in_out)
{
    const SceGxmDepthStencilSurface *depth = depth_in_out ? *depth_in_out : NULL;
    if (bloom_target && render_target == bloom_target) {
        return render_target;
    }
    /* Motion Blur's (N60, below). */
    if (motion_target && render_target == motion_target) {
        return render_target;
    }
    /* Enhanced Contrast's (layer 3, below). */
    if (contrast_target && render_target == contrast_target) {
        return render_target;
    }
    /* Depth of Field's (N86, below). */
    if (dof_target && render_target == dof_target) {
        return render_target;
    }
    /* The rearview mirror's (vita_mirror.c, item 108) pass through too. */
    if (render_target && render_target == nfsu2_mirror_render_target()) {
        return render_target;
    }
    /* And the car's environment cube's faces (vita_envmap.c, item 14). */
    if (render_target && render_target == nfsu2_envmap_render_target()) {
        return render_target;
    }
    /* And the rain's drops' copy of the frame (vita_drops.c, N7). */
    if (render_target && render_target == nfsu2_drops_render_target()) {
        return render_target;
    }
    if (colour) {
        display_data = sceGxmColorSurfaceGetData(colour);
    }
    if (depth) {
        SceGxmDepthStencilSurface *surface = display_depth_made && display_depth_wanted
            ? &display_depth
            : (SceGxmDepthStencilSurface *)depth;
        sceGxmDepthStencilSurfaceSetForceLoadMode(surface,
            display_depth_load ? SCE_GXM_DEPTH_STENCIL_FORCE_LOAD_ENABLED
                               : SCE_GXM_DEPTH_STENCIL_FORCE_LOAD_DISABLED);
        sceGxmDepthStencilSurfaceSetForceStoreMode(surface,
            display_depth_store ? SCE_GXM_DEPTH_STENCIL_FORCE_STORE_ENABLED
                                : SCE_GXM_DEPTH_STENCIL_FORCE_STORE_DISABLED);
        *depth_in_out = surface;
    }
    display_depth_load = 0;
    display_depth_store = 0;
    return display_target ? display_target : render_target;
}

/* What the next display scene does with its depth: loads it (the scene
 * after the bloom) or stores it at its end (the world's, before it). */
void nfsu2_bloom_display_depth(int load, int store)
{
    display_depth_load = load;
    display_depth_store = store;
}

static void init_texture(SceGxmTexture *texture, void *data, unsigned int width, unsigned int height);

/* The display surface the last display scene left, as a texture, for the
 * rain's drops (vita_drops.c): 0, or -1 before any display scene has begun. */
int nfsu2_bloom_frame_texture(SceGxmTexture *out)
{
    if (!display_data) {
        return -1;
    }
    init_texture(out, display_data, FRAME_WIDTH, FRAME_HEIGHT);
    return 0;
}

static int make_program(
    const SceGxmProgram *fragment,
    const SceGxmProgram *vertex,
    const SceGxmBlendInfo *blend,
    SceGxmMultisampleMode mode,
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
    result = sceGxmShaderPatcherCreateFragmentProgram(
        patcher, id, SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4, mode, blend, vertex, out);
    if (result < 0) {
        *out = NULL;
    }
    return result;
}

static int make_clear_vertex(void)
{
    SceGxmShaderPatcher *patcher = vita2d_get_shader_patcher();
    SceGxmShaderPatcherId id;
    SceGxmVertexAttribute attribute;
    SceGxmVertexStream stream;
    const SceGxmProgramParameter *position;
    int result;

    position = sceGxmProgramFindParameterByName(&clear_v_gxp_start, "aPosition");
    if (!patcher || !position) {
        return -2;
    }
    result = sceGxmShaderPatcherRegisterProgram(patcher, &clear_v_gxp_start, &id);
    if (result < 0) {
        return result;
    }
    attribute.streamIndex = 0;
    attribute.offset = 0;
    attribute.format = SCE_GXM_ATTRIBUTE_FORMAT_F32;
    attribute.componentCount = 2;
    attribute.regIndex = sceGxmProgramParameterGetResourceIndex(position);
    stream.stride = 2 * sizeof(float);
    stream.indexSource = SCE_GXM_INDEX_SOURCE_INDEX_16BIT;
    result = sceGxmShaderPatcherCreateVertexProgram(
        patcher, id, &attribute, 1, &stream, 1, &clear_vertex);
    if (result < 0) {
        clear_vertex = NULL;
    }
    return result;
}

static void init_texture(SceGxmTexture *texture, void *data, unsigned int width, unsigned int height)
{
    sceGxmTextureInitLinear(texture, data, SCE_GXM_TEXTURE_FORMAT_A8B8G8R8, width, height, 0);
    sceGxmTextureSetMinFilter(texture, SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetMagFilter(texture, SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetUAddrMode(texture, SCE_GXM_TEXTURE_ADDR_CLAMP);
    sceGxmTextureSetVAddrMode(texture, SCE_GXM_TEXTURE_ADDR_CLAMP);
}

int nfsu2_bloom_ready(void)
{
    return bloom_target && display_target && bloom_quad && clear_vertex && copy_program
        && bright_program && blur_program && subtract_program && fade_program && add_program
        && composite_program;
}

/* The memory the targets took: 1 CDRAM, 2 main memory, 0 none. */
unsigned int nfsu2_bloom_memory(void)
{
    return bloom_memory_type;
}

/* Made once after vita2d_init and the programs' compile, from the bright
 * pass's and the filter's GXPs, which must stay alive while registered.
 * 0 once everything is made, else the first refusal; the bloom is then not
 * drawn. */
int nfsu2_bloom_create(const void *bright_gxp, const void *blur_gxp)
{
    static const SceGxmBlendInfo subtract = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_REVERSE_SUBTRACT,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    static const SceGxmBlendInfo fade = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .colorDst = SCE_GXM_BLEND_FACTOR_SRC_COLOR,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    static const SceGxmBlendInfo add = {
        .colorMask = SCE_GXM_COLOR_MASK_ALL,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    /* Over the frame, its alpha kept for the front end's masks. */
    static const SceGxmBlendInfo composite = {
        .colorMask = SCE_GXM_COLOR_MASK_R | SCE_GXM_COLOR_MASK_G | SCE_GXM_COLOR_MASK_B,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    const SceGxmProgram *bright = (const SceGxmProgram *)bright_gxp;
    const SceGxmProgram *blur = (const SceGxmProgram *)blur_gxp;
    SceGxmRenderTargetParams params;
    unsigned char *memory;
    int result;

    if (nfsu2_bloom_ready()) {
        return 0;
    }
    if (!bright || !blur) {
        return -1;
    }
    result = sceGxmProgramCheck(bright);
    if (result < 0) {
        return result;
    }
    result = sceGxmProgramCheck(blur);
    if (result < 0) {
        return result;
    }
    taps_param = sceGxmProgramFindParameterByName(blur, "uTaps");
    offset_param = sceGxmProgramFindParameterByName(bright, "uOffset");
    tint_param = sceGxmProgramFindParameterByName(&texture_tint_f_gxp_start, "uTintColor");
    clear_colour_param = sceGxmProgramFindParameterByName(&clear_f_gxp_start, "uClearColor");
    if (!taps_param || !offset_param || !tint_param || !clear_colour_param
        || !_vita2d_textureVertexProgram || !_vita2d_textureWvpParam) {
        return -2;
    }

    /* The four targets in one block, CDRAM first. */
    memory = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_CDRAM_RW, BLOOM_TARGETS * BLOOM_BYTES,
        SCE_GXM_TEXTURE_ALIGNMENT, SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE,
        &bloom_memory_uid);
    bloom_memory_type = 1;
    if (!memory) {
        memory = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE,
            BLOOM_TARGETS * BLOOM_BYTES, SCE_GXM_TEXTURE_ALIGNMENT,
            SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE, &bloom_memory_uid);
        bloom_memory_type = 2;
    }
    if (!memory) {
        bloom_memory_type = 0;
        return -3;
    }
    /* S starts dark; the others are written whole before they are read. */
    memset(memory, 0, BLOOM_TARGETS * BLOOM_BYTES);
    for (unsigned int index = 0; index < BLOOM_TARGETS; ++index) {
        void *data = memory + index * BLOOM_BYTES;
        result = sceGxmColorSurfaceInit(&bloom_surfaces[index], SCE_GXM_COLOR_FORMAT_A8B8G8R8,
            SCE_GXM_COLOR_SURFACE_LINEAR, SCE_GXM_COLOR_SURFACE_SCALE_NONE,
            SCE_GXM_OUTPUT_REGISTER_SIZE_32BIT, BLOOM_WIDTH, BLOOM_HEIGHT, BLOOM_WIDTH, data);
        if (result < 0) {
            return result;
        }
        init_texture(&bloom_textures[index], data, BLOOM_WIDTH, BLOOM_HEIGHT);
    }

    /* The two quads, a strip each, in one small block. */
    memory = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE, 4096, 16,
        SCE_GXM_MEMORY_ATTRIB_READ, &bloom_quad_uid);
    if (!memory) {
        return -4;
    }
    {
        static const vita2d_texture_vertex quad[4] = {
            { -1.0f, 1.0f, 0.5f, 0.0f, 0.0f },
            { 1.0f, 1.0f, 0.5f, 1.0f, 0.0f },
            { -1.0f, -1.0f, 0.5f, 0.0f, 1.0f },
            { 1.0f, -1.0f, 0.5f, 1.0f, 1.0f },
        };
        static const float clear_quad[8] = { -1.0f, 1.0f, 1.0f, 1.0f, -1.0f, -1.0f, 1.0f, -1.0f };
        memcpy(memory, quad, sizeof(quad));
        memcpy(memory + 256, clear_quad, sizeof(clear_quad));
        bloom_quad = (vita2d_texture_vertex *)memory;
        bloom_clear_quad = (float *)(memory + 256);
    }

    memset(&params, 0, sizeof(params));
    params.width = BLOOM_WIDTH;
    params.height = BLOOM_HEIGHT;
    /* C, the bright pass, four filters and S: seven a frame. */
    params.scenesPerFrame = 8;
    params.multisampleMode = SCE_GXM_MULTISAMPLE_NONE;
    params.driverMemBlock = -1;
    result = sceGxmCreateRenderTarget(&params, &bloom_target);
    if (result < 0) {
        bloom_target = NULL;
        return result;
    }
    /* The display's, as vita2d_init makes it but for the world's scene and
     * the one after the bloom. */
    memset(&params, 0, sizeof(params));
    params.width = FRAME_WIDTH;
    params.height = FRAME_HEIGHT;
    params.scenesPerFrame = 2;
    params.multisampleMode = nfsu2_msaa_mode();
    params.driverMemBlock = -1;
    result = sceGxmCreateRenderTarget(&params, &display_target);
    if (result < 0) {
        display_target = NULL;
        return result;
    }

    result = make_clear_vertex();
    if (result < 0) {
        return result;
    }
    result = make_program(&texture_f_gxp_start, &texture_v_gxp_start, NULL,
        SCE_GXM_MULTISAMPLE_NONE, &copy_program);
    if (result < 0) {
        return result;
    }
    result = make_program(bright, &texture_v_gxp_start, NULL, SCE_GXM_MULTISAMPLE_NONE,
        &bright_program);
    if (result < 0) {
        return result;
    }
    result = make_program(blur, &texture_v_gxp_start, NULL, SCE_GXM_MULTISAMPLE_NONE,
        &blur_program);
    if (result < 0) {
        return result;
    }
    result = make_program(&texture_tint_f_gxp_start, &texture_v_gxp_start, &subtract,
        SCE_GXM_MULTISAMPLE_NONE, &subtract_program);
    if (result < 0) {
        return result;
    }
    result = make_program(&clear_f_gxp_start, &clear_v_gxp_start, &fade,
        SCE_GXM_MULTISAMPLE_NONE, &fade_program);
    if (result < 0) {
        return result;
    }
    result = make_program(&texture_tint_f_gxp_start, &texture_v_gxp_start, &add,
        SCE_GXM_MULTISAMPLE_NONE, &add_program);
    if (result < 0) {
        return result;
    }
    return make_program(&texture_f_gxp_start, &texture_v_gxp_start, &composite,
        nfsu2_msaa_mode(), &composite_program);
}

/* The state every quad here is drawn under: no depth, both faces filled. */
static void quad_state(void)
{
    sceGxmSetFrontDepthFunc(_vita2d_context, SCE_GXM_DEPTH_FUNC_ALWAYS);
    sceGxmSetBackDepthFunc(_vita2d_context, SCE_GXM_DEPTH_FUNC_ALWAYS);
    sceGxmSetFrontDepthWriteEnable(_vita2d_context, SCE_GXM_DEPTH_WRITE_DISABLED);
    sceGxmSetBackDepthWriteEnable(_vita2d_context, SCE_GXM_DEPTH_WRITE_DISABLED);
    sceGxmSetFrontPolygonMode(_vita2d_context, SCE_GXM_POLYGON_MODE_TRIANGLE_FILL);
    sceGxmSetBackPolygonMode(_vita2d_context, SCE_GXM_POLYGON_MODE_TRIANGLE_FILL);
}

/* A quad over the whole target through vita2d's texture vertex program. */
static int draw(
    const SceGxmFragmentProgram *fragment,
    const SceGxmTexture *texture,
    const float *tint,
    const float *taps)
{
    void *uniforms = NULL;
    int result;

    sceGxmSetVertexProgram(_vita2d_context, _vita2d_textureVertexProgram);
    sceGxmSetFragmentProgram(_vita2d_context, fragment);
    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &uniforms);
    if (result < 0 || !uniforms) {
        return result < 0 ? result : -1;
    }
    sceGxmSetUniformDataF(uniforms, _vita2d_textureWvpParam, 0, 16, identity);
    if (tint || taps) {
        uniforms = NULL;
        result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &uniforms);
        if (result < 0 || !uniforms) {
            return result < 0 ? result : -1;
        }
        if (tint) {
            sceGxmSetUniformDataF(uniforms, tint_param, 0, 4, tint);
        }
        if (taps) {
            sceGxmSetUniformDataF(uniforms, taps_param, 0, 16, taps);
        }
    }
    sceGxmSetFragmentTexture(_vita2d_context, 0, texture);
    sceGxmSetVertexStream(_vita2d_context, 0, bloom_quad);
    return sceGxmDraw(_vita2d_context, SCE_GXM_PRIMITIVE_TRIANGLE_STRIP,
        SCE_GXM_INDEX_FORMAT_U16, vita2d_get_linear_indices(), 4);
}

/* The bright pass of `texture` at the offset `offset`. */
static int draw_bright(const SceGxmTexture *texture, float offset)
{
    const float uniform_offset[4] = { offset, 0.0f, 0.0f, 0.0f };
    void *uniforms = NULL;
    int result;

    sceGxmSetVertexProgram(_vita2d_context, _vita2d_textureVertexProgram);
    sceGxmSetFragmentProgram(_vita2d_context, bright_program);
    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &uniforms);
    if (result < 0 || !uniforms) {
        return result < 0 ? result : -1;
    }
    sceGxmSetUniformDataF(uniforms, _vita2d_textureWvpParam, 0, 16, identity);
    uniforms = NULL;
    result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &uniforms);
    if (result < 0 || !uniforms) {
        return result < 0 ? result : -1;
    }
    sceGxmSetUniformDataF(uniforms, offset_param, 0, 4, uniform_offset);
    sceGxmSetFragmentTexture(_vita2d_context, 0, texture);
    sceGxmSetVertexStream(_vita2d_context, 0, bloom_quad);
    return sceGxmDraw(_vita2d_context, SCE_GXM_PRIMITIVE_TRIANGLE_STRIP,
        SCE_GXM_INDEX_FORMAT_U16, vita2d_get_linear_indices(), 4);
}

/* S x `colour`, channel by channel (0x5CBB00's ZERO, BLENDFACTOR). */
static int draw_fade(const float *colour)
{
    void *uniforms = NULL;
    int result;

    sceGxmSetVertexProgram(_vita2d_context, clear_vertex);
    sceGxmSetFragmentProgram(_vita2d_context, fade_program);
    result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &uniforms);
    if (result < 0 || !uniforms) {
        return result < 0 ? result : -1;
    }
    sceGxmSetUniformDataF(uniforms, clear_colour_param, 0, 4, colour);
    sceGxmSetVertexStream(_vita2d_context, 0, bloom_clear_quad);
    return sceGxmDraw(_vita2d_context, SCE_GXM_PRIMITIVE_TRIANGLE_STRIP,
        SCE_GXM_INDEX_FORMAT_U16, vita2d_get_linear_indices(), 4);
}

/* The staged coronas into S, S faded: their codes read out of the display
 * surface's own alpha, point sampled (shaders/trail_f.cg). */
static int draw_trails(void)
{
    SceGxmTexture codes;

    init_texture(&codes, display_data, FRAME_WIDTH, FRAME_HEIGHT);
    sceGxmTextureSetMinFilter(&codes, SCE_GXM_TEXTURE_FILTER_POINT);
    sceGxmTextureSetMagFilter(&codes, SCE_GXM_TEXTURE_FILTER_POINT);
    return nfsu2_trails_draw(&codes);
}

static int begin(unsigned int target)
{
    int result = sceGxmBeginScene(_vita2d_context, 0, bloom_target, NULL, NULL, NULL,
        &bloom_surfaces[target], NULL);
    if (result >= 0) {
        sceGxmSetRegionClip(_vita2d_context, SCE_GXM_REGION_CLIP_NONE, 0, 0, 0, 0);
        quad_state();
    }
    return result;
}

#define KEEP(call)                                                                                \
    do {                                                                                          \
        int kept_ = (call);                                                                       \
        if (kept_ < 0 && first == 0) {                                                            \
            first = kept_;                                                                        \
        }                                                                                         \
    } while (0)

/* Item 62, REPORT-gpu A5b: the chain in five scenes instead of seven, the
 * kernel the original's. The bright pass reads the display's surface
 * bilinear at the half size, each texel the mean of four as the copy into C
 * was, so C's scene goes; the last filter down B, the subtraction of the
 * frame at the cutoff and the strength are one program
 * (shaders/bloom_final_f.cg) drawn into S after its fade, so A's last scene
 * goes. What differs from the seven is 8-bit rounding: C's and the fourth
 * filter's targets are not stored between. Made once from the compiled GXP,
 * which must stay alive while registered; NULL when absent or refused, and
 * the seven are drawn. */
static SceGxmFragmentProgram *final_program = NULL;
static const SceGxmProgramParameter *final_taps_param = NULL;
static const SceGxmProgramParameter *final_mix_param = NULL;

int nfsu2_bloom_create_final(const void *final_gxp)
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
    const SceGxmProgram *final = (const SceGxmProgram *)final_gxp;
    int result;

    if (final_program) {
        return 0;
    }
    if (!final || !nfsu2_bloom_ready()) {
        return -1;
    }
    result = sceGxmProgramCheck(final);
    if (result < 0) {
        return result;
    }
    final_taps_param = sceGxmProgramFindParameterByName(final, "uTaps");
    final_mix_param = sceGxmProgramFindParameterByName(final, "uMix");
    if (!final_taps_param || !final_mix_param) {
        return -2;
    }
    return make_program(final, &texture_v_gxp_start, &add, SCE_GXM_MULTISAMPLE_NONE,
        &final_program);
}

int nfsu2_bloom_five_ready(void)
{
    return final_program != NULL;
}

/* The last filter down B less the frame at the cutoff, at the strength,
 * added into S: B on unit 0, the frame on unit 1. */
static int draw_final(const float *taps, const float *mix)
{
    void *uniforms = NULL;
    int result;

    sceGxmSetVertexProgram(_vita2d_context, _vita2d_textureVertexProgram);
    sceGxmSetFragmentProgram(_vita2d_context, final_program);
    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &uniforms);
    if (result < 0 || !uniforms) {
        return result < 0 ? result : -1;
    }
    sceGxmSetUniformDataF(uniforms, _vita2d_textureWvpParam, 0, 16, identity);
    uniforms = NULL;
    result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &uniforms);
    if (result < 0 || !uniforms) {
        return result < 0 ? result : -1;
    }
    sceGxmSetUniformDataF(uniforms, final_taps_param, 0, 16, taps);
    sceGxmSetUniformDataF(uniforms, final_mix_param, 0, 4, mix);
    sceGxmSetFragmentTexture(_vita2d_context, 0, &bloom_textures[BLOOM_B]);
    sceGxmSetFragmentTexture(_vita2d_context, 1, &frame_texture);
    sceGxmSetVertexStream(_vita2d_context, 0, bloom_quad);
    return sceGxmDraw(_vita2d_context, SCE_GXM_PRIMITIVE_TRIANGLE_STRIP,
        SCE_GXM_INDEX_FORMAT_U16, vita2d_get_linear_indices(), 4);
}

/* The chain in five scenes (above). */
static int run_five(const float *params, const float *fade)
{
    const float mix[4] = { params[0], params[1], params[2], params[3] };
    int first = 0;
    int result;

    /* A: the bright pass of the frame at half size. */
    result = begin(BLOOM_A);
    if (result < 0) {
        return result;
    }
    KEEP(draw_bright(&frame_texture, params[7]));
    KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));

    for (int pass = 0; pass < BLOOM_PASSES; ++pass) {
        result = begin(BLOOM_B);
        if (result < 0) {
            return result;
        }
        KEEP(draw(blur_program, &bloom_textures[BLOOM_A], NULL, across));
        KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
        if (pass == BLOOM_PASSES - 1) {
            /* The last pass down is drawn into S below. */
            break;
        }
        result = begin(BLOOM_A);
        if (result < 0) {
            return result;
        }
        KEEP(draw(blur_program, &bloom_textures[BLOOM_B], NULL, down));
        KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
    }

    /* S x fade + sat(down(B) - C x subtract) x strength. */
    result = begin(BLOOM_S);
    if (result < 0) {
        return result;
    }
    KEEP(draw_fade(fade));
    if (nfsu2_trails_staged()) {
        KEEP(draw_trails());
    }
    KEEP(draw_final(down, mix));
    KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
    return first;
}

/* Whether the chain is drawn in five scenes this frame. */
int nfsu2_bloom_five_active(void)
{
    return final_program != NULL;
}

/* The chain over the frame the world's scene left in the display surface,
 * outside any scene: `params` is src/bloom.rs's Params, the subtraction, the
 * strength's red, green and blue, the fade's, and the bright pass's offset.
 * 0, or the first refusal; every scene begun is ended either way. */
int nfsu2_bloom_run(const float *params)
{
    const float subtract[4] = { params[0], params[0], params[0], params[0] };
    const float strength[4] = { params[1], params[2], params[3], params[1] };
    const float fade[4] = { params[4], params[5], params[6], 1.0f };
    int first = 0;
    int result;

    if (!nfsu2_bloom_ready() || !display_data) {
        return -1;
    }
    init_texture(&frame_texture,
        contrast_graded ? contrast_graded : (dof_frame ? dof_frame : display_data), FRAME_WIDTH,
        FRAME_HEIGHT);
    if (nfsu2_bloom_five_active()) {
        return run_five(params, fade);
    }

    /* C: the frame at half size, each texel the mean of four. */
    result = begin(BLOOM_C);
    if (result < 0) {
        return result;
    }
    KEEP(draw(copy_program, &frame_texture, NULL, NULL));
    KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));

    /* A: the bright pass. */
    result = begin(BLOOM_A);
    if (result < 0) {
        return result;
    }
    KEEP(draw_bright(&bloom_textures[BLOOM_C], params[7]));
    KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));

    for (int pass = 0; pass < BLOOM_PASSES; ++pass) {
        result = begin(BLOOM_B);
        if (result < 0) {
            return result;
        }
        KEEP(draw(blur_program, &bloom_textures[BLOOM_A], NULL, across));
        KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
        result = begin(BLOOM_A);
        if (result < 0) {
            return result;
        }
        KEEP(draw(blur_program, &bloom_textures[BLOOM_B], NULL, down));
        if (pass == BLOOM_PASSES - 1) {
            /* A - C x subtract. */
            KEEP(draw(subtract_program, &bloom_textures[BLOOM_C], subtract, NULL));
        }
        KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
    }

    /* S x fade + A x strength. */
    result = begin(BLOOM_S);
    if (result < 0) {
        return result;
    }
    KEEP(draw_fade(fade));
    if (nfsu2_trails_staged()) {
        KEEP(draw_trails());
    }
    KEEP(draw(add_program, &bloom_textures[BLOOM_A], strength, NULL));
    KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
    return first;
}

/* Light Trails without Over Bright (item 215): S faded and the staged
 * coronas drawn into it, one scene, outside any other; `params` as
 * nfsu2_bloom_run's, of which it takes the fade. S is then added over the
 * frame as the glow is (nfsu2_bloom_composite). */
int nfsu2_trails_run(const float *params)
{
    const float fade[4] = { params[4], params[5], params[6], 1.0f };
    int first = 0;
    int result;

    if (!nfsu2_bloom_ready() || !display_data) {
        return -1;
    }
    result = begin(BLOOM_S);
    if (result < 0) {
        return result;
    }
    KEEP(draw_fade(fade));
    if (nfsu2_trails_staged()) {
        KEEP(draw_trails());
    }
    KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
    return first;
}

/* S over the frame, in the display's scene after the coronas, at ONE/ONE
 * with the frame's alpha kept. Leaves depth tests off. */
int nfsu2_bloom_composite(void)
{
    if (!nfsu2_bloom_ready()) {
        return -1;
    }
    quad_state();
    return draw(composite_program, &bloom_textures[BLOOM_S], NULL, NULL);
}

/* Motion Blur (N60's layer 1, 0x5CC460; src/screen_fx.rs): two targets the
 * frame's size, made the first time it is wanted, CDRAM first. The frame the
 * world's scene left is filtered into M1 by four stretched copies
 * (shaders/motion_blur_f.cg, 0x5C5C00), M1 into M0 by four times the
 * stretch, and M0 drawn over the frame in the display's next scene at the
 * amount (shaders/motion_mix_f.cg, 0x5C6BE0). The original's buffers are the
 * frame's size too (0x86EB0C, 0x86EB10). It needs Over Bright's quad,
 * display target and scene break. */
#define MOTION_BYTES (FRAME_WIDTH * FRAME_HEIGHT * 4u)

static SceGxmColorSurface motion_surfaces[2];
static SceGxmTexture motion_textures[2];
static SceUID motion_memory_uid = -1;
static unsigned int motion_memory_type = 0;
static SceGxmFragmentProgram *motion_program = NULL;
static SceGxmFragmentProgram *motion_mix_program = NULL;
static const SceGxmProgramParameter *motion_taps_param = NULL;
static const SceGxmProgramParameter *motion_mix_param = NULL;
static int motion_refused = 0;

int nfsu2_motion_ready(void)
{
    return motion_target && motion_program && motion_mix_program;
}

/* The memory its targets took: 1 CDRAM, 2 main memory, 0 none. */
unsigned int nfsu2_motion_memory(void)
{
    return motion_memory_type;
}

/* Made once, after Over Bright's, from the two GXPs, which must stay alive
 * while registered: 0 once made, else the first refusal, kept and returned
 * again rather than tried every frame. */
int nfsu2_motion_create(const void *blur_gxp, const void *mix_gxp)
{
    static const SceGxmBlendInfo mix = {
        .colorMask = SCE_GXM_COLOR_MASK_R | SCE_GXM_COLOR_MASK_G | SCE_GXM_COLOR_MASK_B,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    const SceGxmProgram *blur = (const SceGxmProgram *)blur_gxp;
    const SceGxmProgram *mixer = (const SceGxmProgram *)mix_gxp;
    SceGxmRenderTargetParams params;
    unsigned char *memory;
    int result;

    if (nfsu2_motion_ready()) {
        return 0;
    }
    if (motion_refused) {
        return motion_refused;
    }
    if (!blur || !mixer || !nfsu2_bloom_ready()) {
        return -1;
    }
    result = sceGxmProgramCheck(blur);
    if (result >= 0) {
        result = sceGxmProgramCheck(mixer);
    }
    if (result < 0) {
        motion_refused = result;
        return result;
    }
    motion_taps_param = sceGxmProgramFindParameterByName(blur, "uTaps");
    motion_mix_param = sceGxmProgramFindParameterByName(mixer, "uMix");
    if (!motion_taps_param || !motion_mix_param) {
        motion_refused = -2;
        return -2;
    }
    memory = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_CDRAM_RW, 2u * MOTION_BYTES,
        SCE_GXM_TEXTURE_ALIGNMENT, SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE,
        &motion_memory_uid);
    motion_memory_type = 1;
    if (!memory) {
        memory = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE, 2u * MOTION_BYTES,
            SCE_GXM_TEXTURE_ALIGNMENT, SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE,
            &motion_memory_uid);
        motion_memory_type = 2;
    }
    if (!memory) {
        motion_memory_type = 0;
        motion_refused = -3;
        return -3;
    }
    for (unsigned int index = 0; index < 2; ++index) {
        void *data = memory + index * MOTION_BYTES;
        result = sceGxmColorSurfaceInit(&motion_surfaces[index], SCE_GXM_COLOR_FORMAT_A8B8G8R8,
            SCE_GXM_COLOR_SURFACE_LINEAR, SCE_GXM_COLOR_SURFACE_SCALE_NONE,
            SCE_GXM_OUTPUT_REGISTER_SIZE_32BIT, FRAME_WIDTH, FRAME_HEIGHT, FRAME_WIDTH, data);
        if (result < 0) {
            motion_refused = result;
            return result;
        }
        init_texture(&motion_textures[index], data, FRAME_WIDTH, FRAME_HEIGHT);
    }
    memset(&params, 0, sizeof(params));
    params.width = FRAME_WIDTH;
    params.height = FRAME_HEIGHT;
    params.scenesPerFrame = 2;
    params.multisampleMode = SCE_GXM_MULTISAMPLE_NONE;
    params.driverMemBlock = -1;
    result = sceGxmCreateRenderTarget(&params, &motion_target);
    if (result < 0) {
        motion_target = NULL;
        motion_refused = result;
        return result;
    }
    result = make_program(blur, &texture_v_gxp_start, NULL, SCE_GXM_MULTISAMPLE_NONE,
        &motion_program);
    if (result >= 0) {
        result = make_program(mixer, &texture_v_gxp_start, &mix, nfsu2_msaa_mode(),
            &motion_mix_program);
    }
    if (result < 0) {
        motion_refused = result;
    }
    return result;
}

/* One quad through `fragment` reading `texture`, its fragment uniform
 * `param` set from `count` floats of `data`. */
static int draw_motion(
    const SceGxmFragmentProgram *fragment,
    const SceGxmTexture *texture,
    const SceGxmProgramParameter *param,
    const float *data,
    unsigned int count)
{
    void *uniforms = NULL;
    int result;

    sceGxmSetVertexProgram(_vita2d_context, _vita2d_textureVertexProgram);
    sceGxmSetFragmentProgram(_vita2d_context, fragment);
    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &uniforms);
    if (result < 0 || !uniforms) {
        return result < 0 ? result : -1;
    }
    sceGxmSetUniformDataF(uniforms, _vita2d_textureWvpParam, 0, 16, identity);
    uniforms = NULL;
    result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &uniforms);
    if (result < 0 || !uniforms) {
        return result < 0 ? result : -1;
    }
    sceGxmSetUniformDataF(uniforms, param, 0, count, data);
    sceGxmSetFragmentTexture(_vita2d_context, 0, texture);
    sceGxmSetVertexStream(_vita2d_context, 0, bloom_quad);
    return sceGxmDraw(_vita2d_context, SCE_GXM_PRIMITIVE_TRIANGLE_STRIP,
        SCE_GXM_INDEX_FORMAT_U16, vita2d_get_linear_indices(), 4);
}

static int begin_motion(unsigned int target)
{
    int result = sceGxmBeginScene(_vita2d_context, 0, motion_target, NULL, NULL, NULL,
        &motion_surfaces[target], NULL);
    if (result >= 0) {
        sceGxmSetRegionClip(_vita2d_context, SCE_GXM_REGION_CLIP_NONE, 0, 0, 0, 0);
        quad_state();
    }
    return result;
}

/* The two filters over the frame the world's scene left in the display
 * surface, outside any scene: `taps_first` and `taps_second` the four taps'
 * stretch, (su, sv, ou, ov) each (src/screen_fx.rs taps()). 0, or the first
 * refusal; every scene begun is ended either way. */
int nfsu2_motion_run(const float *taps_first, const float *taps_second)
{
    SceGxmTexture frame;
    int first = 0;
    int result;

    if (!nfsu2_motion_ready() || !display_data) {
        return -1;
    }
    init_texture(&frame,
        contrast_graded ? contrast_graded : (dof_frame ? dof_frame : display_data), FRAME_WIDTH,
        FRAME_HEIGHT);
    result = begin_motion(1);
    if (result < 0) {
        return result;
    }
    KEEP(draw_motion(motion_program, &frame, motion_taps_param, taps_first, 16));
    KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
    result = begin_motion(0);
    if (result < 0) {
        return result;
    }
    KEEP(draw_motion(motion_program, &motion_textures[1], motion_taps_param, taps_second, 16));
    KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
    return first;
}

/* M0 over the frame at `amount`, in the display's scene after the break,
 * the frame's alpha kept. Leaves depth tests off. */
int nfsu2_motion_composite(float amount)
{
    const float mix[4] = { amount, 0.0f, 0.0f, 0.0f };
    if (!nfsu2_motion_ready()) {
        return -1;
    }
    quad_state();
    return draw_motion(motion_mix_program, &motion_textures[0], motion_mix_param, mix, 4);
}

/* Enhanced Contrast (0x870D00, the screen effects' layer 3; N60's
 * SCREENFILTER, src/screen_contrast.rs): one target the frame's size, made
 * the first time it is wanted, CDRAM first, and three sets of the two lookup
 * textures, each set written whole by the CPU and taken in turn so a set the
 * GPU may still be reading is never written. In the break the frame is drawn
 * into G through the filter (shaders/contrast_f.cg, the original's three
 * passes in one); Over Bright and Motion Blur then read G, and G is drawn over
 * the frame first in the display's next scene (motion_mix_f.cg at 1, the
 * frame's alpha kept). The original's targets are the frame's size too. */
#define CONTRAST_SETS 3u
#define CONTRAST_GAIN_WORDS 1024u
#define CONTRAST_RAMP_WORDS 256u
#define CONTRAST_SET_WORDS (CONTRAST_GAIN_WORDS + CONTRAST_RAMP_WORDS)

static SceGxmColorSurface contrast_surface;
static SceGxmTexture contrast_texture;
static void *contrast_data = NULL;
static SceUID contrast_memory_uid = -1;
static unsigned int contrast_memory_type = 0;
static SceUID contrast_lut_uid = -1;
static unsigned int *contrast_luts = NULL;
static SceGxmTexture contrast_gain[CONTRAST_SETS];
static SceGxmTexture contrast_ramp[CONTRAST_SETS];
static int contrast_set = -1;
static SceGxmFragmentProgram *contrast_program = NULL;
static SceGxmFragmentProgram *contrast_mix_program = NULL;
static const SceGxmProgramParameter *contrast_tint_param = NULL;
static const SceGxmProgramParameter *contrast_scale_param = NULL;
static const SceGxmProgramParameter *contrast_mix_param = NULL;
static int contrast_refused = 0;

int nfsu2_contrast_ready(void)
{
    return contrast_target && contrast_program && contrast_mix_program;
}

/* The memory its target took: 1 CDRAM, 2 main memory, 0 none. */
unsigned int nfsu2_contrast_memory(void)
{
    return contrast_memory_type;
}

static void init_lookup(SceGxmTexture *texture, void *data, unsigned int width, unsigned int height)
{
    sceGxmTextureInitLinear(texture, data, SCE_GXM_TEXTURE_FORMAT_A8R8G8B8, width, height, 0);
    sceGxmTextureSetMinFilter(texture, SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetMagFilter(texture, SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetUAddrMode(texture, SCE_GXM_TEXTURE_ADDR_CLAMP);
    sceGxmTextureSetVAddrMode(texture, SCE_GXM_TEXTURE_ADDR_CLAMP);
}

/* Made once, after Over Bright's, from the filter's and the mix's GXPs,
 * which must stay alive while registered: 0 once made, else the first
 * refusal, kept and returned again rather than tried every frame. */
int nfsu2_contrast_create(const void *filter_gxp, const void *mix_gxp)
{
    static const SceGxmBlendInfo mix = {
        .colorMask = SCE_GXM_COLOR_MASK_R | SCE_GXM_COLOR_MASK_G | SCE_GXM_COLOR_MASK_B,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    const SceGxmProgram *filter = (const SceGxmProgram *)filter_gxp;
    const SceGxmProgram *mixer = (const SceGxmProgram *)mix_gxp;
    SceGxmRenderTargetParams params;
    int result;

    if (nfsu2_contrast_ready()) {
        return 0;
    }
    if (contrast_refused) {
        return contrast_refused;
    }
    if (!filter || !mixer || !nfsu2_bloom_ready()) {
        return -1;
    }
    result = sceGxmProgramCheck(filter);
    if (result >= 0) {
        result = sceGxmProgramCheck(mixer);
    }
    if (result < 0) {
        contrast_refused = result;
        return result;
    }
    contrast_tint_param = sceGxmProgramFindParameterByName(filter, "uTint");
    contrast_scale_param = sceGxmProgramFindParameterByName(filter, "uScale");
    contrast_mix_param = sceGxmProgramFindParameterByName(mixer, "uMix");
    if (!contrast_tint_param || !contrast_scale_param || !contrast_mix_param) {
        contrast_refused = -2;
        return -2;
    }
    contrast_data = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_CDRAM_RW, MOTION_BYTES,
        SCE_GXM_TEXTURE_ALIGNMENT, SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE,
        &contrast_memory_uid);
    contrast_memory_type = 1;
    if (!contrast_data) {
        contrast_data = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE, MOTION_BYTES,
            SCE_GXM_TEXTURE_ALIGNMENT, SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE,
            &contrast_memory_uid);
        contrast_memory_type = 2;
    }
    if (!contrast_data) {
        contrast_memory_type = 0;
        contrast_refused = -3;
        return -3;
    }
    contrast_luts = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE,
        CONTRAST_SETS * CONTRAST_SET_WORDS * 4u, SCE_GXM_TEXTURE_ALIGNMENT,
        SCE_GXM_MEMORY_ATTRIB_READ, &contrast_lut_uid);
    if (!contrast_luts) {
        contrast_refused = -4;
        return -4;
    }
    for (unsigned int set = 0; set < CONTRAST_SETS; ++set) {
        unsigned int *words = contrast_luts + set * CONTRAST_SET_WORDS;
        init_lookup(&contrast_gain[set], words, 32, 32);
        init_lookup(&contrast_ramp[set], words + CONTRAST_GAIN_WORDS, 256, 1);
    }
    result = sceGxmColorSurfaceInit(&contrast_surface, SCE_GXM_COLOR_FORMAT_A8B8G8R8,
        SCE_GXM_COLOR_SURFACE_LINEAR, SCE_GXM_COLOR_SURFACE_SCALE_NONE,
        SCE_GXM_OUTPUT_REGISTER_SIZE_32BIT, FRAME_WIDTH, FRAME_HEIGHT, FRAME_WIDTH, contrast_data);
    if (result < 0) {
        contrast_refused = result;
        return result;
    }
    init_texture(&contrast_texture, contrast_data, FRAME_WIDTH, FRAME_HEIGHT);
    memset(&params, 0, sizeof(params));
    params.width = FRAME_WIDTH;
    params.height = FRAME_HEIGHT;
    params.scenesPerFrame = 1;
    params.multisampleMode = SCE_GXM_MULTISAMPLE_NONE;
    params.driverMemBlock = -1;
    result = sceGxmCreateRenderTarget(&params, &contrast_target);
    if (result < 0) {
        contrast_target = NULL;
        contrast_refused = result;
        return result;
    }
    result = make_program(filter, &texture_v_gxp_start, NULL, SCE_GXM_MULTISAMPLE_NONE,
        &contrast_program);
    if (result >= 0) {
        result = make_program(mixer, &texture_v_gxp_start, &mix, nfsu2_msaa_mode(),
            &contrast_mix_program);
    }
    if (result < 0) {
        contrast_refused = result;
    }
    return result;
}

/* The lookup textures src/screen_contrast.rs lut() made (0xAARRGGBB words,
 * the gain map's 1024 row by row, the ramp's 256), into the next set. */
int nfsu2_contrast_luts(const unsigned int *gain, const unsigned int *ramp)
{
    unsigned int next;
    unsigned int *words;

    if (!contrast_luts || !gain || !ramp) {
        return -1;
    }
    next = contrast_set < 0 ? 0u : ((unsigned int)contrast_set + 1u) % CONTRAST_SETS;
    words = contrast_luts + next * CONTRAST_SET_WORDS;
    memcpy(words, gain, CONTRAST_GAIN_WORDS * 4u);
    memcpy(words + CONTRAST_GAIN_WORDS, ramp, CONTRAST_RAMP_WORDS * 4u);
    contrast_set = (int)next;
    return 0;
}

/* The frame through the filter into G, outside any scene: `tint` the
 * TintColor, `scale` the SaturationScale. 0, or the first refusal. While it
 * succeeded, Over Bright and Motion Blur read G until the composite. */
int nfsu2_contrast_run(const float *tint, float scale)
{
    const float scales[4] = { scale, 0.0f, 0.0f, 0.0f };
    SceGxmTexture frame;
    void *uniforms = NULL;
    int first = 0;
    int result;

    contrast_graded = NULL;
    if (!nfsu2_contrast_ready() || !display_data || contrast_set < 0) {
        return -1;
    }
    init_texture(&frame, dof_frame ? dof_frame : display_data, FRAME_WIDTH, FRAME_HEIGHT);
    result = sceGxmBeginScene(_vita2d_context, 0, contrast_target, NULL, NULL, NULL,
        &contrast_surface, NULL);
    if (result < 0) {
        return result;
    }
    sceGxmSetRegionClip(_vita2d_context, SCE_GXM_REGION_CLIP_NONE, 0, 0, 0, 0);
    quad_state();
    sceGxmSetVertexProgram(_vita2d_context, _vita2d_textureVertexProgram);
    sceGxmSetFragmentProgram(_vita2d_context, contrast_program);
    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &uniforms);
    if (result >= 0 && uniforms) {
        sceGxmSetUniformDataF(uniforms, _vita2d_textureWvpParam, 0, 16, identity);
        uniforms = NULL;
        result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &uniforms);
    }
    if (result >= 0 && uniforms) {
        sceGxmSetUniformDataF(uniforms, contrast_tint_param, 0, 4, tint);
        sceGxmSetUniformDataF(uniforms, contrast_scale_param, 0, 4, scales);
        sceGxmSetFragmentTexture(_vita2d_context, 0, &frame);
        sceGxmSetFragmentTexture(_vita2d_context, 1, &contrast_gain[contrast_set]);
        sceGxmSetFragmentTexture(_vita2d_context, 2, &contrast_ramp[contrast_set]);
        sceGxmSetVertexStream(_vita2d_context, 0, bloom_quad);
        KEEP(sceGxmDraw(_vita2d_context, SCE_GXM_PRIMITIVE_TRIANGLE_STRIP,
            SCE_GXM_INDEX_FORMAT_U16, vita2d_get_linear_indices(), 4));
    } else {
        first = result < 0 ? result : -1;
    }
    KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
    if (first == 0) {
        contrast_graded = contrast_data;
    }
    return first;
}

/* G over the frame, first in the display's scene after the break, the
 * frame's alpha kept. Ends the graded frame's reading. Leaves depth tests
 * off. */
int nfsu2_contrast_composite(void)
{
    const float mix[4] = { 1.0f, 0.0f, 0.0f, 0.0f };
    if (!contrast_graded) {
        return -1;
    }
    contrast_graded = NULL;
    quad_state();
    return draw_motion(contrast_mix_program, &contrast_texture, contrast_mix_param, mix, 4);
}

/* Depth of Field (N86, src/depth_of_field.rs; 0x5CC8B0, 0x5CC9A0,
 * 0x5CCCD0): one target the frame's size, made the first time it is wanted,
 * CDRAM first. In the break the frame, its alpha the depth the second pass
 * left (nfsu2_draw_depth_alpha), is taken at half size into Over Bright's C,
 * filtered across into B and down into C twice as the shared blur is, and
 * drawn with C into F through the composite (shaders/dof_f.cg, PS2.0's);
 * Enhanced Contrast, Motion Blur and Over Bright then read F, and F is drawn
 * over the frame in the display's next scene unless the contrast's graded
 * copy is. Over Bright's targets are free again once F is made. */
#define DOF_BYTES (FRAME_WIDTH * FRAME_HEIGHT * 4u)

static SceGxmColorSurface dof_surface;
static SceGxmTexture dof_texture;
static void *dof_data = NULL;
static SceUID dof_memory_uid = -1;
static unsigned int dof_memory_type = 0;
static SceGxmFragmentProgram *dof_program = NULL;
static SceGxmFragmentProgram *dof_copy_program = NULL;
static const SceGxmProgramParameter *dof_param = NULL;
static int dof_refused = 0;

int nfsu2_dof_ready(void)
{
    return dof_target && dof_program && dof_copy_program;
}

/* The memory its target took: 1 CDRAM, 2 main memory, 0 none. */
unsigned int nfsu2_dof_memory(void)
{
    return dof_memory_type;
}

/* Made once, after Over Bright's, from the composite's GXP, which must stay
 * alive while registered: 0 once made, else the first refusal, kept. */
int nfsu2_dof_create(const void *dof_gxp)
{
    static const SceGxmBlendInfo rgb = {
        .colorMask = SCE_GXM_COLOR_MASK_R | SCE_GXM_COLOR_MASK_G | SCE_GXM_COLOR_MASK_B,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_ONE,
        .colorDst = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    const SceGxmProgram *program = (const SceGxmProgram *)dof_gxp;
    SceGxmRenderTargetParams params;
    int result;

    if (nfsu2_dof_ready()) {
        return 0;
    }
    if (dof_refused) {
        return dof_refused;
    }
    if (!program || !nfsu2_bloom_ready()) {
        return -1;
    }
    result = sceGxmProgramCheck(program);
    if (result < 0) {
        dof_refused = result;
        return result;
    }
    dof_param = sceGxmProgramFindParameterByName(program, "uDof");
    if (!dof_param) {
        dof_refused = -2;
        return -2;
    }
    dof_data = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_CDRAM_RW, DOF_BYTES,
        SCE_GXM_TEXTURE_ALIGNMENT, SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE,
        &dof_memory_uid);
    dof_memory_type = 1;
    if (!dof_data) {
        dof_data = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE, DOF_BYTES,
            SCE_GXM_TEXTURE_ALIGNMENT, SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE,
            &dof_memory_uid);
        dof_memory_type = 2;
    }
    if (!dof_data) {
        dof_memory_type = 0;
        dof_refused = -3;
        return -3;
    }
    result = sceGxmColorSurfaceInit(&dof_surface, SCE_GXM_COLOR_FORMAT_A8B8G8R8,
        SCE_GXM_COLOR_SURFACE_LINEAR, SCE_GXM_COLOR_SURFACE_SCALE_NONE,
        SCE_GXM_OUTPUT_REGISTER_SIZE_32BIT, FRAME_WIDTH, FRAME_HEIGHT, FRAME_WIDTH, dof_data);
    if (result < 0) {
        dof_refused = result;
        return result;
    }
    init_texture(&dof_texture, dof_data, FRAME_WIDTH, FRAME_HEIGHT);
    memset(&params, 0, sizeof(params));
    params.width = FRAME_WIDTH;
    params.height = FRAME_HEIGHT;
    params.scenesPerFrame = 1;
    params.multisampleMode = SCE_GXM_MULTISAMPLE_NONE;
    params.driverMemBlock = -1;
    result = sceGxmCreateRenderTarget(&params, &dof_target);
    if (result < 0) {
        dof_target = NULL;
        dof_refused = result;
        return result;
    }
    result = make_program(program, &texture_v_gxp_start, NULL, SCE_GXM_MULTISAMPLE_NONE,
        &dof_program);
    if (result >= 0) {
        result = make_program(&texture_f_gxp_start, &texture_v_gxp_start, &rgb,
            nfsu2_msaa_mode(), &dof_copy_program);
    }
    if (result < 0) {
        dof_refused = result;
    }
    return result;
}

/* The blur and the composite over the frame the world's scene left in the
 * display surface, outside any scene, at `params` (DofFalloff, DofOffset1,
 * DofOffset2, 0). 0, or the first refusal; every scene begun is ended. */
int nfsu2_dof_run(const float *params)
{
    SceGxmTexture frame;
    void *uniforms = NULL;
    int first = 0;
    int result;

    dof_frame = NULL;
    if (!nfsu2_dof_ready() || !nfsu2_bloom_ready() || !display_data || !params) {
        return -1;
    }
    init_texture(&frame, display_data, FRAME_WIDTH, FRAME_HEIGHT);
    /* C: the frame at half size, each texel the mean of four. */
    result = begin(BLOOM_C);
    if (result < 0) {
        return result;
    }
    KEEP(draw(copy_program, &frame, NULL, NULL));
    KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
    /* The shared blur: across into B, down into C, 0x7FF110's times. */
    for (int pass = 0; pass < BLOOM_PASSES; ++pass) {
        result = begin(BLOOM_B);
        if (result < 0) {
            return result;
        }
        KEEP(draw(blur_program, &bloom_textures[BLOOM_C], NULL, across));
        KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
        result = begin(BLOOM_C);
        if (result < 0) {
            return result;
        }
        KEEP(draw(blur_program, &bloom_textures[BLOOM_B], NULL, down));
        KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
    }
    /* F: the frame and its blur by the frame's alpha. */
    result = sceGxmBeginScene(_vita2d_context, 0, dof_target, NULL, NULL, NULL, &dof_surface,
        NULL);
    if (result < 0) {
        return result;
    }
    sceGxmSetRegionClip(_vita2d_context, SCE_GXM_REGION_CLIP_NONE, 0, 0, 0, 0);
    quad_state();
    sceGxmSetVertexProgram(_vita2d_context, _vita2d_textureVertexProgram);
    sceGxmSetFragmentProgram(_vita2d_context, dof_program);
    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &uniforms);
    if (result >= 0 && uniforms) {
        sceGxmSetUniformDataF(uniforms, _vita2d_textureWvpParam, 0, 16, identity);
        uniforms = NULL;
        result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &uniforms);
    }
    if (result >= 0 && uniforms) {
        sceGxmSetUniformDataF(uniforms, dof_param, 0, 4, params);
        sceGxmSetFragmentTexture(_vita2d_context, 0, &frame);
        sceGxmSetFragmentTexture(_vita2d_context, 1, &bloom_textures[BLOOM_C]);
        sceGxmSetVertexStream(_vita2d_context, 0, bloom_quad);
        KEEP(sceGxmDraw(_vita2d_context, SCE_GXM_PRIMITIVE_TRIANGLE_STRIP,
            SCE_GXM_INDEX_FORMAT_U16, vita2d_get_linear_indices(), 4));
    } else {
        first = result < 0 ? result : -1;
    }
    KEEP(sceGxmEndScene(_vita2d_context, NULL, NULL));
    if (first == 0) {
        dof_frame = dof_data;
    }
    return first;
}

/* F over the frame's colour in the display's scene after the break, when
 * `show` (the contrast's graded copy, made from F, not drawn); ends F's
 * reading either way. Leaves depth tests off. */
int nfsu2_dof_composite(int show)
{
    int result = 0;
    if (dof_frame && show) {
        quad_state();
        result = draw(dof_copy_program, &dof_texture, NULL, NULL);
    }
    dof_frame = NULL;
    return result;
}
