use std::{
    fs::File,
    os::unix::fs::FileExt,
    sync::{Arc, Mutex, mpsc},
    thread,
};

use anyhow::{Context, Result};

const LOG_FILE_PATH: &str = "/var/log/messages";
const TARGET_KEYWORD: &str = "ERROR";

fn main() -> Result<()> {
    let file = Arc::new(File::open(LOG_FILE_PATH).context("Failed to open Log File")?);

    let file_size_bytes = file
        .metadata()
        .context("Failed to get Log file metadata")?
        .len();

    let num_threads = 12;
    let chunk_size = file_size_bytes / num_threads;

    let total_error_count = Arc::new(Mutex::new(0usize));
    let (tx, rx) = mpsc::channel();

    let mut handles = Vec::new();
    for i in 1..=num_threads {
        let thread_file = Arc::clone(&file);
        let thread_error_count = Arc::clone(&total_error_count);
        let thread_tx = tx.clone();

        handles.push(thread::spawn(move || {
            let end = i * chunk_size;
            let mut start = end - chunk_size;

            if start > 0 {
                let mut byte_buf = [0u8; 1];

                loop {
                    if thread_file.read_at(&mut byte_buf, start).unwrap_or(0) == 0 {
                        break;
                    }

                    start += 1;

                    if byte_buf[0] == b'\n' {
                        break;
                    }
                }
            }

            if start >= end {
                return;
            }

            let main_chunk_size = end - start;

            let mut buffer = vec![0u8; main_chunk_size as usize];
            thread_file.read_at(&mut buffer, start).unwrap();

            let mut offset = end;
            let mut byte_buf = [0u8; 1];

            loop {
                if thread_file.read_at(&mut byte_buf, offset).unwrap_or(0) == 0 {
                    break;
                }

                offset += 1;

                if byte_buf[0] == b'\n' {
                    break;
                }

                buffer.push(byte_buf[0]);
            }

            let chunk_str = String::from_utf8_lossy(&buffer);
            let mut local_error_count = 0;

            for line in chunk_str.lines() {
                if line.contains(TARGET_KEYWORD) {
                    local_error_count += 1;
                    thread_tx.send(line.to_string()).unwrap();
                }
            }

            if local_error_count > 0 {
                let mut global_error_count = thread_error_count.lock().unwrap();
                *global_error_count += local_error_count;
            }
        }));
    }

    for handle in handles {
        handle.join().unwrap();
    }

    drop(tx);

    println!("ERROR Lines");
    for error_line in rx {
        println!("{}", error_line);
    }
    println!("------------------------------");

    println!("Log File Size (bytes): {}", file_size_bytes);
    println!(
        "Total occurrences of '{}': {}",
        TARGET_KEYWORD,
        *total_error_count.lock().unwrap()
    );

    Ok(())
}
