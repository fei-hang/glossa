//! 把应用图标嵌入 exe 的 Win32 资源，供资源管理器、任务栏和 Alt+Tab 使用。
//!
//! 资源文件（.res）由纯 Rust 直接生成，不调用 rc.exe，也不引入额外依赖。

#![forbid(unsafe_code)]

use std::path::PathBuf;

#[path = "src/icon.rs"]
#[allow(dead_code)]
mod icon;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const ICON_MEMORY_FLAGS: u16 = 0x1010;
const GROUP_ICON_MEMORY_FLAGS: u16 = 0x1030;
const ICON_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon.rs");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" || target_env != "msvc" {
        return;
    }

    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR is set"));
    let images = ICON_SIZES
        .iter()
        .map(|&size| {
            let rgba = icon::rgba(size);
            let data = if size >= 256 {
                png_rgba(size, size, &rgba)
            } else {
                bmp_icon(size, &rgba)
            };
            (size, data)
        })
        .collect::<Vec<_>>();
    let res_path = out_dir.join("glossa.res");
    std::fs::write(&res_path, resource_file(&images)).expect("write glossa.res");
    println!("cargo:rustc-link-arg-bin=glossa={}", res_path.display());
}

fn resource_file(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    // 32 字节的空资源头，和 rc.exe 生成的文件一致。
    write_res_header(&mut out, 0, 0, 0, 0);
    for (index, (_, data)) in images.iter().enumerate() {
        write_res_entry(
            &mut out,
            RT_ICON,
            (index + 1) as u16,
            ICON_MEMORY_FLAGS,
            data,
        );
    }
    let group = group_icon(images);
    write_res_entry(
        &mut out,
        RT_GROUP_ICON,
        icon::ICON_RESOURCE_ID,
        GROUP_ICON_MEMORY_FLAGS,
        &group,
    );
    out
}

fn write_res_header(out: &mut Vec<u8>, data_size: u32, type_id: u16, name_id: u16, flags: u16) {
    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&type_id.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&name_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
}

fn write_res_entry(out: &mut Vec<u8>, type_id: u16, name_id: u16, flags: u16, data: &[u8]) {
    write_res_header(out, data.len() as u32, type_id, name_id, flags);
    out.extend_from_slice(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

fn group_icon(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut data = Vec::with_capacity(6 + images.len() * 14);
    data.extend_from_slice(&0u16.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&(images.len() as u16).to_le_bytes());
    for (index, (size, image)) in images.iter().enumerate() {
        let side = if *size >= 256 { 0 } else { *size as u8 };
        data.extend_from_slice(&[side, side, 0, 0]);
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&32u16.to_le_bytes());
        data.extend_from_slice(&(image.len() as u32).to_le_bytes());
        data.extend_from_slice(&((index + 1) as u16).to_le_bytes());
    }
    data
}

/// 16–128px 用 32 位 BMP（自下而上，AND 掩码全零，由 alpha 控制透明度）。
fn bmp_icon(size: u32, rgba: &[u8]) -> Vec<u8> {
    let side = size as usize;
    let mask_row = side.div_ceil(32) * 4;
    let mut out = Vec::with_capacity(40 + side * side * 4 + mask_row * side);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(side as i32).to_le_bytes());
    out.extend_from_slice(&((side * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    for y in (0..side).rev() {
        for x in 0..side {
            let index = (y * side + x) * 4;
            out.extend_from_slice(&[
                rgba[index + 2],
                rgba[index + 1],
                rgba[index],
                rgba[index + 3],
            ]);
        }
    }
    out.resize(out.len() + mask_row * side, 0);
    out
}

/// 256px 用 PNG 压缩，避免把 256KB 的原始位图直接放进 exe。
fn png_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let stride = width as usize * 4;
    let mut raw = Vec::with_capacity((stride + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }

    let mut zlib = vec![0x78, 0x01];
    let chunks = raw.chunks(65_535).collect::<Vec<_>>();
    for (index, chunk) in chunks.iter().enumerate() {
        let last = index + 1 == chunks.len();
        let len = chunk.len() as u16;
        zlib.push(u8::from(last));
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(chunk);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut out = Vec::new();
    out.extend_from_slice(PNG_MAGIC);
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    write_png_chunk(&mut out, b"IHDR", &header);
    write_png_chunk(&mut out, b"IDAT", &zlib);
    write_png_chunk(&mut out, b"IEND", &[]);
    out
}

fn write_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(&[kind, data]).to_be_bytes());
}

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for part in parts {
        for &byte in *part {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}
