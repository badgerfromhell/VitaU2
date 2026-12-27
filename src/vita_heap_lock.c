/* The C heap's one lock, newlib's __malloc_lock and __malloc_unlock in our
 * own copy (newlib documents the pair as the program's to replace; the
 * linker takes these before libc's `mlock` object, whose two setup calls are
 * here too).
 *
 * Ours, for the frame (item 62). Every allocation and free of every thread
 * takes this lock, and the Vita schedules strictly by priority: a loader or
 * a light worker that held it, or stood next in its queue, and lost its core
 * to the sound mix or to a collision merge kept it for as long as that ran,
 * and the main thread's next allocation waited it out. So whoever the main
 * thread can come to wait for runs above the sound threads until it lets go
 * (priority inheritance, which the kernel's light mutex does not have):
 *
 *   - a thread that finds the lock taken lifts itself before it queues, and
 *     goes back to its own priority when it lets go;
 *   - the main thread, finding it taken, lifts the holder until it has the
 *     lock itself.
 *
 * The frame's helpers (`fork_join`) have a third lift, for as long as the main
 * thread sleeps on them, and it is here because it can meet the first on one
 * thread: a helper that let go of the heap went back to its own priority with
 * the main thread asleep on it, and the sound took its core. So no lift takes
 * back another's:
 *
 *   - a thread takes its own priority for what it goes back to only with no
 *     lift of the main thread's on it (nfsu2_own_priority);
 *   - the awaited helpers stand one over the heap's lift, which then leaves
 *     them be, and a helper letting go of the heap goes where the main
 *     thread's sleep has it now (go_back).
 *
 * A lock that is free, nearly every one, costs what newlib's did and two
 * reads of the thread's own block. The main thread's waits are counted for
 * the run log's `frame_laps` line. */
#include <malloc.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/reent.h>

#include <psp2/kernel/processmgr.h>
#include <psp2/kernel/threadmgr.h>

/* Above the sound threads, which stand 17 over the main thread's 160. */
#define LIFTED_OVER_MAIN 20
/* The highest priority a user thread may take (64 to 191, 160 the default). */
#define HIGHEST_USER_PRIORITY 64
/* The awaited helpers over the heap's lift: apart from it, and over it. */
#define AWAITED_OVER_LIFTED 1
#define HELPERS 2

static SceKernelLwMutexWork heap_mutex;
/* Written with the lock held. */
static int heap_depth;
static int heap_give_back;
static volatile int heap_holder;
/* Odd while the main thread has a holder lifted, or may be about to: a
 * thread's current priority is not its own then (nfsu2_own_priority). */
static volatile unsigned int heap_lifts;
static volatile int heap_main_thread;
static int heap_lifted = 160 - LIFTED_OVER_MAIN;
/* The main thread's waits, its own to write and take. */
static unsigned int heap_waits;
static unsigned int heap_wait_us;
static unsigned int heap_worst_us;
static int heap_worst_holder;
/* The frame's helpers, by their thread ids and their own priorities, and
 * whether the main thread sleeps on them now. */
static volatile int helper_thread[HELPERS];
static volatile int helper_own[HELPERS];
static volatile int helpers_awaited;

void _init_vita_malloc(void) {
    sceKernelCreateLwMutex(&heap_mutex, "nfsu2 heap", SCE_KERNEL_MUTEX_ATTR_RECURSIVE, 0, NULL);
}

void _free_vita_malloc(void) {
    sceKernelDeleteLwMutex(&heap_mutex);
}

static void heap_wait_on_main(void) {
    SceKernelThreadInfo info;
    uint64_t started = sceKernelGetProcessTimeWide();
    unsigned int waited;
    int holder;
    int own = 0;

    heap_lifts++;
    __sync_synchronize();
    holder = heap_holder;
    if (holder > 0) {
        memset(&info, 0, sizeof(info));
        info.size = sizeof(info);
        if (sceKernelGetThreadInfo(holder, &info) >= 0 && info.currentPriority > heap_lifted &&
            sceKernelChangeThreadPriority(holder, heap_lifted) >= 0) {
            own = info.currentPriority;
        }
    }
    sceKernelLockLwMutex(&heap_mutex, 1, NULL);
    if (own > 0) {
        sceKernelChangeThreadPriority(holder, own);
    }
    __sync_synchronize();
    heap_lifts++;

    waited = (unsigned int)(sceKernelGetProcessTimeWide() - started);
    heap_waits++;
    heap_wait_us += waited;
    if (waited > heap_worst_us) {
        heap_worst_us = waited;
        heap_worst_holder = holder;
    }
}

