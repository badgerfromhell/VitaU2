/* The car's environment cube (item 14, src/car_envmap.rs; research note N23,
 * `0x5BA4B0`): the original makes a one-level 128 render-target cube and six
 * 128 D16 depths. Here the six faces are stacked +X to -Z down one 128 x 768
 * texture, each face drawn as a scene of its own through one 128 x 128
 * render target whose colour surface is that face's square of the texture, so
 * a face not redrawn this frame keeps what it had. The car's environment pass
 * (shaders/envmap_f.cg) reads it with the face picked by the major axis.
 *
 * The target is made at the display's multisampling, its colour downscaled,
 * as the rearview mirror's is (vita_mirror.c), so the programs every world
 * draw already uses, patched for that mode, draw into it unchanged. Its
 * colour and depth are in main memory, as Over Bright's targets go when the
 * CDRAM is short (vita_bloom.c): the CDRAM stays the world textures' (items 6
 * and 8), and 384 KiB read at 128 texels a side costs the GPU little. The
 * front end's cube, which a shop's set reflects, is a texture of the same
 * layout, filled once. */

#include <string.h>

#include <psp2/gxm.h>
#include <psp2/kernel/sysmem.h>
#include <vita2d.h>

extern SceGxmContext *_vita2d_context;
extern SceGxmMultisampleMode nfsu2_msaa_mode(void);
extern void *gpu_alloc(
    SceKernelMemBlockType type,
    unsigned int size,
    unsigned int alignment,
    unsigned int attribs,
    SceUID *uid);
extern void gpu_free(SceUID uid);

#define ENVMAP_FACE 128u
#define ENVMAP_FACES 6u
/* One face's bytes, four a texel: a face is a whole block of the atlas. */
#define ENVMAP_FACE_BYTES (ENVMAP_FACE * ENVMAP_FACE * 4u)
#define ENVMAP_BYTES (ENVMAP_FACE_BYTES * ENVMAP_FACES)

static SceGxmRenderTarget *envmap_target = NULL;
/* Only its gxm_tex is used: what the draws bind. */
static vita2d_texture envmap_texture;
static SceUID envmap_colour_uid = -1;
static SceGxmColorSurface envmap_surfaces[ENVMAP_FACES];
static SceGxmDepthStencilSurface envmap_depth;
static SceUID envmap_depth_uid = -1;
static vita2d_texture envmap_static;
static SceUID envmap_static_uid = -1;

/* For the scene wrapper (vita_bloom.c): the faces' scenes pass through. */
const SceGxmRenderTarget *nfsu2_envmap_render_target(void)
{
    return envmap_target;
}

int nfsu2_envmap_ready(void)
{
    return envmap_target != NULL;
}

vita2d_texture *nfsu2_envmap_texture(void)
{
    return envmap_target ? &envmap_texture : NULL;
}

/* A stacked cube as a texture: linear filtering, clamped, one level, as the
 * original's sampler takes its cube (`envmap_sampler`). */
