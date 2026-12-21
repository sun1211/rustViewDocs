//! The child: `--engine-host`. A reader thread applies cancels as they arrive; requests are served in order.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use crate::frame::{self, Frame};

/// The fake bitmap: a repeating byte pattern, so the parent can prove that what arrived is what was sent.
pub fn pattern(length: usize) -> Vec<u8> {
    (0..length).map(|i| (i % 251) as u8).collect()
}

/// Serves requests from stdin until the parent closes it.
pub fn run() -> std::io::Result<()> {
    let cancelled = Arc::new(Mutex::new(HashSet::new()));
    let (send, receive) = mpsc::channel::<Frame>();
    let reader_cancelled = Arc::clone(&cancelled);
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        // End of stream or a bad frame ends the reader, which ends the request loop
        while let Ok(request) = frame::read(&mut input) {
            // A cancel is applied on arrival: queued behind a long render it would be useless
            if request.kind == frame::CANCEL {
                reader_cancelled.lock().map(|mut set| set.insert(request.id)).ok();
            } else if send.send(request).is_err() {
                break;
            }
        }
    });
    let mut out = std::io::stdout().lock();
    // Bitmaps are built once per size: the measurement is the transfer, not the fill
    let mut bitmaps: HashMap<usize, Vec<u8>> = HashMap::new();
    let map_path = std::env::temp_dir().join(format!("spike-a-{}.bin", std::process::id()));
    for request in receive {
        let length = request.body.first_chunk::<4>().map_or(0, |b| u32::from_le_bytes(*b) as usize);
        match request.kind {
            frame::ECHO => frame::write(&mut out, frame::RESPONSE, request.id, &request.body)?,
            frame::RENDER_PIPE if length <= frame::MAX_BODY => {
                let bitmap = bitmaps.entry(length).or_insert_with(|| pattern(length));
                frame::write(&mut out, frame::RESPONSE, request.id, bitmap)?;
            }
            frame::RENDER_MAP if length <= frame::MAX_BODY => {
                let bitmap = bitmaps.entry(length).or_insert_with(|| pattern(length));
                write_mapped(&map_path, bitmap)?;
                frame::write(&mut out, frame::RESPONSE, request.id, map_path.to_string_lossy().as_bytes())?;
            }
            // A hung engine: it never answers and never looks at anything again
            frame::SPIN => loop {
                std::hint::spin_loop();
            },
            frame::PANIC => panic!("spike: panic requested"),
            frame::ABORT => std::process::abort(),
            frame::WAIT_CANCEL => {
                // A long job that checks its cancel flag, as an engine loop checks its token
                while !cancelled.lock().is_ok_and(|set| set.contains(&request.id)) {
                    std::thread::sleep(Duration::from_millis(1));
                }
                frame::write(&mut out, frame::CANCELLED, request.id, &[])?;
            }
            _ => break,
        }
    }
    std::fs::remove_file(map_path).ok();
    Ok(())
}

/// Variant B: the pixels go through a mapped file instead of the pipe.
#[allow(unsafe_code)]
fn write_mapped(path: &PathBuf, bitmap: &[u8]) -> std::io::Result<()> {
    let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)?;
    file.set_len(bitmap.len() as u64)?;
    // SAFETY: the file is created by this process, sized above, and only read by the parent after our response
    let mut map = unsafe { memmap2::MmapMut::map_mut(&file)? };
    map.copy_from_slice(bitmap);
    Ok(())
}
