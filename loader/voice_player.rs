//! Plays a line of a character's voice in the character editor: the voice's sound/<name>.awb in the game's DOF.cpk
//! (DOF_patch.cpk first) is an AFS2 archive, each entry a CWAV (the 3DS's sound format) with mono DSP-ADPCM sound.
//! The decoding is plain functions on bytes; VoicePlayer reads the game, picks a line and plays it on a thread.
//! Formats checked on sound/vce_gku_blk.awb of v2.2.0: 37 entries, the first has 8775 samples at 32728 Hz.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

// --- AFS2 ---

const AFS2_MAGIC: &[u8; 4] = b"AFS2";
/// the header: AFS2, a byte of the version, one of the size of an offset (4 or 2), one of the size of an id (2),
/// a u32 count of the entries at 8, the alignment (u16) at 0xC, a subkey (u16) at 0xE; then the ids, then count+1 offsets
const AFS2_COUNT_AT: usize = 8;
const AFS2_ALIGNMENT_AT: usize = 0xC;
const AFS2_IDS_AT: usize = 0x10;

fn le16(bytes: &[u8], at: usize) -> Result<u16, String> {
    let data = bytes.get(at..at + 2).ok_or("the sound file ends too soon")?;
    Ok(u16::from_le_bytes([data[0], data[1]]))
}

fn le32(bytes: &[u8], at: usize) -> Result<u32, String> {
    let data = bytes.get(at..at + 4).ok_or("the sound file ends too soon")?;
    Ok(u32::from_le_bytes([data[0], data[1], data[2], data[3]]))
}

/// the entries (the CWAVs) of an .awb
pub fn afs2_entries(awb: &[u8]) -> Result<Vec<&[u8]>, String> {
    if awb.get(..4) != Some(AFS2_MAGIC) {
        return Err("it is not an AFS2 sound archive".into());
    }
    let (offset_size, id_size) = (awb[5] as usize, awb[6] as usize);
    let count = le32(awb, AFS2_COUNT_AT)? as usize;
    let alignment = (le16(awb, AFS2_ALIGNMENT_AT)? as usize).max(1);
    if offset_size != 4 || id_size == 0 || count > 0x1_0000 {
        return Err("the sound archive is of a kind that isn't known".into());
    }
    let offsets_at = AFS2_IDS_AT + count * id_size;
    let offset = |index: usize| le32(awb, offsets_at + index * offset_size).map(|at| at as usize);
    let mut entries = Vec::with_capacity(count);
    for index in 0..count {
        // an entry starts at its offset made a multiple of the alignment and ends where the next one's offset is
        let start = offset(index)?.div_ceil(alignment) * alignment;
        let end = offset(index + 1)?;
        entries.push(awb.get(start..end).ok_or("an entry of the sound archive is outside of it")?);
    }
    Ok(entries)
}

// --- CWAV ---

/// a sound: mono, 16 bits
pub struct Sound {
    pub rate: u32,
    pub samples: Vec<i16>,
}

const CWAV_MAGIC: &[u8; 4] = b"CWAV";
/// the file header has the count of the blocks (u16) at 0x10 and after it a reference per block: type u16, 2 bytes of padding,
/// offset u32, size u32
const CWAV_BLOCKS_AT: usize = 0x10;
const CWAV_REFERENCE_SIZE: usize = 12;
const BLOCK_INFO: u16 = 0x7000;
const BLOCK_DATA: u16 = 0x7001;
/// in the INFO block: the encoding (2 is DSP-ADPCM), the sample rate, the count of the samples and the references to the
/// channels (their count first, the offsets are relative to it)
const INFO_ENCODING_AT: usize = 8;
const INFO_RATE_AT: usize = 0xC;
const INFO_SAMPLES_AT: usize = 0x14;
const INFO_CHANNELS_AT: usize = 0x1C;
const ENCODING_DSP_ADPCM: u8 = 2;
/// a reference: type u16, padding u16, offset u32
const REFERENCE_OFFSET: usize = 4;
/// a channel: the reference to its samples (their offset is relative to the DATA block's contents) and then the reference to its ADPCM
/// info (relative to the channel)
const CHANNEL_SAMPLES_AT: usize = 0;
const CHANNEL_ADPCM_AT: usize = 8;
/// the contents of a block start after its type and size
const BLOCK_HEADER: usize = 8;

