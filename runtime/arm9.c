// What the Rust standard library needs on this console, and the C library does not have.
#include <errno.h>
#include <malloc.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include <dswifi9.h>
#include <fat.h>
#include <filesystem.h>
#include <nds.h>
#include <netdb.h>
#include <netinet/in.h>
#include <sys/iosupport.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <unistd.h>

// ---- Log -----------------------------------------------------------------------------

// Emulators print the text whose address is written here. On the console it does nothing.
void runtime_log(const char* text) {
    *(vu32*)0x04FFFA10 = (u32)text;
}

// The end of the log, for the screen that a failure leaves.
static char recent[512];

static void remember(const char* text, size_t len) {
    size_t kept = strlen(recent), room = sizeof recent - 1;
    if (len > room) text += len - room, len = room;
    size_t excess = kept + len > room ? kept + len - room : 0;
    memmove(recent, recent + excess, kept - excess);
    memcpy(recent + kept - excess, text, len);
    recent[kept - excess + len] = 0;
}

static ssize_t log_write(struct _reent* r, void* fd, const char* text, size_t len) {
    static char line[512];
    remember(text, len);
    for (size_t done = 0; done < len;) {
        size_t n = len - done < sizeof line - 1 ? len - done : sizeof line - 1;
        memcpy(line, text + done, n);
        line[n] = 0;
        runtime_log(line);
        done += n;
    }
    return len;
}

// `println!` and `eprintln!` go to the log.
static const devoptab_t log_device = {.name = "log", .write_r = log_write};

// ---- Failures ------------------------------------------------------------------------

static char failure[768];

MK_NORETURN static void stop(void) {
    runtime_log(failure);
    runtime_log("\n@@ END\n");
    // The application may have set up the screens in any way: start again from nothing.
    consoleDemoInit();
    iprintf("%s\n%s\n\nHold the power button.", recent, failure);
    for (;;) {
    }
}

static void exception(ExcptContext* context, unsigned flags) {
    const u32* r = (const u32*)context;
    int n = sniprintf(failure, sizeof failure, "@@ EXCEPTION %x", flags);
    for (unsigned i = 0; i < sizeof *context / 4 && n < (int)sizeof failure - 20; i++) {
        n += sniprintf(failure + n, sizeof failure - n, " %u:%08lx", i, r[i]);
    }
    stop();
}

MK_NORETURN void __wrap_abort(void) {
    sniprintf(failure, sizeof failure, "@@ ABORT %p", __builtin_return_address(0));
    stop();
}

// ---- Start ---------------------------------------------------------------------------

// Returns true if there is a card. It is `sd:/` on the console, `fat:/` in an emulator.
bool runtime_start(void) {
    setExceptionHandler(exception);
    tickInit(); // Otherwise the time stands still until something waits.
    devoptab_list[STD_OUT] = &log_device;
    devoptab_list[STD_ERR] = &log_device;
    return fatInitDefault();
}

void runtime_entropy(const void* data, size_t len);

// Connects to the network set up in the console. Blocks for up to some seconds.
bool runtime_network(void) {
    bool is_connected = Wifi_InitDefault(WFC_CONNECT);
    // How long it took, the address of this console and the strength of the signal.
    struct {
        u64 ticks;
        EnvExtraInfo wifi;
    } seed = {tickGetCount(), *g_envExtraInfo};
    runtime_entropy(&seed, sizeof seed);
    return is_connected;
}

// Restarts the console, for Unlaunch to start what the block of 1 KB says: see
// src/autoload.rs. Close every file first. Returns only without the DSi mode.
bool runtime_launch(const void* block) {
    const size_t len = 0x400;
    void* area = (void*)MM_ENV_TWL_AUTOLOAD_EXT;
    if (!systemIsTwlMode()) {
        return false;
    }
    memcpy(area, block, len);
    armDCacheFlush(area, len);
    pmClearResetJumpTarget();
    exit(0); // Without a jump target, the system library resets a DSi.
}

// ---- Permissions of files ------------------------------------------------------------

// A card has none. Without an answer, `std::fs::copy` gives up and leaves an empty file, since it
// sets those of the original before it copies anything.
int __wrap_fchmod(int file, mode_t mode) { return 0; }

// ---- Dates of files ------------------------------------------------------------------