static int init_atlas(vita2d_texture *texture, void *data)
{
    int result;

    memset(texture, 0, sizeof(*texture));
    texture->data_UID = -1;
    texture->palette_UID = -1;
    texture->depth_UID = -1;
    result = sceGxmTextureInitLinear(&texture->gxm_tex, data, SCE_GXM_TEXTURE_FORMAT_A8B8G8R8,
        ENVMAP_FACE, ENVMAP_FACE * ENVMAP_FACES, 0);
    if (result < 0) {
        return result;
    }
    sceGxmTextureSetMinFilter(&texture->gxm_tex, SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetMagFilter(&texture->gxm_tex, SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetUAddrMode(&texture->gxm_tex, SCE_GXM_TEXTURE_ADDR_CLAMP);
    sceGxmTextureSetVAddrMode(&texture->gxm_tex, SCE_GXM_TEXTURE_ADDR_CLAMP);
    return 0;
}

static void release(void)
{
    if (envmap_target) {
        sceGxmDestroyRenderTarget(envmap_target);
        envmap_target = NULL;
    }
    if (envmap_depth_uid >= 0) {
        gpu_free(envmap_depth_uid);
        envmap_depth_uid = -1;
    }
    if (envmap_colour_uid >= 0) {
        gpu_free(envmap_colour_uid);
        envmap_colour_uid = -1;
    }
}

/* Made the first time the cube is drawn: 0, or the first refusal, after
 * which nothing is kept and the car reflects per vertex. */
int nfsu2_envmap_create(void)
{
    SceGxmMultisampleMode msaa = nfsu2_msaa_mode();
    SceGxmRenderTargetParams params;
    unsigned int samples = ENVMAP_FACE * ENVMAP_FACE;
    unsigned int depth_stride = ENVMAP_FACE;
    unsigned char *data;
    void *depth_data;
    int result;

    if (envmap_target) {
        return 0;
    }
    data = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE, ENVMAP_BYTES,
        SCE_GXM_TEXTURE_ALIGNMENT, SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE,
        &envmap_colour_uid);
    if (!data) {
        envmap_colour_uid = -1;
        return -1;
    }
    /* Black until a face is drawn: what the original clears to. */
    memset(data, 0, ENVMAP_BYTES);
    result = init_atlas(&envmap_texture, data);
    if (result < 0) {
        release();
        return result;
    }
    for (unsigned int face = 0; face < ENVMAP_FACES; ++face) {
        result = sceGxmColorSurfaceInit(
            &envmap_surfaces[face],
            SCE_GXM_COLOR_FORMAT_A8B8G8R8,
            SCE_GXM_COLOR_SURFACE_LINEAR,
            msaa == SCE_GXM_MULTISAMPLE_NONE ? SCE_GXM_COLOR_SURFACE_SCALE_NONE
                                             : SCE_GXM_COLOR_SURFACE_SCALE_MSAA_DOWNSCALE,
            SCE_GXM_OUTPUT_REGISTER_SIZE_32BIT,
            ENVMAP_FACE,
            ENVMAP_FACE,
            ENVMAP_FACE,
            data + face * ENVMAP_FACE_BYTES);
        if (result < 0) {
            release();
            return result;
        }
    }

    /* The samples grow across and down at 4x, down only at 2x. */
    if (msaa == SCE_GXM_MULTISAMPLE_4X) {
        samples *= 4;
        depth_stride *= 2;
    } else if (msaa == SCE_GXM_MULTISAMPLE_2X) {
        samples *= 2;
    }
    depth_data = gpu_alloc(
        SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE,
        4 * samples,
        SCE_GXM_DEPTHSTENCIL_SURFACE_ALIGNMENT,
        SCE_GXM_MEMORY_ATTRIB_READ | SCE_GXM_MEMORY_ATTRIB_WRITE,
        &envmap_depth_uid);
    if (!depth_data) {
        envmap_depth_uid = -1;
        release();
        return -2;
    }
    result = sceGxmDepthStencilSurfaceInit(
        &envmap_depth,
        SCE_GXM_DEPTH_STENCIL_FORMAT_S8D24,
        SCE_GXM_DEPTH_STENCIL_SURFACE_TILED,
        depth_stride,
        depth_data,
        NULL);
    if (result < 0) {
        release();
        return result;
    }
    /* Cleared to the far plane at each face's start (`0x5BA3C0`: depth 1). */
    sceGxmDepthStencilSurfaceSetBackgroundDepth(&envmap_depth, 1.0f);

    memset(&params, 0, sizeof(params));
    params.flags = 0;
    params.width = ENVMAP_FACE;
    params.height = ENVMAP_FACE;
    /* Up to all six faces a frame (quality 3). */
    params.scenesPerFrame = ENVMAP_FACES;
    params.multisampleMode = msaa;
    params.multisampleLocations = 0;
    params.driverMemBlock = -1;
    result = sceGxmCreateRenderTarget(&params, &envmap_target);
    if (result < 0) {
        envmap_target = NULL;
        release();
        return result;
    }
    return 0;
}

/* Face `face`'s scene, outside any other; its region clip off. */
int nfsu2_envmap_begin(int face)
{
    int result;

    if (!envmap_target || face < 0 || face >= (int)ENVMAP_FACES) {
        return -1;
    }
    result = sceGxmBeginScene(_vita2d_context, 0, envmap_target, NULL, NULL, NULL,
        &envmap_surfaces[face], &envmap_depth);
    if (result >= 0) {
        sceGxmSetRegionClip(_vita2d_context, SCE_GXM_REGION_CLIP_NONE, 0, 0, 0, 0);
    }
    return result;
}

int nfsu2_envmap_end(void)
{
    return sceGxmEndScene(_vita2d_context, NULL, NULL);
}

/* The front end's cube for a shop's set (`0x87088C`, filled by `0x5B9910`):
 * `rgba` its six faces stacked as the live cube's, 128 x 768, four bytes a
 * texel in R, G, B, A order; made once, filled again at each shop's set. 0,
 * or a refusal, and the shop's car then reflects per vertex. */
int nfsu2_envmap_static_fill(const unsigned char *rgba, unsigned int width, unsigned int height)
{
    static unsigned char *data = NULL;
    int result;

    if (!rgba || width != ENVMAP_FACE || height != ENVMAP_FACE * ENVMAP_FACES) {
        return -1;
    }
    if (!data) {
        data = gpu_alloc(SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE, ENVMAP_BYTES,
            SCE_GXM_TEXTURE_ALIGNMENT, SCE_GXM_MEMORY_ATTRIB_READ, &envmap_static_uid);
        if (!data) {
            envmap_static_uid = -1;
            return -2;
        }
        result = init_atlas(&envmap_static, data);
        if (result < 0) {
            gpu_free(envmap_static_uid);
            envmap_static_uid = -1;
            data = NULL;
            return result;
        }
    }
    memcpy(data, rgba, ENVMAP_BYTES);
    return 0;
}

vita2d_texture *nfsu2_envmap_static_texture(void)
{
    return envmap_static_uid >= 0 ? &envmap_static : NULL;
}