/// decodes a CWAV that has one channel of DSP-ADPCM
pub fn decode_cwav(cwav: &[u8]) -> Result<Sound, String> {
    if cwav.get(..4) != Some(CWAV_MAGIC) {
        return Err("a line of the voice is not a CWAV".into());
    }
    let blocks = le16(cwav, CWAV_BLOCKS_AT)? as usize;
    let block = |wanted: u16| -> Result<usize, String> {
        for index in 0..blocks {
            let at = CWAV_BLOCKS_AT + 4 + index * CWAV_REFERENCE_SIZE;
            if le16(cwav, at)? == wanted {
                return Ok(le32(cwav, at + REFERENCE_OFFSET)? as usize);
            }
        }
        Err("the CWAV lacks a block".into())
    };
    let (info, data) = (block(BLOCK_INFO)?, block(BLOCK_DATA)?);
    if *cwav.get(info + INFO_ENCODING_AT).ok_or("the CWAV ends too soon")? != ENCODING_DSP_ADPCM {
        return Err("the line isn't DSP-ADPCM".into());
    }
    let rate = le32(cwav, info + INFO_RATE_AT)?;
    let count = le32(cwav, info + INFO_SAMPLES_AT)? as usize;
    if le32(cwav, info + INFO_CHANNELS_AT)? != 1 {
        return Err("the line isn't mono".into());
    }
    // the first channel's reference follows the count
    let channel = info + INFO_CHANNELS_AT + le32(cwav, info + INFO_CHANNELS_AT + 4 + REFERENCE_OFFSET)? as usize;
    let samples_at = data + BLOCK_HEADER + le32(cwav, channel + CHANNEL_SAMPLES_AT + REFERENCE_OFFSET)? as usize;
    let adpcm_at = channel + le32(cwav, channel + CHANNEL_ADPCM_AT + REFERENCE_OFFSET)? as usize;
    let mut coefficients = [0i16; 16];
    for (index, coefficient) in coefficients.iter_mut().enumerate() {
        *coefficient = le16(cwav, adpcm_at + index * 2)? as i16;
    }
    // after the 16 coefficients: the first frame's header (u16), the two samples before it (yn1, yn2) and the same for the loop
    let history = (le16(cwav, adpcm_at + 0x22)? as i16, le16(cwav, adpcm_at + 0x24)? as i16);
    let frames = count.div_ceil(SAMPLES_PER_FRAME);
    let bytes = cwav.get(samples_at..samples_at + frames * FRAME_SIZE).ok_or("the sound of the CWAV ends too soon")?;
    Ok(Sound { rate, samples: decode_dsp_adpcm(bytes, &coefficients, history, count) })
}

// --- DSP-ADPCM ---

/// a frame: a header byte (the predictor in the upper nibble, the scale's power of 2 in the lower) and 7 bytes of 14 signed nibbles
const FRAME_SIZE: usize = 8;
const SAMPLES_PER_FRAME: usize = 14;

