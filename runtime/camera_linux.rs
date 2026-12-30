//! The computer's camera on Linux, read through the kernel's own interface (Video4Linux2). The crate that does it on Windows needs libclang
//! to build its Linux half. scripts/linux/edits.py makes this a module of the port's camera.rs

use std::ffi::{c_int, c_ulong, c_void};
use std::fs::{File, OpenOptions};
use std::io::{Error, ErrorKind};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicBool, Ordering};

/// how a camera sends its pixels, by the names camera.rs knows them
#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameFormat {
    YUYV,
    NV12,
    MJPEG,
    RAWRGB,
    RAWBGR,
    GRAY,
}

/// the kernel's names of them, the ones that take the least work first
const FORMATS: [(FrameFormat, [u8; 4]); 6] = [
    (FrameFormat::YUYV, *b"YUYV"),
    (FrameFormat::NV12, *b"NV12"),
    (FrameFormat::MJPEG, *b"MJPG"),
    (FrameFormat::RAWRGB, *b"RGB3"),
    (FrameFormat::RAWBGR, *b"BGR3"),
    (FrameFormat::GRAY, *b"GREY"),
];
/// the console's cameras are VGA
const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;
const RATE: u32 = 30;

// linux/videodev2.h, the numbers and sizes of 64-bit systems (scripts/linux/camera_test/check.c compares them with the header)
const QUERYCAP: c_ulong = 0x8068_5600;
const S_FMT: c_ulong = 0xC0D0_5605;
const REQBUFS: c_ulong = 0xC014_5608;
const QUERYBUF: c_ulong = 0xC058_5609;
const QBUF: c_ulong = 0xC058_560F;
const DQBUF: c_ulong = 0xC058_5611;
const STREAMON: c_ulong = 0x4004_5612;
const STREAMOFF: c_ulong = 0x4004_5613;
const S_PARM: c_ulong = 0xC0CC_5616;
const VIDEO_CAPTURE: u32 = 1; // as a buffer's type, and as what a device can do
const STREAMING: u32 = 0x0400_0000;
const DEVICE_CAPS: u32 = 0x8000_0000;
const MMAP: u32 = 1;
const BUFFER_ERROR: u32 = 0x40;

/// v4l2_capability
#[repr(C)]
#[derive(Default)]
struct Capability {
    names: [[u32; 4]; 5],
    version: u32,
    capabilities: u32,
    device_caps: u32,
    reserved: [u32; 3],
}

/// v4l2_format with its v4l2_pix_format, the rest of the union unused
#[repr(C)]
struct Format {
    kind: u32,
    gap: u32,
    width: u32,
    height: u32,
    pixels: [u8; 4],
    field: u32,
    bytes_per_line: u32,
    size: u32,
    rest: [u32; 44],
}

/// v4l2_requestbuffers
#[repr(C)]
struct Request {
    count: u32,
    kind: u32,
    memory: u32,
    rest: [u32; 2],
}

/// v4l2_buffer
#[repr(C)]
#[derive(Default)]
struct Buffer {
    index: u32,
    kind: u32,
    used: u32,
    flags: u32,
    field: u32,
    gap: u32,
    time: [u64; 4],
    sequence: u32,
    memory: u32,
    offset: u64,
    length: u32,
    rest: [u32; 3],
}

/// v4l2_streamparm with its v4l2_captureparm
#[repr(C)]
struct Rate {
    kind: u32,
    capability: u32,
    mode: u32,
    numerator: u32,
    denominator: u32,
    rest: [u32; 46],
}

const _: () = assert!(
    size_of::<Capability>() == 104 && size_of::<Format>() == 208 && size_of::<Request>() == 20 && size_of::<Buffer>() == 88 && size_of::<Rate>() == 204
);

