/* The numbers of runtime/camera_linux.rs against the kernel's header. Compiling it is the test:
     zig cc -target x86_64-linux-gnu -c check.c                                                    */
#include <linux/videodev2.h>
#include <stddef.h>
#define SAME(a, b) _Static_assert((a) == (b), #a)
SAME(VIDIOC_QUERYCAP, 0x80685600u); SAME(VIDIOC_S_FMT, 0xC0D05605u); SAME(VIDIOC_REQBUFS, 0xC0145608u); SAME(VIDIOC_QUERYBUF, 0xC0585609u);
SAME(VIDIOC_QBUF, 0xC058560Fu); SAME(VIDIOC_DQBUF, 0xC0585611u); SAME(VIDIOC_STREAMON, 0x40045612u); SAME(VIDIOC_STREAMOFF, 0x40045613u);
SAME(VIDIOC_S_PARM, 0xC0CC5616u);
SAME(V4L2_CAP_VIDEO_CAPTURE, 1); SAME(V4L2_BUF_TYPE_VIDEO_CAPTURE, 1); SAME(V4L2_CAP_STREAMING, 0x04000000); SAME(V4L2_CAP_DEVICE_CAPS, 0x80000000u);
SAME(V4L2_MEMORY_MMAP, 1); SAME(V4L2_BUF_FLAG_ERROR, 0x40);
SAME(offsetof(struct v4l2_capability, capabilities), 84); SAME(offsetof(struct v4l2_capability, device_caps), 88);
SAME(offsetof(struct v4l2_format, fmt.pix.width), 8); SAME(offsetof(struct v4l2_format, fmt.pix.pixelformat), 16);
SAME(offsetof(struct v4l2_format, fmt.pix.bytesperline), 24); SAME(offsetof(struct v4l2_format, fmt.pix.sizeimage), 28);
SAME(offsetof(struct v4l2_buffer, bytesused), 8); SAME(offsetof(struct v4l2_buffer, flags), 12); SAME(offsetof(struct v4l2_buffer, sequence), 56);
SAME(offsetof(struct v4l2_buffer, memory), 60); SAME(offsetof(struct v4l2_buffer, m.offset), 64); SAME(offsetof(struct v4l2_buffer, length), 72);
SAME(offsetof(struct v4l2_streamparm, parm.capture.timeperframe.numerator), 12);
SAME(V4L2_PIX_FMT_YUYV, v4l2_fourcc('Y', 'U', 'Y', 'V')); SAME(V4L2_PIX_FMT_NV12, v4l2_fourcc('N', 'V', '1', '2'));
SAME(V4L2_PIX_FMT_MJPEG, v4l2_fourcc('M', 'J', 'P', 'G')); SAME(V4L2_PIX_FMT_RGB24, v4l2_fourcc('R', 'G', 'B', '3'));
SAME(V4L2_PIX_FMT_BGR24, v4l2_fourcc('B', 'G', 'R', '3')); SAME(V4L2_PIX_FMT_GREY, v4l2_fourcc('G', 'R', 'E', 'Y'));