/// the samples of DSP-ADPCM frames, as the 3DS (and the GameCube) decode them: a sample is its nibble scaled by 2^scale plus the
/// predictor's mix of the two samples before it, in fixed point of 11 bits, with 1024 to round; history is (the last sample, the one before)
pub fn decode_dsp_adpcm(frames: &[u8], coefficients: &[i16; 16], history: (i16, i16), count: usize) -> Vec<i16> {
    let (mut last, mut before) = (history.0 as i64, history.1 as i64);
    let mut samples = Vec::with_capacity(count);
    for frame in frames.chunks_exact(FRAME_SIZE) {
        // a predictor is a pair of coefficients; only 8 of them exist
        let predictor = ((frame[0] >> 4) & 7) as usize;
        let scale = frame[0] & 0xF;
        let (first, second) = (coefficients[predictor * 2] as i64, coefficients[predictor * 2 + 1] as i64);
        for nibble_index in 0..SAMPLES_PER_FRAME {
            if samples.len() == count {
                return samples;
            }
            let byte = frame[1 + nibble_index / 2];
            let nibble = if nibble_index % 2 == 0 { byte >> 4 } else { byte & 0xF };
            let signed = ((nibble as i8) << 4 >> 4) as i64;
            let predicted = ((signed << scale) << 11) + 1024 + first * last + second * before;
            let sample = (predicted >> 11).clamp(i16::MIN as i64, i16::MAX as i64);
            before = last;
            last = sample;
            samples.push(sample as i16);
        }
    }
    samples
}

// --- playing ---

/// plays the lines of voices, one at a time
#[derive(Default)]
pub struct VoicePlayer {
    /// set to stop the sound that is playing; each sound has its own
    stop: Option<Arc<AtomicBool>>,
    error: Arc<Mutex<Option<String>>>,
    /// the awb files that were read, by name; they take a few hundred KB each
    files: Arc<Mutex<HashMap<String, Arc<Vec<u8>>>>>,
    /// the line that was played last of each file, so a click doesn't repeat it
    last_line: Arc<Mutex<HashMap<String, usize>>>,
    seed: u64,
}

impl VoicePlayer {
    /// what went wrong w/ the last try, once
    pub fn take_error(&self) -> Option<String> {
        self.error.lock().ok()?.take()
    }

    pub fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// stops what plays and plays a line of sound/<file>.awb of the game at rom, a different one than last time
    pub fn play(&mut self, rom: &Path, file: &str) {
        self.stop();
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(stop.clone());
        self.seed = next_random(self.seed ^ time_seed());
        let (rom, file, seed) = (rom.to_owned(), file.to_owned(), self.seed);
        let (error, files, last_line) = (self.error.clone(), self.files.clone(), self.last_line.clone());
        std::thread::spawn(move || {
            let result = line_of(&rom, &file, seed, &files, &last_line).and_then(|sound| play_sound(&sound, &stop));
            if let Err(message) = result {
                log::warn!("voice {file}: {message}");
                if let Ok(mut slot) = error.lock() {
                    *slot = Some(message);
                }
            }
        });
    }
}

fn time_seed() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    now.as_nanos() as u64 | 1
}