/// asks the driver for something, again when a signal came between
fn ask<T>(camera: &File, what: c_ulong, value: &mut T) -> Result<(), Error> {
    loop {
        // SAFETY: each request is used with the struct of its own size, which the request's number has in it
        if unsafe { libc::ioctl(camera.as_raw_fd(), what as _, std::ptr::from_mut(value)) } != -1 {
            return Ok(());
        }
        let error = Error::last_os_error();
        if error.kind() != ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// what the driver took, which can be another size or format than asked for
fn set_format(camera: &File, pixels: [u8; 4]) -> Result<Format, Error> {
    let mut format =
        Format { kind: VIDEO_CAPTURE, gap: 0, width: WIDTH, height: HEIGHT, pixels, field: 0, bytes_per_line: 0, size: 0, rest: [0; 44] };
    ask(camera, S_FMT, &mut format)?;
    Ok(format)
}

/// the first camera there is. One camera can have several devices, not all of them give pictures
fn open() -> Result<File, String> {
    let mut problem = "there is none".to_owned();
    for number in 0..64 {
        let path = format!("/dev/video{number}");
        let camera = match OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(&path) {
            Ok(camera) => camera,
            Err(error) => {
                if error.kind() != ErrorKind::NotFound {
                    problem = format!("{path}: {error}");
                }
                continue;
            }
        };
        let mut can = Capability::default();
        if ask(&camera, QUERYCAP, &mut can).is_ok() {
            let can = if can.capabilities & DEVICE_CAPS != 0 { can.device_caps } else { can.capabilities };
            if can & VIDEO_CAPTURE != 0 && can & STREAMING != 0 {
                return Ok(camera);
            }
        }
    }
    Err(problem)
}

/// a buffer of the driver's
struct Mapped {
    start: *mut c_void,
    length: usize,
}

impl Drop for Mapped {
    fn drop(&mut self) {
        // SAFETY: mapped in `stream`, and nothing reads it after this
        unsafe { libc::munmap(self.start, self.length) };
    }
}

/// the rows without what the driver leaves between them
fn without_gaps(bytes: &[u8], row: usize, stride: usize, rows: usize) -> Option<Vec<u8>> {
    let mut packed = Vec::with_capacity(row * rows);
    for line in 0..rows {
        packed.extend_from_slice(bytes.get(line * stride..line * stride + row)?);
    }
    Some(packed)
}

/// Gives the camera's pictures to `show` (bytes, format, width, height) for as long as `running` says
pub fn stream(running: &AtomicBool, mut show: impl FnMut(&[u8], FrameFormat, u32, u32)) -> Result<(), String> {
    let text = |error: Error| error.to_string();
    let camera = open()?;
    // the size nearest VGA, then the format with the least work
    let (_, _, format, name) = FORMATS
        .iter()
        .enumerate()
        .filter_map(|(rank, &(format, name))| {
            let taken = set_format(&camera, name).ok().filter(|taken| taken.pixels == name)?;
            Some((taken.width.abs_diff(WIDTH) + taken.height.abs_diff(HEIGHT), rank, format, name))
        })
        .min_by_key(|&(distance, rank, ..)| (distance, rank))
        .ok_or("it has no format that can be read here")?;
    let taken = set_format(&camera, name).map_err(text)?;
    let (width, height, stride) = (taken.width, taken.height, taken.bytes_per_line as usize);
    // not every camera lets its rate be set
    let _ = ask(&camera, S_PARM, &mut Rate { kind: VIDEO_CAPTURE, capability: 0, mode: 0, numerator: 1, denominator: RATE, rest: [0; 46] });

    let mut request = Request { count: 4, kind: VIDEO_CAPTURE, memory: MMAP, rest: [0; 2] };
    ask(&camera, REQBUFS, &mut request).map_err(text)?;
    let buffer = |index| Buffer { index, kind: VIDEO_CAPTURE, memory: MMAP, ..Buffer::default() };
    let mut buffers = Vec::new();
    for index in 0..request.count {
        let mut place = buffer(index);
        ask(&camera, QUERYBUF, &mut place).map_err(text)?;
        let length = place.length as usize;
        // SAFETY: a new mapping of the buffer the driver named, which `Mapped` ends
        let start = unsafe {
            libc::mmap(std::ptr::null_mut(), length, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, camera.as_raw_fd(), place.offset as _)
        };
        if start == libc::MAP_FAILED {
            return Err(text(Error::last_os_error()));
        }
        buffers.push(Mapped { start, length });
        ask(&camera, QBUF, &mut place).map_err(text)?;
    }
    let mut kind = VIDEO_CAPTURE as c_int;
    ask(&camera, STREAMON, &mut kind).map_err(text)?;
    log::info!("the camera is on, {format:?} {width}x{height}");

    let mut silent = 0;
    let result = loop {
        if !running.load(Ordering::Relaxed) {
            break Ok(());
        }
        let mut waited = libc::pollfd { fd: camera.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one pollfd, as told. Half a second, so that the end is seen
        let ready = unsafe { libc::poll(&mut waited, 1, 500) };
        if ready <= 0 {
            silent += 1;
            if silent == 20 {
                break Err("it sends nothing".to_owned());
            }
            continue;
        }
        let mut frame = buffer(0);
        match ask(&camera, DQBUF, &mut frame) {
            Err(error) if error.kind() == ErrorKind::WouldBlock => continue,
            Err(error) => break Err(text(error)), // unplugged
            Ok(()) => silent = 0,
        }
        let Some(mapped) = buffers.get(frame.index as usize) else { break Err("it names a buffer that isn't there".to_owned()) };
        if frame.flags & BUFFER_ERROR == 0 {
            // SAFETY: the buffer is ours until it is given back below, and never longer than it was mapped
            let bytes = unsafe { std::slice::from_raw_parts(mapped.start.cast::<u8>(), (frame.used as usize).min(mapped.length)) };
            let (row, rows) = match format {
                FrameFormat::YUYV => (width as usize * 2, height as usize),
                FrameFormat::NV12 => (width as usize, height as usize * 3 / 2),
                FrameFormat::RAWRGB | FrameFormat::RAWBGR => (width as usize * 3, height as usize),
                FrameFormat::GRAY => (width as usize, height as usize),
                FrameFormat::MJPEG => (0, 0),
            };
            if row != 0 && stride > row {
                if let Some(packed) = without_gaps(bytes, row, stride, rows) {
                    show(&packed, format, width, height);
                }
            } else {
                show(bytes, format, width, height);
            }
        }
        if let Err(error) = ask(&camera, QBUF, &mut frame) {
            break Err(text(error));
        }
    };
    let _ = ask(&camera, STREAMOFF, &mut kind);
    result
}
