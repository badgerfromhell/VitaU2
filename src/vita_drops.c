/* Rain Splatter (g_RainEnable, 0x870D10; N7, src/rain_camera.rs): the camera's
 * drops. The original takes a copy of the frame (0x5CC930, StretchRect into a
 * target texture) and draws each of up to twenty small quads over it with
 * fx\rain_drop.efx, whose pixel program reads the scene at a place displaced
 * by RAINDROPPC (shaders/drops_f.cg), blended SRCALPHA / INVSRCALPHA into the
 * frame's RGB.
 *
 * Here the display's scene ends (the same break Over Bright takes,
 * vita_bloom.c: the scene stores its depth, the next loads it), the frame it
 * left is drawn whole into a target of this file's (960 x 544, no
 * multisampling, one scene), and the display's next scene draws the drops
 * over the frame reading that copy: no drop reads another's blend, as in the
 * original, whose scene texture is immutable while the drops accumulate.
 *
 * The program is the runtime's own, compiled on the device
 * (shaders/drops_f.cg) with vita2d's texture vertex program; without it, or
 * without Over Bright's display target (a frame of two scenes), the drops
 * are not drawn. The copy's target and the drops' blend are made once. */

#include <string.h>

#include <psp2/gxm.h>
#include <psp2/kernel/sysmem.h>
#include <vita2d.h>

extern SceGxmContext *_vita2d_context;
extern SceGxmVertexProgram *_vita2d_textureVertexProgram;
extern const SceGxmProgramParameter *_vita2d_textureWvpParam;
extern const SceGxmProgram texture_v_gxp_start;
extern const SceGxmProgram texture_f_gxp_start;
extern SceGxmMultisampleMode nfsu2_msaa_mode(void);
extern int nfsu2_bloom_ready(void);
extern int nfsu2_bloom_frame_texture(SceGxmTexture *out);
extern void *gpu_alloc(
    SceKernelMemBlockType type,
    unsigned int size,
    unsigned int alignment,
    unsigned int attribs,
    SceUID *uid);

#define FRAME_WIDTH 960u
#define FRAME_HEIGHT 544u
#define SNAPSHOT_BYTES (FRAME_WIDTH * FRAME_HEIGHT * 4u)

static SceGxmRenderTarget *snapshot_target = NULL;
static SceGxmColorSurface snapshot_surface;
static SceGxmTexture snapshot_texture;
static SceUID snapshot_uid = -1;
static SceUID quad_uid = -1;
static vita2d_texture_vertex *copy_quad = NULL;
static SceGxmFragmentProgram *copy_program = NULL;
static SceGxmFragmentProgram *drops_program = NULL;
static const SceGxmProgramParameter *offset_param = NULL;
static const SceGxmProgramParameter *alpha_param = NULL;

static const float identity[16] = {
    1.0f, 0.0f, 0.0f, 0.0f,
    0.0f, 1.0f, 0.0f, 0.0f,
    0.0f, 0.0f, 1.0f, 0.0f,
    0.0f, 0.0f, 0.0f, 1.0f,
};

/* For the scene wrapper (vita_bloom.c): this file's scenes pass through. */
const SceGxmRenderTarget *nfsu2_drops_render_target(void)
{
    return snapshot_target;
}

int nfsu2_drops_ready(void)
{
    return snapshot_target && copy_quad && copy_program && drops_program;
}

static int make_program(
    const SceGxmProgram *fragment,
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
    result = sceGxmShaderPatcherCreateFragmentProgram(patcher, id,
        SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4, mode, blend, &texture_v_gxp_start, out);
    if (result < 0) {
        *out = NULL;
    }
    return result;
}

/* Made once after Over Bright's targets: 0, or the first refusal. `drops` is
 * the compiled fragment program, which must stay alive while registered. */