/// xorshift64: a random number is good enough for picking a line
fn next_random(state: u64) -> u64 {
    let mut x = state.max(1);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

/// the contents of sound/<file>.awb: the patch's before the game's
fn read_awb(rom: &Path, file: &str) -> Result<Vec<u8>, String> {
    let path = format!("sound/{file}.awb");
    let mut title = zakuro_fs::Title::load(rom).map_err(|error| format!("{} can't be read as the game ({error})", rom.display()))?;
    let (update, _, _) = crate::library::addons_beside(rom).ok_or("the folder of the game can't be read")?;
    match update {
        Some(update) => {
            zakuro_core::loader::attach_update(&mut title, &update.path);
        }
        None => return Err("the game's update has to be in the same folder as the game".into()),
    }
    let patch = &title.update().ok_or("the update went missing")?.title;
    for title in [patch, &title] {
        if let Some(content) = title.cpk_file(rom, &path).map_err(|error| error.to_string())? {
            return Ok(content);
        }
    }
    Err(format!("the game has no {path}"))
}

/// a line of the file, decoded
fn line_of(rom: &Path, file: &str, seed: u64, files: &Mutex<HashMap<String, Arc<Vec<u8>>>>, last_line: &Mutex<HashMap<String, usize>>) -> Result<Sound, String> {
    let cached = files.lock().map_err(|_| "the sounds are locked")?.get(file).cloned();
    let awb = match cached {
        Some(awb) => awb,
        None => {
            let awb = Arc::new(read_awb(rom, file)?);
            files.lock().map_err(|_| "the sounds are locked")?.insert(file.to_owned(), awb.clone());
            awb
        }
    };
    let lines = afs2_entries(&awb)?;
    if lines.is_empty() {
        return Err("the voice has no lines".into());
    }
    let mut last_line = last_line.lock().map_err(|_| "the sounds are locked")?;
    let mut line = (seed >> 8) as usize % lines.len();
    if lines.len() > 1 && last_line.get(file) == Some(&line) {
        line = (line + 1) % lines.len();
    }
    last_line.insert(file.to_owned(), line);
    decode_cwav(lines[line])
}

/// the sound in the speakers' format, until it ends or stop is set
fn play_sound(sound: &Sound, stop: &AtomicBool) -> Result<(), String> {
    let device = cpal::default_host().default_output_device().ok_or("there is no sound device")?;
    let config = device.default_output_config().map_err(|error| error.to_string())?;
    let (rate, channels) = (config.sample_rate().0, config.channels() as usize);
    let frames = Arc::new(resampled(sound, rate));
    let done = Arc::new(AtomicBool::new(false));
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => stream_of::<f32>(&device, &config.into(), channels, frames.clone(), done.clone()),
        cpal::SampleFormat::I16 => stream_of::<i16>(&device, &config.into(), channels, frames.clone(), done.clone()),
        cpal::SampleFormat::U16 => stream_of::<u16>(&device, &config.into(), channels, frames.clone(), done.clone()),
        other => Err(format!("the sound device wants {other}, which isn't supported")),
    }?;
    stream.play().map_err(|error| error.to_string())?;
    while !done.load(Ordering::Relaxed) && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    Ok(())
}

fn stream_of<T: cpal::SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    frames: Arc<Vec<f32>>,
    done: Arc<AtomicBool>,
) -> Result<cpal::Stream, String> {
    let mut position = 0;
    device
        .build_output_stream(
            config,
            move |out: &mut [T], _| {
                for frame in out.chunks_mut(channels) {
                    let value = frames.get(position).copied().unwrap_or(0.0);
                    position += 1;
                    frame.iter_mut().for_each(|slot| *slot = T::from_sample(value));
                }
                // a stream that has played everything still has to run a little: its buffer isn't heard yet
                if position >= frames.len() + out.len() {
                    done.store(true, Ordering::Relaxed);
                }
            },
            |error| log::warn!("voice: the sound device says {error}"),
            None,
        )
        .map_err(|error| error.to_string())
}