// When a file was changed, in Unix seconds. `conchiglia-core` asks for it with the name that it
// has on the 3DS, since the standard library knows no dates for this family of consoles.
int archive_getmtime(const char* path, u64* seconds) {
    struct stat info;
    if (stat(path, &info) != 0) return -1;
    *seconds = info.st_mtime;
    return 0;
}

// ---- Short file names ----------------------------------------------------------------

// The data of the device in libfat, and what FatFs inside it tells about a file. Neither has a
// public header: check them against its sources after an update.
struct volume {
    _LOCK_T lock;
    void* disc;
    u32 first_sector;
    u32 fs[];
};
struct file_info {
    u32 len, cluster;
    u16 date, time;
    u8 attributes;
    char short_name[13], name[256];
};
int f_stat(void* fs, const char* path, struct file_info* out);

// The 8.3 name of the last part of a path that exists. DSi games know no other names.
bool runtime_short_name(const char* path, char out[13]) {
    static struct file_info info;
    const devoptab_t* device = GetDeviceOpTab(path);
    const char* colon = strchr(path, ':');
    if (!device || !device->deviceData || !colon) return false;
    struct volume* volume = device->deviceData;
    if (f_stat(volume->fs, colon + 1, &info) != 0) return false;
    // Without a short name of its own, the name is already short.
    strlcpy(out, info.short_name[0] ? info.short_name : info.name, 13);
    return true;
}

// ---- Screens and buttons -------------------------------------------------------------

static u16* video[2];

// Both screens show 256 x 192 pixels of 15 bits: see `runtime_show`.
void runtime_screens(void) {
    videoSetMode(MODE_5_2D);
    videoSetModeSub(MODE_5_2D);
    vramSetBankA(VRAM_A_MAIN_BG);
    vramSetBankC(VRAM_C_SUB_BG);
    lcdMainOnTop();
    video[0] = bgGetGfxPtr(bgInit(3, BgType_Bmp16, BgSize_B16_256x256, 0, 0));
    video[1] = bgGetGfxPtr(bgInitSub(3, BgType_Bmp16, BgSize_B16_256x256, 0, 0));
}

// Waits for the next frame, and shows what is not null. A pixel is 0x8000 | blue << 10 |
// green << 5 | red. The buffers have to be aligned to 32 bytes.
void runtime_show(const u16* top, const u16* bottom) {
    const u16* from[2] = {top, bottom};
    threadWaitForVBlank();
    for (int i = 0; i < 2; i++) {
        if (from[i]) {
            armDCacheFlush((void*)from[i], 256 * 192 * 2);
            dmaCopyWords(3, from[i], video[i], 256 * 192 * 2);
        }
    }
}

struct runtime_input {
    u32 held, pressed, repeated; // As the bits KEY_* of libnds.
    u16 x, y;                    // The stylus, if KEY_TOUCH is held.
    u8 battery;                  // From 0 to 15. Bit 7: it is charging.
    bool is_closing;             // The power button: save and leave within one second.
};

// Once for every frame.
void runtime_input(struct runtime_input* out) {
    scanKeys();
    touchPosition touch;
    touchRead(&touch);
    *out = (struct runtime_input){
        .held = keysHeld(),
        .pressed = keysDown(),
        .repeated = keysDownRepeat(),
        .x = touch.px,
        .y = touch.py,
        .battery = pmGetBatteryState(),
        .is_closing = !pmMainLoop(),
    };
    if (out->pressed || out->held & KEY_TOUCH) {
        // Nobody presses twice at the same moment.
        struct {
            u64 ticks;
            u32 pressed;
            touchPosition touch;
        } seed = {tickGetCount(), out->pressed, touch};
        runtime_entropy(&seed, sizeof seed);
    }
}

// The language of the console: 0 Japanese, 1 English, 2 French, 3 German, 4 Italian, 5 Spanish.
u8 runtime_language(void) { return PersonalData->language; }

