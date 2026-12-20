//! 应用图标：蓝底白 G。托盘、窗口任务栏和 exe 文件图标共用这里的几何。

/// 托盘图标边长。
pub const SIZE: u32 = 32;
/// Windows 资源里图标组的 ID。
pub const ICON_RESOURCE_ID: u16 = 1;

const ACCENT: [u8; 3] = [37, 99, 235];
const RADIUS_AT_32: f32 = 7.0;
const GLYPH_SCALE_AT_32: f32 = 3.0;
const GLYPH: [&str; 7] = [
    ".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".###.",
];

/// 按边长渲染直通 alpha 的 RGBA8 像素。32 的倍数保持与托盘图标相同的整数像素布局。
pub fn rgba(size: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let alpha = rounded_square_alpha(x, y, size);
            if alpha == 0 {
                continue;
            }
            let white = glyph_coverage(x, y, size);
            let color = blend(ACCENT, [255, 255, 255], white);
            let index = ((y * size + x) * 4) as usize;
            pixels[index..index + 4].copy_from_slice(&[color[0], color[1], color[2], alpha]);
        }
    }
    pixels
}

/// 圆角方形的覆盖率：完全在外部返回 0，内部返回 255，边缘按距离渐变。
fn rounded_square_alpha(x: u32, y: u32, size: u32) -> u8 {
    let radius = RADIUS_AT_32 * size as f32 / SIZE as f32;
    let half = size as f32 / 2.0;
    let px = x as f32 + 0.5;
    let py = y as f32 + 0.5;
    let dx = ((px - half).abs() - (half - radius)).max(0.0);
    let dy = ((py - half).abs() - (half - radius)).max(0.0);
    let distance = (dx * dx + dy * dy).sqrt() - radius;
    ((0.5 - distance).clamp(0.0, 1.0) * 255.0).round() as u8
}

/// 5×7 的 G 字形在像素上的覆盖率，0 表示全蓝，1 表示全白。
fn glyph_coverage(x: u32, y: u32, size: u32) -> f32 {
    let exact = size.is_multiple_of(SIZE);
    let scale = if exact {
        (size * 3 / SIZE) as f32
    } else {
        GLYPH_SCALE_AT_32 * size as f32 / SIZE as f32
    };
    let glyph_width = 5.0 * scale;
    let glyph_height = 7.0 * scale;
    let left = if exact {
        ((size as f32 - glyph_width) / 2.0).floor()
    } else {
        (size as f32 - glyph_width) / 2.0
    };
    let top = if exact {
        ((size as f32 - glyph_height) / 2.0).floor()
    } else {
        (size as f32 - glyph_height) / 2.0
    };
    let px0 = x as f32;
    let py0 = y as f32;
    let px1 = px0 + 1.0;
    let py1 = py0 + 1.0;
    let mut coverage = 0.0;
    for (row, line) in GLYPH.iter().enumerate() {
        for (col, cell) in line.as_bytes().iter().enumerate() {
            if *cell != b'#' {
                continue;
            }
            let x0 = left + col as f32 * scale;
            let x1 = x0 + scale;
            let y0 = top + row as f32 * scale;
            let y1 = y0 + scale;
            let overlap_x = (px1.min(x1) - px0.max(x0)).max(0.0);
            let overlap_y = (py1.min(y1) - py0.max(y0)).max(0.0);
            coverage += overlap_x * overlap_y;
        }
    }
    coverage.clamp(0.0, 1.0)
}

fn blend(from: [u8; 3], to: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    [
        mix(from[0], to[0]),
        mix(from[1], to[1]),
        mix(from[2], to[2]),
    ]
}