int nfsu2_drops_create(const void *drops)
{
    /* Over the display's frame: the copy's RGB at its alpha, the frame's own
     * alpha kept. */
    static const SceGxmBlendInfo over = {
        .colorMask = SCE_GXM_COLOR_MASK_R | SCE_GXM_COLOR_MASK_G | SCE_GXM_COLOR_MASK_B,
        .colorFunc = SCE_GXM_BLEND_FUNC_ADD,
        .alphaFunc = SCE_GXM_BLEND_FUNC_ADD,
        .colorSrc = SCE_GXM_BLEND_FACTOR_SRC_ALPHA,
        .colorDst = SCE_GXM_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
        .alphaSrc = SCE_GXM_BLEND_FACTOR_ZERO,
        .alphaDst = SCE_GXM_BLEND_FACTOR_ONE,
    };
    const SceGxmProgram *fragment = (const SceGxmProgram *)drops;
    SceGxmRenderTargetParams params;
    unsigned char *memory;
    int result;

    if (nfsu2_drops_ready()) {
        return 0;
    }
    if (!fragment || !nfsu2_bloom_ready() || !_vita2d_textureVertexProgram
        || !_vita2d_textureWvpParam) {
        return -1;
    }
    result = sceGxmProgramCheck(fragment);
    if (result < 0) {
        return result;
    }
    offset_param = sceGxmProgramFindParameterByName(fragment, "uOffset");
    alpha_param = sceGxmProgramFindParameterByName(fragment, "uAlpha");
    if (!offset_param || !alpha_param) {
        return -2;
    }

    memory = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_CDRAM_RW, SNAPSHOT_BYTES,
        SCE_GXM_TEXTURE_ALIGNMENT, SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE,
        &snapshot_uid);
    if (!memory) {
        memory = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE, SNAPSHOT_BYTES,
            SCE_GXM_TEXTURE_ALIGNMENT, SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE,
            &snapshot_uid);
    }
    if (!memory) {
        return -3;
    }
    memset(memory, 0, SNAPSHOT_BYTES);
    result = sceGxmColorSurfaceInit(&snapshot_surface, SCE_GXM_COLOR_FORMAT_A8B8G8R8,
        SCE_GXM_COLOR_SURFACE_LINEAR, SCE_GXM_COLOR_SURFACE_SCALE_NONE,
        SCE_GXM_OUTPUT_REGISTER_SIZE_32BIT, FRAME_WIDTH, FRAME_HEIGHT, FRAME_WIDTH, memory);
    if (result < 0) {
        return result;
    }
    result = sceGxmTextureInitLinear(&snapshot_texture, memory, SCE_GXM_TEXTURE_FORMAT_A8B8G8R8,
        FRAME_WIDTH, FRAME_HEIGHT, 0);
    if (result < 0) {
        return result;
    }
    sceGxmTextureSetMinFilter(&snapshot_texture, SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetMagFilter(&snapshot_texture, SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetUAddrMode(&snapshot_texture, SCE_GXM_TEXTURE_ADDR_CLAMP);
    sceGxmTextureSetVAddrMode(&snapshot_texture, SCE_GXM_TEXTURE_ADDR_CLAMP);

    /* The copy's quad, a strip, in one small block. */
    memory = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE, 4096, 16,
        SCE_GXM_MEMORY_ATTRIB_READ, &quad_uid);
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
        memcpy(memory, quad, sizeof(quad));
        copy_quad = (vita2d_texture_vertex *)memory;
    }

    memset(&params, 0, sizeof(params));
    params.width = FRAME_WIDTH;
    params.height = FRAME_HEIGHT;
    params.scenesPerFrame = 1;
    params.multisampleMode = SCE_GXM_MULTISAMPLE_NONE;
    params.driverMemBlock = -1;
    result = sceGxmCreateRenderTarget(&params, &snapshot_target);
    if (result < 0) {
        snapshot_target = NULL;
        return result;
    }
    result = make_program(&texture_f_gxp_start, NULL, SCE_GXM_MULTISAMPLE_NONE, &copy_program);
    if (result < 0) {
        return result;
    }
    /* The drops are drawn into the display's scene: its multisampling. */
    return make_program(fragment, &over, nfsu2_msaa_mode(), &drops_program);
}

static void quad_state(void)
{
    sceGxmSetFrontDepthFunc(_vita2d_context, SCE_GXM_DEPTH_FUNC_ALWAYS);
    sceGxmSetBackDepthFunc(_vita2d_context, SCE_GXM_DEPTH_FUNC_ALWAYS);
    sceGxmSetFrontDepthWriteEnable(_vita2d_context, SCE_GXM_DEPTH_WRITE_DISABLED);
    sceGxmSetBackDepthWriteEnable(_vita2d_context, SCE_GXM_DEPTH_WRITE_DISABLED);
    sceGxmSetFrontPolygonMode(_vita2d_context, SCE_GXM_POLYGON_MODE_TRIANGLE_FILL);
    sceGxmSetBackPolygonMode(_vita2d_context, SCE_GXM_POLYGON_MODE_TRIANGLE_FILL);
}

/* The frame the display's scene has just ended, copied whole into the
 * snapshot, in a scene of its own. 0, or the first refusal; the scene is
 * ended either way. */
