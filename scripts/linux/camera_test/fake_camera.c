/* A camera that isn't there: LD_PRELOAD=fake_camera.so makes /dev/video1 one (and /dev/video0 a device without pictures, as many cameras have).
   YUYV 640x480 with 64 bytes between the rows, each row starts with its number. Uses the kernel's own structs. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/videodev2.h>
#include <poll.h>
#include <stdarg.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#define STRIDE (640 * 2 + 64)
#define SIZE (STRIDE * 480)
#define PLACE 0x100000
static int camera = -1, other = -1, streaming, waiting[8], first, count;

static int opened(const char *path) {
    if (!strcmp(path, "/dev/video0")) return other = memfd_create("other", 0);
    if (strcmp(path, "/dev/video1")) return -2;
    camera = memfd_create("camera", 0);
    other = -1;     /* closed by now, and its number may be the new one's */
    if (ftruncate(camera, 4 * PLACE)) return -1;
    return camera;
}
#define OPEN(name) int name(const char *path, int flags, ...) { \
    int made = opened(path); if (made != -2) return made; \
    va_list more; va_start(more, flags); int mode = va_arg(more, int); va_end(more); \
    return ((int (*)(const char *, int, ...))dlsym(RTLD_NEXT, #name))(path, flags, mode); }
OPEN(open)
OPEN(open64)

int poll(struct pollfd *fds, nfds_t n, int time) {
    if (n == 1 && camera >= 0 && fds->fd == camera) { usleep(20000); fds->revents = POLLIN; return streaming && count > 0; }
    return ((int (*)(struct pollfd *, nfds_t, int))dlsym(RTLD_NEXT, "poll"))(fds, n, time);
}

int ioctl(int file, unsigned long what, ...) {
    va_list more; va_start(more, what); void *value = va_arg(more, void *); va_end(more);
    if (file < 0 || (file != camera && file != other)) return ((int (*)(int, unsigned long, ...))dlsym(RTLD_NEXT, "ioctl"))(file, what, value);
    struct v4l2_buffer *buffer = value;
    switch ((unsigned)what) {
    case VIDIOC_QUERYCAP: {
        struct v4l2_capability *can = value;
        can->capabilities = V4L2_CAP_VIDEO_CAPTURE | V4L2_CAP_STREAMING | V4L2_CAP_DEVICE_CAPS;
        can->device_caps = file == other ? V4L2_CAP_META_CAPTURE | V4L2_CAP_STREAMING : V4L2_CAP_VIDEO_CAPTURE | V4L2_CAP_STREAMING;
        return 0; }
    case VIDIOC_S_FMT: {
        struct v4l2_format *format = value;
        format->fmt.pix.pixelformat = V4L2_PIX_FMT_YUYV;
        format->fmt.pix.width = 640; format->fmt.pix.height = 480; format->fmt.pix.bytesperline = STRIDE; format->fmt.pix.sizeimage = SIZE;
        return 0; }
    case VIDIOC_REQBUFS: ((struct v4l2_requestbuffers *)value)->count = 3; return 0;
    case VIDIOC_QUERYBUF: buffer->m.offset = buffer->index * PLACE; buffer->length = SIZE; return 0;
    case VIDIOC_QBUF: waiting[(first + count++) % 8] = buffer->index; return 0;
    case VIDIOC_DQBUF: {
        if (!count) { errno = EAGAIN; return -1; }
        buffer->index = waiting[first]; first = (first + 1) % 8; count--;
        buffer->bytesused = SIZE; buffer->flags = 0;
        static unsigned char row[STRIDE];
        for (int y = 0; y < 480; y++) {
            memset(row, 7, 1280); memset(row + 1280, 99, 64); row[0] = y;
            if (pwrite(camera, row, STRIDE, buffer->index * PLACE + y * STRIDE) != STRIDE) return -1;
        }
        return 0; }
    case VIDIOC_STREAMON: streaming = 1; return 0;
    case VIDIOC_STREAMOFF: streaming = 0; return 0;
    default: errno = EINVAL; return -1;
    }
}