/* The calling thread's own priority, read with no lift of it by the main
 * thread out: for a placement relative to it and for a lift's way back. Not
 * with the heap lock held. A helper the main thread sleeps on reads the
 * priority it is awaited at. */
int nfsu2_own_priority(void) {
    unsigned int lifts;
    int priority;

    do {
        while ((lifts = heap_lifts) & 1u) {
            sceKernelDelayThread(20);
        }
        __sync_synchronize();
        priority = sceKernelGetThreadCurrentPriority();
        __sync_synchronize();
    } while (heap_lifts != lifts);
    return priority;
}

/* A thread back from its own lift for the heap to `own`; one of the helpers,
 * while the main thread sleeps on them, to where that has it. The main thread
 * may begin or end its sleep meanwhile, from another core: read again after,
 * so the last of the two to set the priority sets what holds. */
static void go_back(int self, int own) {
    int helper = self == helper_thread[0] || self == helper_thread[1];
    int awaited;

    do {
        awaited = helper && helpers_awaited;
        sceKernelChangeThreadPriority(self, awaited ? heap_lifted - AWAITED_OVER_LIFTED : own);
        __sync_synchronize();
    } while (awaited != (helper && helpers_awaited));
}

void __malloc_lock(struct _reent *reent) {
    int self = sceKernelGetThreadId();
    int give_back = 0;

    (void)reent;
    if (sceKernelTryLockLwMutex(&heap_mutex, 1) < 0) {
        if (self == heap_main_thread) {
            heap_wait_on_main();
        } else {
            int own = nfsu2_own_priority();
            if (own > heap_lifted && sceKernelChangeThreadPriority(self, heap_lifted) >= 0) {
                give_back = own;
            }
            sceKernelLockLwMutex(&heap_mutex, 1, NULL);
        }
    }
    if (heap_depth++ == 0) {
        heap_give_back = give_back;
        heap_holder = self;
    }
}

void __malloc_unlock(struct _reent *reent) {
    int give_back = 0;

    (void)reent;
    if (--heap_depth == 0) {
        give_back = heap_give_back;
        heap_give_back = 0;
        heap_holder = 0;
        __sync_synchronize();
    }
    sceKernelUnlockLwMutex(&heap_mutex, 1);
    if (give_back > 0) {
        go_back(sceKernelGetThreadId(), give_back);
    }
}

/* Called once on the main thread as it starts: it lifts holders from here
 * on, over the priority it has now. */
void nfsu2_heap_lock_main(void) {
    int priority = sceKernelGetThreadCurrentPriority();
    if (priority > LIFTED_OVER_MAIN + HIGHEST_USER_PRIORITY) {
        heap_lifted = priority - LIFTED_OVER_MAIN;
    }
    heap_main_thread = sceKernelGetThreadId();
}

/* The calling thread as the frame's helper `k`, at the priority it has now.
 * Once, as it starts. */
void nfsu2_heap_lock_helper(int k) {
    if (k >= 0 && k < HELPERS) {
        helper_own[k] = nfsu2_own_priority();
        __sync_synchronize();
        helper_thread[k] = sceKernelGetThreadId();
    }
}

/* The helpers over the sound threads while the main thread sleeps on them
 * (`waiting`), and back at their own priority after: every call sets both, so
 * a sleep's end always gives the lift back. Main thread only. */
void nfsu2_await_helpers(int waiting) {
    int awaited = heap_lifted - AWAITED_OVER_LIFTED;
    int k;

    helpers_awaited = waiting != 0;
    __sync_synchronize();
    for (k = 0; k < HELPERS; k++) {
        if (helper_thread[k] > 0) {
            sceKernelChangeThreadPriority(helper_thread[k],
                                          waiting && helper_own[k] > awaited ? awaited
                                                                             : helper_own[k]);
        }
    }
}

/* The main thread's waits for the heap since the last call: how many, their
 * microseconds together, the longest and the thread that held it then. Main
 * thread only. */
void nfsu2_take_heap_waits(unsigned int *out) {
    out[0] = heap_waits;
    out[1] = heap_wait_us;
    out[2] = heap_worst_us;
    out[3] = (unsigned int)heap_worst_holder;
    heap_waits = heap_wait_us = heap_worst_us = 0;
    heap_worst_holder = 0;
}