// Plays IMA ADPCM samples of a single channel, with the initial state in the first four bytes.
// They must be aligned to four bytes, and stay in memory.
void runtime_sound(const void* samples, u32 size, u16 rate) {
    // Not `soundPlaySample` of libnds: at the start, it waits for a microphone that the
    // program for the ARM7 does not serve.
    static bool is_ready;
    if (!is_ready) {
        soundInit();
        soundPowerOn();
        is_ready = true;
    }
    armDCacheFlush((void*)samples, size);
    soundSynchronize(); // Which channels are still playing.
    unsigned free = ~soundGetActiveChannels() & 0xFF;
    if (free) {
        soundPreparePcm(__builtin_ctz(free) | SOUND_START, 0x7F0, 64, soundTimerFromHz(rate),
                        SoundMode_OneShot, SoundFmt_ImaAdpcm, samples, 0, size / 4);
    }
}

// ---- Atomics -------------------------------------------------------------------------

// One processor without atomic instructions: no interrupts in the meantime is enough.
#define CAS(N, T)                                                                          \
    T __sync_val_compare_and_swap_##N(volatile T* p, T expected, T value) {                \
        ArmIrqState s = armIrqLockByPsr();                                                 \
        T old = *p;                                                                        \
        if (old == expected) *p = value;                                                   \
        armIrqUnlockByPsr(s);                                                              \
        return old;                                                                        \
    }
#define RMW(name, N, T, result)                                                            \
    T __sync_##name##_##N(volatile T* p, T v) {                                            \
        ArmIrqState s = armIrqLockByPsr();                                                 \
        T old = *p;                                                                        \
        *p = (result);                                                                     \
        armIrqUnlockByPsr(s);                                                              \
        return old;                                                                        \
    }
#define ATOMICS(N, T, S)                                                                   \
    CAS(N, T)                                                                              \
    RMW(lock_test_and_set, N, T, v)                                                        \
    RMW(fetch_and_add, N, T, old + v)                                                      \
    RMW(fetch_and_sub, N, T, old - v)                                                      \
    RMW(fetch_and_and, N, T, old & v)                                                      \
    RMW(fetch_and_or, N, T, old | v)                                                       \
    RMW(fetch_and_xor, N, T, old ^ v)                                                      \
    RMW(fetch_and_nand, N, T, ~(old & v))                                                  \
    RMW(fetch_and_max, N, T, (S)old > (S)v ? old : v)                                      \
    RMW(fetch_and_min, N, T, (S)old < (S)v ? old : v)                                      \
    RMW(fetch_and_umax, N, T, old > v ? old : v)                                           \
    RMW(fetch_and_umin, N, T, old < v ? old : v)
ATOMICS(1, u8, s8)
ATOMICS(2, u16, s16)
ATOMICS(4, u32, s32)

void __sync_synchronize(void) {
    __asm__ volatile("" ::: "memory");
}

// ---- Threads -------------------------------------------------------------------------

#define KEYS 16
static void (*key_ends[KEYS])(void*);
static u32 keys_taken;
static __thread const void* key_values[KEYS];

int __wrap_pthread_key_create(pthread_key_t* key, void (*end)(void*)) {
    for (unsigned i = 1; i < KEYS; i++) {
        if (!(keys_taken & BIT(i))) {
            keys_taken |= BIT(i);
            key_ends[i] = end;
            *key = i;
            return 0;
        }
    }
    return EAGAIN;
}

int __wrap_pthread_key_delete(pthread_key_t key) {
    keys_taken &= ~BIT(key);
    key_ends[key] = NULL;
    return 0;
}

int __wrap_pthread_setspecific(pthread_key_t key, const void* value) {
    key_values[key] = value;
    return 0;
}

void* __wrap_pthread_getspecific(pthread_key_t key) {
    return (void*)key_values[key];
}

// The system library gives a new thread a copy of what the main thread has now in its own
// storage, instead of the first values. They are kept here before anything changes them.
extern struct {
    void* start;
    u32 total, load;
} __tls_info;
static u32 first_values[256];

__attribute__((constructor)) static void keep_first_values(void) {
    memcpy(first_values, __tls_info.start, __tls_info.load);
}

struct thread_start {
    void* (*run)(void*);
    void* argument;
};

static void* thread_begin(void* argument) {
    memcpy((char*)__builtin_thread_pointer() + 8, first_values, __tls_info.load);
    struct thread_start start = *(struct thread_start*)argument;
    free(argument);
    void* result = start.run(start.argument);
    for (int round = 0; round < 4; round++) {
        for (unsigned i = 1; i < KEYS; i++) {
            void* value = (void*)key_values[i];
            key_values[i] = NULL;
            if (value && key_ends[i]) key_ends[i](value);
        }
    }
    return result;
}

