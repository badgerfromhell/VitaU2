/*
 * The Vita's hardware H.264 decoder for the cooked movies (item 170, a
 * ruling of 2026-10-09; tools/research-push/MOVIES.md 2.2, the Vita
 * Moonlight client's recipe made planar): the AVC decoder module loaded
 * when a movie needs it, the library and a decoder at the cook's size, an
 * elementary-stream buffer, and one access unit decoded at a time into a
 * picture slot's planes (YUV 4:2:0 raster) the movie program draws as
 * VP6's. Every failure is a returned code, never a stop.
 */

#include <psp2/kernel/sysmem.h>
#include <psp2/sysmodule.h>
#include <psp2/videodec.h>
#include <string.h>

/* An access unit's room: 256 KiB, 256-aligned (MOVIES.md 2.2). */
#define AVC_ES_BYTES (256u * 1024u)
#define PHYCONT_GRAIN (1024u * 1024u)
#define CDRAM_GRAIN (256u * 1024u)

static SceAvcdecCtrl decoder;
static SceUID frame_uid = -1;
static SceUID es_uid = -1;
static unsigned char *es = NULL;
static unsigned int frame_bytes = 0;
static unsigned int decoder_width = 0;
static unsigned int decoder_height = 0;
static int module_loaded = 0;
static int library_ready = 0;
static int decoder_ready = 0;

static unsigned int round_up(unsigned int value, unsigned int grain)
{
    return (value + grain - 1u) & ~(grain - 1u);
}

/* A block in physically contiguous main memory, else in CDRAM: its base,
 * or NULL with *uid negative. */
static void *contiguous_block(const char *name, unsigned int size, SceUID *uid,
    unsigned int *rounded)
{
    void *base = NULL;
    unsigned int bytes = round_up(size, PHYCONT_GRAIN);
    *uid = sceKernelAllocMemBlock(name, SCE_KERNEL_MEMBLOCK_TYPE_USER_MAIN_PHYCONT_NC_RW,
        bytes, NULL);
    if (*uid < 0) {
        bytes = round_up(size, CDRAM_GRAIN);
        *uid = sceKernelAllocMemBlock(name, SCE_KERNEL_MEMBLOCK_TYPE_USER_CDRAM_RW, bytes, NULL);
    }
    if (*uid < 0) {
        return NULL;
    }
    if (sceKernelGetMemBlockBase(*uid, &base) < 0 || !base) {
        sceKernelFreeMemBlock(*uid);
        *uid = -1;
        return NULL;
    }
    if (rounded) {
        *rounded = bytes;
    }
    return base;
}

void nfsu2_avc_close(void)
{
    if (decoder_ready) {
        sceAvcdecDeleteDecoder(&decoder);
        decoder_ready = 0;
    }
    if (frame_uid >= 0) {
        sceKernelFreeMemBlock(frame_uid);
        frame_uid = -1;
    }
    if (es_uid >= 0) {
        sceKernelFreeMemBlock(es_uid);
        es_uid = -1;
        es = NULL;
    }
    if (library_ready) {
        sceVideodecTermLibrary(SCE_VIDEODEC_TYPE_HW_AVCDEC);
        library_ready = 0;
    }
    frame_bytes = 0;
}

/* A decoder for `width` by `height` (multiples of 16) with `refs`
 * reference frames: 0, or the first refusal (the module's, the library's,
 * the query's, a block's -1, the decoder's). The decoder's frame memory,
 * rounded, in *memory. */
