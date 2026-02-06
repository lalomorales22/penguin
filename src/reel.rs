use image::GenericImageView;
use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};
use uuid::Uuid;

const ASCII_RAMP: &str = " .:-=+*#%@";

pub fn play_video(input: &str, width: u32, height: u32, fps: u32) -> Result<(), Box<dyn Error>> {
    let fps = fps.max(1);
    let temp_dir = temp_frames_dir()?;
    let output_pattern = temp_dir.join("frame_%05d.png");

    let status = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-i",
            input,
            "-vf",
            &format!("scale={width}:{height}"),
            "-r",
            &fps.to_string(),
            "-y",
            output_pattern.to_str().unwrap_or("frame_%05d.png"),
        ])
        .status()?;

    if !status.success() {
        return Err(Box::new(io::Error::new(
            io::ErrorKind::Other,
            "ffmpeg failed to render frames",
        )));
    }

    let mut frames = collect_frames(&temp_dir)?;
    frames.sort();

    if frames.is_empty() {
        cleanup_dir(&temp_dir);
        return Err(Box::new(io::Error::new(
            io::ErrorKind::Other,
            "no frames rendered",
        )));
    }

    let frame_delay = Duration::from_secs_f32(1.0 / fps as f32);
    let mut stdout = io::stdout();
    print!("\x1b[?25l");
    for frame in frames {
        render_frame(&frame, &mut stdout)?;
        thread::sleep(frame_delay);
    }
    print!("\x1b[?25h");
    stdout.flush()?;

    cleanup_dir(&temp_dir);
    Ok(())
}

pub fn play_loading(
    width: u32,
    height: u32,
    fps: u32,
    duration: u64,
) -> Result<(), Box<dyn Error>> {
    let fps = fps.max(1);
    let frame_delay = Duration::from_secs_f32(1.0 / fps as f32);
    let ramp: Vec<char> = ASCII_RAMP.chars().collect();
    let start = Instant::now();
    let mut frame_index = 0u32;
    let mut stdout = io::stdout();
    print!("\x1b[?25l");

    while start.elapsed() < Duration::from_secs(duration) {
        let mut output = String::with_capacity((width as usize + 1) * height as usize);
        for y in 0..height {
            for x in 0..width {
                let xf = x as f32 / width as f32;
                let yf = y as f32 / height as f32;
                let wave = ((xf * 6.0 + frame_index as f32 * 0.08).sin()
                    + (yf * 6.0 - frame_index as f32 * 0.05).cos())
                    * 0.5
                    + 0.5;
                let idx = (wave * (ramp.len() as f32 - 1.0)).round() as usize;
                output.push(ramp[idx.min(ramp.len() - 1)]);
            }
            output.push('\n');
        }

        let center = height as usize / 2;
        overlay_text_at(&mut output, width, center.saturating_sub(1), "PENGUIN");
        overlay_text_at(&mut output, width, center + 1, "LOADING");

        print!("\x1b[2J\x1b[H{}", output);
        stdout.flush()?;
        thread::sleep(frame_delay);
        frame_index = frame_index.wrapping_add(1);
    }

    print!("\x1b[?25h");
    stdout.flush()?;
    Ok(())
}

fn render_frame(path: &Path, stdout: &mut io::Stdout) -> Result<(), Box<dyn Error>> {
    let img = image::open(path)?;
    let (width, height) = img.dimensions();
    let ramp: Vec<char> = ASCII_RAMP.chars().collect();
    let mut output = String::with_capacity((width as usize + 1) * height as usize);

    for y in 0..height {
        for x in 0..width {
            let channels = img.get_pixel(x, y).0;
            let lum = 0.2126 * channels[0] as f32
                + 0.7152 * channels[1] as f32
                + 0.0722 * channels[2] as f32;
            let idx = ((lum / 255.0) * (ramp.len() as f32 - 1.0)).round() as usize;
            output.push(ramp[idx.min(ramp.len() - 1)]);
        }
        output.push('\n');
    }

    print!("\x1b[2J\x1b[H{}", output);
    stdout.flush()?;
    Ok(())
}

fn collect_frames(dir: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut frames = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("png") {
            frames.push(path);
        }
    }
    Ok(frames)
}

fn temp_frames_dir() -> Result<PathBuf, Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("penguin_frames_{}", Uuid::new_v4()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn cleanup_dir(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

fn overlay_text_at(output: &mut String, width: u32, row: usize, text: &str) {
    let lines: Vec<&str> = output.lines().collect();
    if lines.is_empty() {
        return;
    }
    let mut buffer = String::new();
    for (idx, line) in lines.iter().enumerate() {
        if idx == row {
            let mut chars: Vec<char> = line.chars().collect();
            let text_chars: Vec<char> = text.chars().collect();
            let start = width.saturating_sub(text_chars.len() as u32) as usize / 2;
            for (offset, ch) in text_chars.iter().enumerate() {
                if start + offset < chars.len() {
                    chars[start + offset] = *ch;
                }
            }
            buffer.push_str(&chars.into_iter().collect::<String>());
        } else {
            buffer.push_str(line);
        }
        buffer.push('\n');
    }
    *output = buffer;
}