int nfsu2_drops_snapshot(void)
{
    SceGxmTexture frame;
    void *uniforms = NULL;
    int result;
    int first = 0;

    if (!nfsu2_drops_ready() || nfsu2_bloom_frame_texture(&frame) < 0) {
        return -1;
    }
    result = sceGxmBeginScene(_vita2d_context, 0, snapshot_target, NULL, NULL, NULL,
        &snapshot_surface, NULL);
    if (result < 0) {
        return result;
    }
    sceGxmSetRegionClip(_vita2d_context, SCE_GXM_REGION_CLIP_NONE, 0, 0, 0, 0);
    quad_state();
    sceGxmSetVertexProgram(_vita2d_context, _vita2d_textureVertexProgram);
    sceGxmSetFragmentProgram(_vita2d_context, copy_program);
    result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &uniforms);
    if (result < 0 || !uniforms) {
        first = result < 0 ? result : -1;
    } else {
        sceGxmSetUniformDataF(uniforms, _vita2d_textureWvpParam, 0, 16, identity);
        sceGxmSetFragmentTexture(_vita2d_context, 0, &frame);
        sceGxmSetVertexStream(_vita2d_context, 0, copy_quad);
        first = sceGxmDraw(_vita2d_context, SCE_GXM_PRIMITIVE_TRIANGLE_STRIP,
            SCE_GXM_INDEX_FORMAT_U16, vita2d_get_linear_indices(), 4);
    }
    result = sceGxmEndScene(_vita2d_context, NULL, NULL);
    return first < 0 ? first : result;
}

/* The drops, in the display's scene, over the frame: `count` quads of four
 * vita2d texture vertices each (a strip, NDC positions, RAINDROPPC's UVs),
 * and for each five floats, RAINDROPOFFSET and RAINDROPALPHA. `displace` is
 * RAINDROPPC's texture. 0, or the first refusal. */
int nfsu2_drops_draw(
    const void *vertices,
    const float *uniforms,
    unsigned int count,
    const void *displace)
{
    const vita2d_texture *texture = (const vita2d_texture *)displace;
    const vita2d_texture_vertex *quads = (const vita2d_texture_vertex *)vertices;
    SceGxmTexture shaped;
    int first = 0;

    if (!nfsu2_drops_ready() || !texture || !vertices || !uniforms || count == 0) {
        return -1;
    }
    /* RAINDROPPC read bilinearly, clamped, at its base mip (the effect's
     * sampler: AddressU/V 3, filters 2, mip 0). */
    shaped = texture->gxm_tex;
    sceGxmTextureSetMinFilter(&shaped, SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetMagFilter(&shaped, SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetUAddrMode(&shaped, SCE_GXM_TEXTURE_ADDR_CLAMP);
    sceGxmTextureSetVAddrMode(&shaped, SCE_GXM_TEXTURE_ADDR_CLAMP);
    quad_state();
    sceGxmSetVertexProgram(_vita2d_context, _vita2d_textureVertexProgram);
    sceGxmSetFragmentProgram(_vita2d_context, drops_program);
    sceGxmSetFragmentTexture(_vita2d_context, 0, &shaped);
    sceGxmSetFragmentTexture(_vita2d_context, 1, &snapshot_texture);
    for (unsigned int index = 0; index < count; ++index) {
        void *vertex_uniforms = NULL;
        void *fragment_uniforms = NULL;
        int result = sceGxmReserveVertexDefaultUniformBuffer(_vita2d_context, &vertex_uniforms);
        if (result < 0 || !vertex_uniforms) {
            if (first == 0) {
                first = result < 0 ? result : -1;
            }
            continue;
        }
        sceGxmSetUniformDataF(vertex_uniforms, _vita2d_textureWvpParam, 0, 16, identity);
        result = sceGxmReserveFragmentDefaultUniformBuffer(_vita2d_context, &fragment_uniforms);
        if (result < 0 || !fragment_uniforms) {
            if (first == 0) {
                first = result < 0 ? result : -1;
            }
            continue;
        }
        sceGxmSetUniformDataF(fragment_uniforms, offset_param, 0, 4, uniforms + 5 * index);
        sceGxmSetUniformDataF(fragment_uniforms, alpha_param, 0, 1, uniforms + 5 * index + 4);
        sceGxmSetVertexStream(_vita2d_context, 0, quads + 4 * index);
        result = sceGxmDraw(_vita2d_context, SCE_GXM_PRIMITIVE_TRIANGLE_STRIP,
            SCE_GXM_INDEX_FORMAT_U16, vita2d_get_linear_indices(), 4);
        if (result < 0 && first == 0) {
            first = result;
        }
    }
    return first;
}