int nfsu2_avc_open(unsigned int width, unsigned int height, unsigned int refs,
    unsigned int *memory)
{
    SceVideodecQueryInitInfoHwAvcdec init;
    SceAvcdecQueryDecoderInfo query;
    SceAvcdecDecoderInfo info;
    void *frames;
    int result;

    nfsu2_avc_close();
    if (!width || !height || (width & 15u) || (height & 15u)) {
        return -1;
    }
    if (!module_loaded) {
        /* v75 on the device (runs 0215 to 0228): every load refused with
         * SCE_SYSMODULE_ERROR_INVALID_VALUE, an id this application may
         * not load; the decoder's user library (SceAvcodecUser) is in the
         * process already (run 0224's core dump), so that refusal goes on
         * to the library's own initialisation, whose refusal is then the
         * one returned. */
        result = sceSysmoduleLoadModule(SCE_SYSMODULE_AVCDEC);
        if (result < 0 && result != (int)SCE_SYSMODULE_ERROR_INVALID_VALUE) {
            return result;
        }
        module_loaded = 1;
    }
    memset(&init, 0, sizeof(init));
    init.size = sizeof(init);
    init.horizontal = width;
    init.vertical = height;
    init.numOfRefFrames = refs;
    init.numOfStreams = 1;
    result = sceVideodecInitLibrary(SCE_VIDEODEC_TYPE_HW_AVCDEC, &init);
    if (result < 0) {
        return result;
    }
    library_ready = 1;
    memset(&query, 0, sizeof(query));
    query.horizontal = width;
    query.vertical = height;
    query.numOfRefFrames = refs;
    memset(&info, 0, sizeof(info));
    result = sceAvcdecQueryDecoderMemSize(SCE_VIDEODEC_TYPE_HW_AVCDEC, &query, &info);
    if (result < 0) {
        nfsu2_avc_close();
        return result;
    }
    frames = contiguous_block("nfsu2_avcdec", info.frameMemSize, &frame_uid, &frame_bytes);
    if (!frames) {
        nfsu2_avc_close();
        return frame_uid < 0 ? frame_uid : -2;
    }
    es = contiguous_block("nfsu2_avc_es", AVC_ES_BYTES, &es_uid, NULL);
    if (!es) {
        nfsu2_avc_close();
        return es_uid < 0 ? es_uid : -3;
    }
    memset(&decoder, 0, sizeof(decoder));
    decoder.frameBuf.pBuf = frames;
    decoder.frameBuf.size = frame_bytes;
    result = sceAvcdecCreateDecoder(SCE_VIDEODEC_TYPE_HW_AVCDEC, &decoder, &query);
    if (result < 0) {
        nfsu2_avc_close();
        return result;
    }
    decoder_ready = 1;
    decoder_width = width;
    decoder_height = height;
    if (memory) {
        *memory = frame_bytes;
    }
    return 0;
}

/* One access unit (`size` bytes, Annex-B) decoded into a picture whose Y
 * plane is `y`, `pitch` bytes a row; its chroma after it in the same
 * buffer (U at pitch x height, V at a quarter more) when `chroma` is NULL,
 * else at `chroma` (pPicture[1]). The pictures it gave (1 with no
 * B-frames), or a refusal. */
int nfsu2_avc_decode(const void *unit, unsigned int size, void *y, void *chroma,
    unsigned int pitch)
{
    SceAvcdecAu au;
    SceAvcdecPicture picture;
    SceAvcdecPicture *pictures[1];
    SceAvcdecArrayPicture array;
    int result;

    if (!decoder_ready || !es || !unit || !y) {
        return -1;
    }
    if (size > AVC_ES_BYTES) {
        return -4;
    }
    memcpy(es, unit, size);
    memset(&au, 0, sizeof(au));
    au.pts.upper = au.pts.lower = 0xFFFFFFFFu;
    au.dts.upper = au.dts.lower = 0xFFFFFFFFu;
    au.es.pBuf = es;
    au.es.size = size;
    memset(&picture, 0, sizeof(picture));
    picture.size = sizeof(picture);
    picture.frame.pixelType = SCE_AVCDEC_PIXELFORMAT_YUV420_RASTER;
    picture.frame.framePitch = pitch;
    picture.frame.frameWidth = decoder_width;
    picture.frame.frameHeight = decoder_height;
    picture.frame.pPicture[0] = y;
    picture.frame.pPicture[1] = chroma;
    pictures[0] = &picture;
    memset(&array, 0, sizeof(array));
    array.numOfElm = 1;
    array.pPicture = pictures;
    result = sceAvcdecDecode(&decoder, &au, &array);
    if (result < 0) {
        return result;
    }
    return (int)array.numOfOutput;
}