// Threads that nobody waits for. The system library does not know them, and would never give
// back the memory of their stacks: it is taken back here when they have finished.
static struct detached {
    pthread_t thread;
    struct detached* next;
}* detached;
static Mutex detached_lock;

static void free_finished_threads(void) {
    mutexLock(&detached_lock);
    for (struct detached** at = &detached; *at;) {
        struct detached* this = *at;
        if (((Thread*)this->thread)->status == ThrStatus_Finished) {
            pthread_join(this->thread, NULL); // Does not wait any more.
            *at = this->next;
            free(this);
        } else {
            at = &this->next;
        }
    }
    mutexUnlock(&detached_lock);
}

int __wrap_pthread_detach(pthread_t thread) {
    struct detached* this = malloc(sizeof *this);
    if (!this) return ENOMEM;
    mutexLock(&detached_lock);
    *this = (struct detached){thread, detached};
    detached = this;
    mutexUnlock(&detached_lock);
    return 0;
}

int __real_pthread_create(pthread_t*, const pthread_attr_t*, void* (*)(void*), void*);
int __wrap_pthread_create(pthread_t* thread, const pthread_attr_t* attributes,
                          void* (*run)(void*), void* argument) {
    free_finished_threads();
    struct thread_start* start = malloc(sizeof *start);
    if (!start) return ENOMEM;
    *start = (struct thread_start){run, argument};
    int error = __real_pthread_create(thread, attributes, thread_begin, start);
    if (error) free(start);
    return error;
}

// Gives the calling thread the priority of the main one. New threads have the lowest.
void runtime_raise_priority(void) {
    threadSetPrio(threadGetSelf(), MAIN_THREAD_PRIO);
}

// ---- Locks and signals ---------------------------------------------------------------

// Zeroed memory is a free lock, as the constants of the `libc` crate need.
int __wrap_pthread_mutex_init(void* mutex, const void* attributes) {
    *(Mutex*)mutex = (Mutex){0};
    return 0;
}
int __wrap_pthread_mutex_destroy(void* mutex) { return 0; }
int __wrap_pthread_mutex_lock(void* mutex) {
    mutexLock(mutex);
    return 0;
}
int __wrap_pthread_mutex_trylock(void* mutex) { return mutexTryLock(mutex) ? 0 : EBUSY; }
int __wrap_pthread_mutex_unlock(void* mutex) {
    mutexUnlock(mutex);
    return 0;
}
int __wrap_pthread_cond_init(void* cond, const void* attributes) { return 0; }
int __wrap_pthread_cond_destroy(void* cond) { return 0; }
int __wrap_pthread_cond_signal(void* cond) {
    condvarSignal(cond);
    return 0;
}
int __wrap_pthread_cond_broadcast(void* cond) {
    condvarBroadcast(cond);
    return 0;
}
int __wrap_pthread_cond_wait(void* cond, void* mutex) {
    condvarWait(cond, mutex);
    return 0;
}

struct limit {
    TickTask task; // First: the callback gets its address.
    void* cond;
    volatile bool is_over;
};

static void on_limit(TickTask* task) {
    struct limit* limit = (struct limit*)task;
    limit->is_over = true;
    condvarBroadcast(limit->cond);
}

int __wrap_pthread_cond_timedwait(void* cond, void* mutex, const struct timespec* end) {
    struct timespec now;
    clock_gettime(CLOCK_REALTIME, &now);
    s64 us = ((s64)end->tv_sec - now.tv_sec) * 1000000 + (end->tv_nsec - now.tv_nsec) / 1000;
    if (us <= 0) return ETIMEDOUT;
    bool is_cut = us > 60000000; // The timer does not count further. Waking early is allowed.
    struct limit limit = {.cond = cond};
    ArmIrqState s = armIrqLockByPsr();
    tickTaskStart(&limit.task, on_limit, ticksFromUsec(is_cut ? 60000000 : (u32)us), 0);
    condvarWait(cond, mutex);
    tickTaskStop(&limit.task);
    armIrqUnlockByPsr(s);
    return limit.is_over && !is_cut ? ETIMEDOUT : 0;
}

