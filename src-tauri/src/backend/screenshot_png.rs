//! Minimal pure-Rust PNG encoder/decoder and vertical collage stitcher
//! for F9 session screenshots (zero extra image crate dependencies).

use std::io::{Read, Write};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(payload);
    let c = crc32(&out[start..]);
    out.extend_from_slice(&c.to_be_bytes());
}

pub fn encode_rgba_to_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return Err("Некорректные размеры буфера RGBA для PNG".to_string());
    }
    let stride = w * 4;
    let mut raw = Vec::with_capacity((stride + 1) * h);
    for y in 0..h {
        raw.push(0); // filter type None
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(&raw).map_err(|e| format!("PNG deflate: {e}"))?;
    let idat = enc.finish().map_err(|e| format!("PNG finish: {e}"))?;

    let mut out = Vec::with_capacity(idat.len() + 64);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // color type RGBA
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);
    push_chunk(&mut out, b"IHDR", &ihdr);
    push_chunk(&mut out, b"IDAT", &idat);
    push_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let a = a as i32;
    let b = b as i32;
    let c = c as i32;
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

pub fn decode_png_to_rgba(png: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    if png.len() < 33 || &png[0..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("Некорректный заголовок PNG".to_string());
    }
    let mut pos = 8usize;
    let mut w = 0u32;
    let mut h = 0u32;
    let mut color_type = 6u8;
    let mut idat = Vec::new();
    while pos + 12 <= png.len() {
        let len = u32::from_be_bytes([png[pos], png[pos + 1], png[pos + 2], png[pos + 3]]) as usize;
        let tag = &png[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(len);
        if data_end + 4 > png.len() {
            break;
        }
        let data = &png[data_start..data_end];
        if tag == b"IHDR" && data.len() >= 13 {
            w = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
            h = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
            let depth = data[8];
            color_type = data[9];
            if depth != 8 || (color_type != 6 && color_type != 2) {
                return Err(format!("Неподдерживаемый формат PNG (depth={depth}, color={color_type})"));
            }
        } else if tag == b"IDAT" {
            idat.extend_from_slice(data);
        } else if tag == b"IEND" {
            break;
        }
        pos = data_end + 4;
    }
    if w == 0 || h == 0 || idat.is_empty() {
        return Err("Повреждённый PNG".to_string());
    }
    let bpp = if color_type == 6 { 4usize } else { 3usize };
    let stride = (w as usize) * bpp;
    let mut dec = ZlibDecoder::new(idat.as_slice());
    let mut raw = Vec::new();
    dec.read_to_end(&mut raw).map_err(|e| format!("PNG inflate: {e}"))?;
    let expected = (stride + 1) * (h as usize);
    if raw.len() < expected {
        return Err("Недостаточно данных пикселей в PNG".to_string());
    }
    let mut cur = vec![0u8; stride];
    let mut prev = vec![0u8; stride];
    let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for y in 0..(h as usize) {
        let row = &raw[y * (stride + 1)..(y + 1) * (stride + 1)];
        let filter = row[0];
        let src = &row[1..];
        for i in 0..stride {
            let a = if i >= bpp { cur[i - bpp] } else { 0 };
            let b = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };
            cur[i] = match filter {
                0 => src[i],
                1 => src[i].wrapping_add(a),
                2 => src[i].wrapping_add(b),
                3 => src[i].wrapping_add((((a as u16) + (b as u16)) / 2) as u8),
                4 => src[i].wrapping_add(paeth(a, b, c)),
                _ => src[i],
            };
        }
        if bpp == 4 {
            rgba.extend_from_slice(&cur);
        } else {
            for px in cur.chunks_exact(3) {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
        }
        prev.copy_from_slice(&cur);
    }
    Ok((w, h, rgba))
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x0E, 0x11, 0x01, 0x06, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '#' => [0x0A, 0x0A, 0x1F, 0x0A, 0x1F, 0x0A, 0x0A],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '|' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x04],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        _ => [0x00; 7],
    }
}

fn draw_label(buf: &mut [u8], canvas_w: usize, x0: usize, y0: usize, text: &str, color: [u8; 4]) {
    let scale = 2usize;
    let mut cx = x0;
    for ch in text.chars() {
        if cx + 6 * scale >= canvas_w {
            break;
        }
        let rows = glyph_5x7(ch);
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5usize {
                if (bits >> (4 - rx)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = cx + rx * scale + sx;
                            let py = y0 + ry * scale + sy;
                            let idx = (py * canvas_w + px) * 4;
                            if idx + 4 <= buf.len() {
                                buf[idx..idx + 4].copy_from_slice(&color);
                            }
                        }
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}

/// Stitches multiple `(label, width, height, rgba)` screenshots vertically into one RGBA canvas
/// with a compact dark header strip above each frame (Variant A).
pub fn stitch_rgba_vertical(frames: &[(String, u32, u32, Vec<u8>)]) -> Result<(u32, u32, Vec<u8>), String> {
    if frames.is_empty() {
        return Err("Нет скриншотов для склейки".to_string());
    }
    if frames.len() == 1 {
        let (_, w, h, ref rgba) = frames[0];
        return Ok((w, h, rgba.clone()));
    }
    const HEADER_H: usize = 26;
    const GAP_H: usize = 6;
    let max_w = frames.iter().map(|(_, w, _, _)| *w as usize).max().unwrap_or(1).max(320);
    let total_h: usize = frames
        .iter()
        .enumerate()
        .map(|(i, (_, _, h, _))| HEADER_H + (*h as usize) + if i + 1 < frames.len() { GAP_H } else { 0 })
        .sum();
    let mut canvas = vec![0u8; max_w * total_h * 4];
    for px in canvas.chunks_exact_mut(4) {
        px.copy_from_slice(&[14, 16, 20, 255]);
    }

    let mut cur_y = 0usize;
    for (i, (label, fw, fh, frgba)) in frames.iter().enumerate() {
        for y in cur_y..(cur_y + HEADER_H) {
            for x in 0..max_w {
                let idx = (y * max_w + x) * 4;
                if y == cur_y || y + 1 == cur_y + HEADER_H {
                    canvas[idx..idx + 4].copy_from_slice(&[34, 211, 238, 255]);
                } else {
                    canvas[idx..idx + 4].copy_from_slice(&[19, 21, 26, 255]);
                }
            }
        }
        draw_label(&mut canvas, max_w, 10, cur_y + 6, label, [230, 234, 240, 255]);
        cur_y += HEADER_H;

        let fw_u = *fw as usize;
        let fh_u = *fh as usize;
        let row_bytes = fw_u * 4;
        for y in 0..fh_u {
            let src_start = y * row_bytes;
            let dst_start = ((cur_y + y) * max_w) * 4;
            if src_start + row_bytes <= frgba.len() && dst_start + row_bytes <= canvas.len() {
                canvas[dst_start..dst_start + row_bytes]
                    .copy_from_slice(&frgba[src_start..src_start + row_bytes]);
            }
        }
        cur_y += fh_u + if i + 1 < frames.len() { GAP_H } else { 0 };
    }
    Ok((max_w as u32, total_h as u32, canvas))
}