/// the sound as floats of -1..1 at another rate, by linear interpolation
pub fn resampled(sound: &Sound, rate: u32) -> Vec<f32> {
    let scale = |sample: i16| sample as f32 / 32768.0;
    if sound.samples.is_empty() || rate == 0 {
        return Vec::new();
    }
    let step = sound.rate as f64 / rate as f64;
    let count = (sound.samples.len() as f64 / step) as usize;
    (0..count)
        .map(|index| {
            let at = index as f64 * step;
            let (low, fraction) = (at as usize, (at - at.floor()) as f32);
            let next = sound.samples.get(low + 1).copied().unwrap_or(sound.samples[low]);
            scale(sound.samples[low]) * (1.0 - fraction) + scale(next) * fraction
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// frames w/ every coefficient 0: a sample is its nibble
    const NO_PREDICTION: [i16; 16] = [0; 16];

    #[test]
    fn a_made_up_block_decodes_to_its_nibbles() {
        // predictor 0, scale 0; nibbles 1 2 3 4 5 6 7 -8 -7 -2 -1 0 7 7
        let frame = [0x00, 0x12, 0x34, 0x56, 0x78, 0x9E, 0xF0, 0x77];
        let samples = decode_dsp_adpcm(&frame, &NO_PREDICTION, (0, 0), 14);
        assert_eq!(samples, [1, 2, 3, 4, 5, 6, 7, -8, -7, -2, -1, 0, 7, 7]);
        // the count cuts the last frame
        assert_eq!(decode_dsp_adpcm(&frame, &NO_PREDICTION, (0, 0), 3), [1, 2, 3]);
    }

    #[test]
    fn the_scale_and_the_history_count() {
        // scale 2: the nibble times 4
        let scaled = decode_dsp_adpcm(&[0x02, 0x1F, 0, 0, 0, 0, 0, 0], &NO_PREDICTION, (0, 0), 2);
        assert_eq!(scaled, [4, -4]);
        // a first coefficient of 1.0 (2048 in 11 bits) adds the last sample: 5, 6, 8
        let mut coefficients = [0i16; 16];
        coefficients[0] = 2048;
        let summed = decode_dsp_adpcm(&[0x00, 0x01, 0x20, 0, 0, 0, 0, 0], &coefficients, (5, 0), 4);
        assert_eq!(summed, [5, 6, 8, 8]);
        // the second coefficient takes the one before: with 1.0 and a history of (0, 3) the first sample is the nibble plus 3, the next has 0 before it
        let mut second = [0i16; 16];
        second[1] = 2048;
        assert_eq!(decode_dsp_adpcm(&[0x00, 0x10, 0, 0, 0, 0, 0, 0], &second, (0, 3), 2), [4, 0]);
        // it doesn't overflow
        let mut loud = [0i16; 16];
        loud[0] = i16::MAX;
        let samples = decode_dsp_adpcm(&[0x0F, 0x77, 0x77, 0x77, 0x77, 0x77, 0x77, 0x77], &loud, (i16::MAX, 0), 14);
        assert!(samples.iter().all(|sample| *sample == i16::MAX));
    }

    fn put16(bytes: &mut Vec<u8>, value: u16) {
        bytes.extend(value.to_le_bytes());
    }

    fn put32(bytes: &mut Vec<u8>, value: u32) {
        bytes.extend(value.to_le_bytes());
    }

    /// a CWAV w/ one channel of DSP-ADPCM (all coefficients 0), laid out as the game's are
    fn cwav(rate: u32, count: u32, frames: &[u8]) -> Vec<u8> {
        let (info_size, channel_at, adpcm_at): (u32, usize, usize) = (0x6C, 0x28, 0x3C);
        let mut info = Vec::new();
        info.extend(b"INFO");
        put32(&mut info, info_size);
        info.extend([2, 0, 0, 0]);
        put32(&mut info, rate);
        put32(&mut info, 0);
        put32(&mut info, count);
        put32(&mut info, 0);
        put32(&mut info, 1);
        // the reference to the channel, relative to the count at 0x1C
        put16(&mut info, 0x7100);
        put16(&mut info, 0);
        put32(&mut info, (channel_at - 0x1C) as u32);
        assert_eq!(info.len(), channel_at);
        // the channel: the samples at 0 of the data, the ADPCM info after the channel
        put16(&mut info, 0x1F00);
        put16(&mut info, 0);
        put32(&mut info, 0);
        put16(&mut info, 0x0300);
        put16(&mut info, 0);
        put32(&mut info, (adpcm_at - channel_at) as u32);
        put32(&mut info, 0);
        assert_eq!(info.len(), adpcm_at);
        info.resize(info_size as usize, 0);
        let mut data = Vec::new();
        data.extend(b"DATA");
        put32(&mut data, 8 + frames.len() as u32);
        data.extend(frames);
        let mut file = Vec::new();
        file.extend(b"CWAV");
        put16(&mut file, 0xFEFF);
        put16(&mut file, 0x40);
        put32(&mut file, 0x02010000);
        put32(&mut file, 0x40 + info.len() as u32 + data.len() as u32);
        put16(&mut file, 2);
        put16(&mut file, 0);
        for (kind, at, size) in [(0x7000, 0x40, info.len()), (0x7001, 0x40 + info.len(), data.len())] {
            put16(&mut file, kind);
            put16(&mut file, 0);
            put32(&mut file, at as u32);
            put32(&mut file, size as u32);
        }
        file.resize(0x40, 0);
        file.extend(info);
        file.extend(data);
        file
    }

    /// an AFS2 w/ these entries, 0x20 aligned
    fn awb(entries: &[Vec<u8>]) -> Vec<u8> {
        let mut file = Vec::new();
        file.extend(b"AFS2");
        file.extend([1, 4, 2, 0]);
        put32(&mut file, entries.len() as u32);
        put16(&mut file, 0x20);
        put16(&mut file, 0);
        (0..entries.len()).for_each(|id| put16(&mut file, id as u16));
        let mut offsets = Vec::new();
        let mut at = file.len() + 4 * (entries.len() + 1);
        for entry in entries {
            offsets.push(at as u32);
            at = at.div_ceil(0x20) * 0x20 + entry.len();
        }
        offsets.push(at as u32);
        offsets.iter().for_each(|offset| put32(&mut file, *offset));
        for entry in entries {
            file.resize(file.len().div_ceil(0x20) * 0x20, 0);
            file.extend(entry);
        }
        file
    }

    #[test]
    fn a_made_up_archive_has_its_lines() {
        let first = cwav(32728, 14, &[0x00, 0x12, 0x34, 0x56, 0x78, 0x9E, 0xF0, 0x77]);
        let second = cwav(32728, 3, &[0x00, 0x12, 0x30, 0, 0, 0, 0, 0]);
        let archive = awb(&[first.clone(), second.clone()]);
        let lines = afs2_entries(&archive).unwrap();
        assert_eq!((lines.len(), lines[0], lines[1]), (2, &first[..], &second[..]));
        let sound = decode_cwav(lines[0]).unwrap();
        assert_eq!((sound.rate, sound.samples.len()), (32728, 14));
        assert_eq!(&sound.samples[..4], &[1, 2, 3, 4]);
        assert_eq!(decode_cwav(lines[1]).unwrap().samples, [1, 2, 3]);
        assert!(afs2_entries(b"nonsense").is_err());
        assert!(decode_cwav(&first[..0x50]).is_err());
    }

    #[test]
    fn resampling_keeps_the_length_in_time() {
        let sound = Sound { rate: 32000, samples: vec![0, 16384, 0, -16384].repeat(100) };
        let out = resampled(&sound, 48000);
        assert_eq!(out.len(), 600);
        assert!(out.iter().all(|sample| sample.is_finite() && sample.abs() <= 0.5));
    }

    /// VOICE_AWB: a sound/*.awb of the game; every line has to decode to as many samples as its CWAV says
    #[test]
    #[ignore = "needs a real .awb: set VOICE_AWB"]
    fn every_line_of_a_real_file_decodes() {
        let path = std::env::var("VOICE_AWB").expect("VOICE_AWB");
        let archive = std::fs::read(path).unwrap();
        let lines = afs2_entries(&archive).unwrap();
        assert!(!lines.is_empty());
        for line in lines {
            let sound = decode_cwav(line).unwrap();
            // the count is in the INFO block, 0x14 after its start (the block ref at 0x14 of the file has the offset)
            let info = le32(line, CWAV_BLOCKS_AT + 4 + 4).unwrap() as usize;
            assert_eq!(sound.samples.len(), le32(line, info + INFO_SAMPLES_AT).unwrap() as usize);
            assert_eq!(sound.rate, 32728);
            // a sound that decodes badly clips all the time
            let clipped = sound.samples.iter().filter(|sample| sample.unsigned_abs() >= i16::MAX as u16).count();
            assert!(clipped * 20 < sound.samples.len(), "{clipped} of {} samples clip", sound.samples.len());
        }
    }
}