// ---- Clock ---------------------------------------------------------------------------

int clock_gettime(clockid_t which, struct timespec* out) {
    static time_t start; // When the counter was zero. The clock alone only has seconds.
    u64 ticks = tickGetCount();
    time_t seconds = ticks / TICK_FREQ;
    if (!start) start = time(NULL) - seconds;
    out->tv_sec = seconds + (which == CLOCK_REALTIME ? start : 0);
    out->tv_nsec = (ticks % TICK_FREQ) * 1000000000ULL / TICK_FREQ;
    return 0;
}

// ---- Random numbers ------------------------------------------------------------------

// ChaCha20 over a pool of 32 bytes. The console has no source of its own: `runtime_input` adds
// the moment of each press, and `runtime_network` what it knows of the Wi-Fi. The application
// adds what it kept from the last time, with `runtime_entropy`, before it connects to anything.
static u32 pool[8];
static Mutex pool_lock;

#define ROTATE(x, n) (((x) << (n)) | ((x) >> (32 - (n))))
#define QUARTER(a, b, c, d)                                                                \
    a += b, d = ROTATE(d ^ a, 16), c += d, b = ROTATE(b ^ c, 12), a += b,                  \
        d = ROTATE(d ^ a, 8), c += d, b = ROTATE(b ^ c, 7)

static void chacha(u32 out[16], u32 counter) {
    u32 in[16] = {0x61707865, 0x3320646e, 0x79622d32, 0x6b206574};
    memcpy(in + 4, pool, sizeof pool);
    in[12] = counter;
    memcpy(out, in, sizeof in);
    for (int i = 0; i < 10; i++) {
        QUARTER(out[0], out[4], out[8], out[12]);
        QUARTER(out[1], out[5], out[9], out[13]);
        QUARTER(out[2], out[6], out[10], out[14]);
        QUARTER(out[3], out[7], out[11], out[15]);
        QUARTER(out[0], out[5], out[10], out[15]);
        QUARTER(out[1], out[6], out[11], out[12]);
        QUARTER(out[2], out[7], out[8], out[13]);
        QUARTER(out[3], out[4], out[9], out[14]);
    }
    for (int i = 0; i < 16; i++) out[i] += in[i];
}

void runtime_entropy(const void* data, size_t len) {
    const u8* bytes = data;
    u32 block[16];
    mutexLock(&pool_lock);
    do {
        size_t n = len < sizeof pool ? len : sizeof pool;
        for (size_t i = 0; i < n; i++) ((u8*)pool)[i] ^= bytes[i];
        chacha(block, (u32)tickGetCount());
        memcpy(pool, block, sizeof pool);
        bytes += n;
        len -= n;
    } while (len);
    mutexUnlock(&pool_lock);
}

ssize_t getrandom(void* out, size_t len, unsigned flags) {
    u32 block[16];
    mutexLock(&pool_lock);
    for (size_t done = 0; done < len;) {
        chacha(block, (u32)tickGetCount());
        memcpy(pool, block, sizeof pool); // Earlier numbers cannot be worked out from it.
        size_t n = len - done < 32 ? len - done : 32;
        memcpy((u8*)out + done, block + 8, n);
        done += n;
    }
    mutexUnlock(&pool_lock);
    return len;
}

// ---- Connections ---------------------------------------------------------------------

// The Wi-Fi library numbers its connections 1, 2, 3, which are also the numbers of the log
// and of the files: closing or writing to one would reach another. Here each becomes a file
// of a device of its own, so that `close`, `read` and `write` work on it as well.
int __real_socket(int, int, int);
int __real_accept(int, struct sockaddr*, socklen_t*);
int __real_closesocket(int);
ssize_t __real_send(int, const void*, size_t, int);
ssize_t __real_recv(int, void*, size_t, int);
int __real_ioctl(int, int, ...);

static int net_close(struct _reent* r, void* at) { return __real_closesocket(*(int*)at); }
static ssize_t net_write(struct _reent* r, void* at, const char* data, size_t len) {
    return __real_send(*(int*)at, data, len, 0);
}
static ssize_t net_read(struct _reent* r, void* at, char* data, size_t len) {
    return __real_recv(*(int*)at, data, len, 0);
}
static const devoptab_t net_device = {
    .name = "net",
    .structSize = sizeof(int),
    .close_r = net_close,
    .write_r = net_write,
    .read_r = net_read,
};
static int net_index = -1;