/* The heap's last room (ours, item 193): 4 MiB taken at the start and
 * given back by the first allocation the heap refuses, which then has it. In
 * v92 the heap was at its end twice: run 0438's city, racer and main thread
 * were all refused in one moment, and run 0449's shop was refused 929,392
 * bytes with 35 MiB free in 2,406 pieces. Either would have gone on, and the
 * main loop is told, makes room and keeps the block again
 * (nfsu2_heap_room_given, nfsu2_heap_keep_room).
 *
 * Late in a run the heap has no 4 MiB in one piece to keep again: runs of
 * v92 had not 1 MiB of its 35 MiB free so. Then what it has is kept, the
 * largest of last_room_sizes, and changed for a larger as soon as there is
 * one: most refusals ask for far less than the 4 MiB.
 *
 * All of it is under the lock above, which a thread may take again inside
 * its own hold as newlib's realloc does: of several threads refused at once
 * the first gives the room up and the others find it. */
static const size_t last_room_sizes[] = {
    4u * 1024u * 1024u,
    2u * 1024u * 1024u,
    1u * 1024u * 1024u,
    512u * 1024u,
    256u * 1024u,
};
/* What malloc aligns to by itself, as Rust's own allocator has it. */
#define PLAIN_ALIGN 8u
/* The most pieces nfsu2_heap_has asks for. */
#define MOST_PIECES 64
/* nfsu2_heap_largest's bounds. */
#define LARGEST_ASKED (64u * 1024u * 1024u)
#define LARGEST_STEP (64u * 1024u)

static void *last_room;
static size_t last_room_size;
static unsigned int last_room_given;
static unsigned int last_room_bytes;

static void *aligned(size_t size, size_t align) {
    return align <= PLAIN_ALIGN && align <= size ? malloc(size) : memalign(align, size);
}

/* The last room kept, as large as the heap has it now up to 4 MiB: what is
 * held goes back first, so it and what is free beside it can make the larger
 * one, and is there to take again if they do not. The KiB held now, 0 with
 * none. At its full size it costs the lock and a compare. */
int nfsu2_heap_keep_room(void) {
    const int sizes = (int)(sizeof(last_room_sizes) / sizeof(last_room_sizes[0]));
    int k, kept;

    __malloc_lock(_REENT);
    if (last_room_size < last_room_sizes[0]) {
        free(last_room);
        last_room = NULL;
        last_room_size = 0;
        for (k = 0; k < sizes && last_room == NULL; k++) {
            last_room = malloc(last_room_sizes[k]);
            last_room_size = last_room != NULL ? last_room_sizes[k] : 0;
        }
    }
    kept = (int)(last_room_size / 1024u);
    __malloc_unlock(_REENT);
    return kept;
}

/* A block the heap has just refused, asked again and then out of the last
 * room; NULL with neither. Freed as any other. */
void *nfsu2_heap_last_room(size_t size, size_t align) {
    void *block;

    __malloc_lock(_REENT);
    block = aligned(size, align);
    if (block == NULL && last_room != NULL && size < last_room_size) {
        free(last_room);
        last_room = NULL;
        last_room_size = 0;
        last_room_given++;
        last_room_bytes = (unsigned int)size;
        block = aligned(size, align);
    }
    __malloc_unlock(_REENT);
    return block;
}

/* How often the last room was given up since the last call, and the bytes it
 * was last given up for. */
unsigned int nfsu2_heap_room_given(unsigned int *bytes) {
    unsigned int given;

    __malloc_lock(_REENT);
    given = last_room_given;
    last_room_given = 0;
    *bytes = last_room_bytes;
    __malloc_unlock(_REENT);
    return given;
}

/* Whether the heap has `count` blocks of `piece` bytes at once, the last room
 * apart: asked for and given back before any other thread can be refused for
 * them. */
int nfsu2_heap_has(size_t piece, int count) {
    void *held[MOST_PIECES];
    int k, had = 0;

    if (count > MOST_PIECES) {
        count = MOST_PIECES;
    }
    __malloc_lock(_REENT);
    while (had < count && (held[had] = malloc(piece)) != NULL) {
        had++;
    }
    for (k = had; k > 0; k--) {
        free(held[k - 1]);
    }
    __malloc_unlock(_REENT);
    return had == count;
}

/* The largest block the heap has now, to LARGEST_STEP, the last room apart. */
unsigned int nfsu2_heap_largest(void) {
    unsigned int low = 0, high = LARGEST_ASKED / LARGEST_STEP;

    __malloc_lock(_REENT);
    while (low < high) {
        unsigned int middle = (low + high + 1) / 2;
        void *block = malloc(middle * LARGEST_STEP);
        if (block != NULL) {
            free(block);
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    __malloc_unlock(_REENT);
    return low * LARGEST_STEP;
}
