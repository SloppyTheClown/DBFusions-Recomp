//! Reads ten pictures and says what they are. With the word "fake" it also compares them with what fake_camera.c sends
#[path = "../../../../runtime/camera_linux.rs"]
mod camera_linux;

use std::sync::atomic::{AtomicBool, Ordering};

fn main() {
    let fake = std::env::args().any(|word| word == "fake");
    let (running, mut count) = (AtomicBool::new(true), 0u32);
    let result = camera_linux::stream(&running, |bytes, format, width, height| {
        count += 1;
        println!("{count}: {format:?} {width}x{height}, {} bytes", bytes.len());
        if fake {
            // each row starts with its number, and nothing of the gaps between the rows is left
            assert_eq!((format, width, height, bytes.len()), (camera_linux::FrameFormat::YUYV, 640, 480, 640 * 480 * 2));
            assert!(bytes.chunks(1280).enumerate().all(|(row, line)| line[0] == row as u8 && line[1..].iter().all(|&byte| byte == 7)));
        }
        if count == 10 {
            running.store(false, Ordering::Relaxed);
        }
    });
    println!("{result:?}");
    std::process::exit(i32::from(result.is_err() || count != 10));
}