static int file_of(int connection) {
    if (connection < 0) return connection;
    if (net_index < 0) net_index = AddDevice(&net_device);
    int fd = net_index < 0 ? -1 : __alloc_handle(net_index);
    if (fd < 0) {
        __real_closesocket(connection);
        errno = EMFILE;
        return -1;
    }
    __handle* handle = __get_handle(fd);
    handle->fileStruct = (char*)handle + sizeof(__handle);
    *(int*)handle->fileStruct = connection;
    return fd;
}

// Zero is no connection: the library refuses it.
static int connection_of(int fd) {
    __handle* handle = fd < 0 ? NULL : __get_handle(fd);
    return handle && (int)handle->device == net_index ? *(int*)handle->fileStruct : 0;
}

int __wrap_socket(int domain, int type, int protocol) {
    return file_of(__real_socket(domain, type, protocol));
}
int __wrap_accept(int fd, struct sockaddr* address, socklen_t* len) {
    return file_of(__real_accept(connection_of(fd), address, len));
}
int __wrap_closesocket(int fd) { return close(fd); }
ssize_t __wrap_send(int fd, const void* data, size_t len, int flags) {
    return __real_send(connection_of(fd), data, len, flags);
}
ssize_t __wrap_recv(int fd, void* data, size_t len, int flags) {
    return __real_recv(connection_of(fd), data, len, flags);
}
int __wrap_ioctl(int fd, int request, void* value) {
    return __real_ioctl(connection_of(fd), request, value);
}
#define ON_CONNECTION(type, name, parameters, ...)                                         \
    type __real_##name parameters;                                                         \
    type __wrap_##name parameters {                                                        \
        fd = connection_of(fd);                                                            \
        return __real_##name(__VA_ARGS__);                                                 \
    }
ON_CONNECTION(int, connect, (int fd, const struct sockaddr* a, socklen_t n), fd, a, n)
ON_CONNECTION(int, bind, (int fd, const struct sockaddr* a, socklen_t n), fd, a, n)
ON_CONNECTION(int, listen, (int fd, int n), fd, n)
ON_CONNECTION(int, shutdown, (int fd, int how), fd, how)
ON_CONNECTION(int, getpeername, (int fd, struct sockaddr* a, socklen_t* n), fd, a, n)
ON_CONNECTION(int, getsockname, (int fd, struct sockaddr* a, socklen_t* n), fd, a, n)
ON_CONNECTION(int, getsockopt, (int fd, int l, int o, void* v, socklen_t* n), fd, l, o, v, n)
ON_CONNECTION(int, setsockopt, (int fd, int l, int o, const void* v, socklen_t n), fd, l, o, v, n)
ON_CONNECTION(ssize_t, recvfrom,
              (int fd, void* d, size_t s, int f, struct sockaddr* a, socklen_t* n),
              fd, d, s, f, a, n)
ON_CONNECTION(ssize_t, sendto,
              (int fd, const void* d, size_t s, int f, const struct sockaddr* a, socklen_t n),
              fd, d, s, f, a, n)

// ---- Names of the network ------------------------------------------------------------

// As the `libc` crate declares it.
struct info {
    int flags, family, type, protocol;
    socklen_t len;
    char* name;
    struct sockaddr* address;
    struct info* next;
};

void freeaddrinfo(struct info* info) { free(info); }
const char* gai_strerror(int error) { return "name not found"; }

int getaddrinfo(const char* host, const char* service, const struct info* hints,
                struct info** out) {
    struct hostent* found = gethostbyname(host);
    if (!found || !found->h_addr_list[0]) return 1;
    struct info* info = calloc(1, sizeof *info + sizeof(struct sockaddr_in));
    if (!info) return 1;
    struct sockaddr_in* address = (struct sockaddr_in*)(info + 1);
    address->sin_family = AF_INET;
    memcpy(&address->sin_addr, found->h_addr_list[0], 4);
    info->family = AF_INET;
    info->type = SOCK_STREAM;
    info->len = sizeof *address;
    info->address = (struct sockaddr*)address;
    *out = info;
    return 0;
}
