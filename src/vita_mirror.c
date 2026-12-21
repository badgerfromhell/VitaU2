/* The rearview mirror's target (item 108; research note O4b, `0x5BA1A0`): 256 x 256
 * colour and depth, its scene drawn before the display's each frame it shows
 * (src/rearview.rs), its colour then sampled as the mirror's quad.
 *
 * The target is made at the display's multisampling, its colour surface
 * downscaled as vita2d makes the display's, so the programs every world
 * draw already uses, patched for that mode, draw into it unchanged; the
 * original's is a plain D3D target of the same size. The colour lives in a
 * vita2d render-target texture, whose own (single-sampled) target is not
 * used. */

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

#define MIRROR_SIZE 256u

static SceGxmRenderTarget *mirror_target = NULL;
static vita2d_texture *mirror_texture = NULL;
static SceGxmColorSurface mirror_surface;
static SceGxmDepthStencilSurface mirror_depth;
static SceUID mirror_depth_uid = -1;

/* For the scene wrapper (vita_bloom.c): the mirror's scenes pass through. */
const SceGxmRenderTarget *nfsu2_mirror_render_target(void)
{
    return mirror_target;
}

int nfsu2_mirror_ready(void)
{
    return mirror_target != NULL && mirror_texture != NULL;
}

vita2d_texture *nfsu2_mirror_texture(void)
{
    return mirror_texture;
}

static void release(void)
{
    if (mirror_target) {
        sceGxmDestroyRenderTarget(mirror_target);
        mirror_target = NULL;
    }
    if (mirror_depth_uid >= 0) {
        gpu_free(mirror_depth_uid);
        mirror_depth_uid = -1;
    }
    if (mirror_texture) {
        vita2d_free_texture(mirror_texture);
        mirror_texture = NULL;
    }
}

/* Made the first time the mirror shows: 0, or the first refusal, after which
 * nothing is kept and the mirror is not drawn. */
int nfsu2_mirror_create(void)
{
    SceGxmMultisampleMode msaa = nfsu2_msaa_mode();
    SceGxmRenderTargetParams params;
    unsigned int samples = MIRROR_SIZE * MIRROR_SIZE;
    unsigned int depth_stride = MIRROR_SIZE;
    void *depth_data;
    int result;

    if (mirror_target) {
        return 0;
    }
    mirror_texture =
        vita2d_create_empty_texture_rendertarget(MIRROR_SIZE, MIRROR_SIZE, SCE_GXM_TEXTURE_FORMAT_A8B8G8R8);
    if (!mirror_texture) {
        return -1;
    }
    sceGxmTextureSetMinFilter(&mirror_texture->gxm_tex, SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetMagFilter(&mirror_texture->gxm_tex, SCE_GXM_TEXTURE_FILTER_LINEAR);
    sceGxmTextureSetUAddrMode(&mirror_texture->gxm_tex, SCE_GXM_TEXTURE_ADDR_CLAMP);
    sceGxmTextureSetVAddrMode(&mirror_texture->gxm_tex, SCE_GXM_TEXTURE_ADDR_CLAMP);

    result = sceGxmColorSurfaceInit(
        &mirror_surface,
        SCE_GXM_COLOR_FORMAT_A8B8G8R8,
        SCE_GXM_COLOR_SURFACE_LINEAR,
        msaa == SCE_GXM_MULTISAMPLE_NONE ? SCE_GXM_COLOR_SURFACE_SCALE_NONE
                                         : SCE_GXM_COLOR_SURFACE_SCALE_MSAA_DOWNSCALE,
        SCE_GXM_OUTPUT_REGISTER_SIZE_32BIT,
        MIRROR_SIZE,
        MIRROR_SIZE,
        vita2d_texture_get_stride(mirror_texture) / 4,
        vita2d_texture_get_datap(mirror_texture));
    if (result < 0) {
        release();
        return result;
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
        &mirror_depth_uid);
    if (!depth_data) {
        mirror_depth_uid = -1;
        release();
        return -2;
    }
    result = sceGxmDepthStencilSurfaceInit(
        &mirror_depth,
        SCE_GXM_DEPTH_STENCIL_FORMAT_S8D24,
        SCE_GXM_DEPTH_STENCIL_SURFACE_TILED,
        depth_stride,
        depth_data,
        NULL);
    if (result < 0) {
        release();
        return result;
    }
    /* Cleared to the far plane at each scene's start (`0x5BA3C0`: depth 1). */
    sceGxmDepthStencilSurfaceSetBackgroundDepth(&mirror_depth, 1.0f);

    memset(&params, 0, sizeof(params));
    params.flags = 0;
    params.width = MIRROR_SIZE;
    params.height = MIRROR_SIZE;
    params.scenesPerFrame = 1;
    params.multisampleMode = msaa;
    params.multisampleLocations = 0;
    params.driverMemBlock = -1;
    result = sceGxmCreateRenderTarget(&params, &mirror_target);
    if (result < 0) {
        mirror_target = NULL;
        release();
        return result;
    }
    return 0;
}

/* The mirror's scene, outside any other; its region clip off. */
int nfsu2_mirror_begin(void)
{
    int result;

    if (!mirror_target) {
        return -1;
    }
    result = sceGxmBeginScene(_vita2d_context, 0, mirror_target, NULL, NULL, NULL,
        &mirror_surface, &mirror_depth);
    if (result >= 0) {
        sceGxmSetRegionClip(_vita2d_context, SCE_GXM_REGION_CLIP_NONE, 0, 0, 0, 0);
    }
    return result;
}

int nfsu2_mirror_end(void)
{
    return sceGxmEndScene(_vita2d_context, NULL, NULL);
}
