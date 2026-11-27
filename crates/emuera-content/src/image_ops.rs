use std::{io::Cursor, path::Path};

use emuera_core::EmueraError;
use image::{ImageFormat, Rgba, RgbaImage};

use crate::{ContentStore, MAX_IMAGE_SIZE, Rect, Sprite};

pub type ColorMatrix = [[f32; 5]; 5];

#[derive(Debug, Clone)]
pub struct GraphicsImage {
    pub id: i32,
    pub epoch: u64,
    pub brush: Option<u32>,
    pub pen: Option<(u32, i32)>,
    pub font: Option<(String, i32)>,
    /// EM+EE GSETFONT 4th argument (FONTSTYLE bits).
    pub font_style: i32,
    /// EM+EE GDASHSTYLE (dash style, dash cap).
    pub dash: (i32, i32),
    pub(crate) canvas: RgbaImage,
    created: bool,
}

impl GraphicsImage {
    pub fn new(id: i32) -> Self {
        Self::with_epoch(id, 0)
    }

    pub(crate) fn with_epoch(id: i32, epoch: u64) -> Self {
        Self {
            id,
            epoch,
            brush: None,
            pen: None,
            font: None,
            font_style: 0,
            dash: (0, 0),
            canvas: RgbaImage::new(0, 0),
            created: false,
        }
    }

    pub fn is_created(&self) -> bool {
        self.created
    }

    /// Mutable pixels of a created image (EM+EE drawing primitives).
    pub fn bitmap_mut(&mut self) -> Option<&mut RgbaImage> {
        self.created.then_some(&mut self.canvas)
    }

    pub fn bitmap(&self) -> Option<&RgbaImage> {
        self.created.then_some(&self.canvas)
    }

    pub fn g_create(&mut self, w: i32, h: i32) -> Result<(), EmueraError> {
        if !(1..=MAX_IMAGE_SIZE).contains(&w) || !(1..=MAX_IMAGE_SIZE).contains(&h) {
            return Err(EmueraError::code("Invalid graphics dimensions"));
        }
        self.g_create_from_image(RgbaImage::new(w as u32, h as u32));
        Ok(())
    }

    pub fn g_create_from_image(&mut self, canvas: RgbaImage) {
        self.g_dispose();
        self.created = canvas.width() > 0 && canvas.height() > 0;
        self.canvas = canvas;
    }

    pub fn g_dispose(&mut self) {
        *self = Self::with_epoch(self.id, self.epoch);
    }

    pub fn g_clear(&mut self, argb: u32) {
        for pixel in self.canvas.pixels_mut() {
            *pixel = from_argb(argb);
        }
    }

    pub fn g_set_color(&mut self, argb: u32, x: i32, y: i32) {
        if let Some(pixel) = self.canvas.get_pixel_mut_checked(x as u32, y as u32) {
            *pixel = from_argb(argb);
        }
    }

    pub fn g_get_color(&self, x: i32, y: i32) -> u32 {
        get_color(&self.canvas, i64::from(x), i64::from(y))
    }

    pub fn g_fill_rectangle(&mut self, rect: Rect, default_bg_argb: u32) {
        let Some(rect) = rect.intersection(image_rect(&self.canvas)) else {
            return;
        };
        let source = from_argb(self.brush.unwrap_or(default_bg_argb)).0.map(unit);
        for y in rect.y..rect.y + rect.h {
            for x in rect.x..rect.x + rect.w {
                src_over(self.canvas.get_pixel_mut(x as u32, y as u32), source);
            }
        }
    }

    pub fn g_draw_g(&mut self, src: &Self, dest: Rect, source: Rect, cm: Option<&ColorMatrix>) {
        if let Some(bitmap) = src.bitmap() {
            self.draw(bitmap, dest, source, cm);
        }
    }

    pub fn g_draw_self(&mut self, dest: Rect, source: Rect, cm: Option<&ColorMatrix>) {
        let bitmap = self.canvas.clone();
        self.draw(&bitmap, dest, source, cm);
    }

    pub fn g_draw_sprite(
        &mut self,
        sprite: &mut Sprite,
        content: &ContentStore,
        dest: Rect,
        cm: Option<&ColorMatrix>,
        now_ms: u64,
    ) {
        if let Some((bitmap, dest, source)) = sprite.draw_plan(content, dest, now_ms) {
            self.draw(bitmap, dest, source, cm);
        }
    }

    pub fn g_draw_g_with_mask(&mut self, src: &Self, mask: &Self, dest_x: i32, dest_y: i32) {
        self.draw_mask(&src.canvas, &mask.canvas, dest_x, dest_y);
    }

    pub(crate) fn draw_mask(&mut self, src: &RgbaImage, mask: &RgbaImage, x: i32, y: i32) {
        let bounds = Rect::new(x, y, src.width().min(mask.width()) as i32,
            src.height().min(mask.height()) as i32);
        let Some(area) = bounds.intersection(image_rect(&self.canvas)) else {
            return;
        };
        for dy in area.y..area.y + area.h {
            for dx in area.x..area.x + area.w {
                let sx = (i64::from(dx) - i64::from(x)) as u32;
                let sy = (i64::from(dy) - i64::from(y)) as u32;
                let blue = mask.get_pixel(sx, sy)[2];
                if blue == 0 {
                    continue;
                }
                let m = u32::from(blue) + 1;
                let src = src.get_pixel(sx, sy);
                let dest = self.canvas.get_pixel_mut(dx as u32, dy as u32);
                for channel in 0..4 {
                    dest[channel] = ((u32::from(src[channel]) * m
                        + u32::from(dest[channel]) * (256 - m)) >> 8) as u8;
                }
            }
        }
    }

    pub fn g_save_png(&self, path: impl AsRef<Path>) -> image::ImageResult<()> {
        self.canvas.save_with_format(path, ImageFormat::Png)
    }

    pub(crate) fn draw(&mut self, bitmap: &RgbaImage, dest: Rect, source: Rect, cm: Option<&ColorMatrix>) {
        let Some(x_axis) = DrawAxis::new(dest.x, dest.w, source.x, source.w, self.canvas.width(), bitmap.width()) else { return };
        let Some(y_axis) = DrawAxis::new(dest.y, dest.h, source.y, source.h, self.canvas.height(), bitmap.height()) else { return };
        for y in y_axis.start..y_axis.end {
            let Some(ys) = y_axis.sample(y) else { continue };
            for x in x_axis.start..x_axis.end {
                let Some(xs) = x_axis.sample(x) else { continue };
                let mut premul = [0.0f32; 4];
                for (sy, wy) in ys {
                    for (sx, wx) in xs {
                        let weight = wx * wy;
                        let tap = apply_color_matrix(*bitmap.get_pixel(sx, sy), cm);
                        let a = tap[3];
                        premul[0] += tap[0] * a * weight;
                        premul[1] += tap[1] * a * weight;
                        premul[2] += tap[2] * a * weight;
                        premul[3] += a * weight;
                    }
                }
                let alpha = premul[3].clamp(0.0, 1.0);
                let rgba = if alpha > 0.0 {
                    [
                        (premul[0] / alpha).clamp(0.0, 1.0),
                        (premul[1] / alpha).clamp(0.0, 1.0),
                        (premul[2] / alpha).clamp(0.0, 1.0),
                        alpha,
                    ]
                } else {
                    [0.0; 4]
                };
                src_over(self.canvas.get_pixel_mut(x, y), rgba);
            }
        }
    }
}

fn apply_color_matrix(sample: Rgba<u8>, cm: Option<&ColorMatrix>) -> [f32; 4] {
    let raw = sample.0.map(unit);
    let Some(matrix) = cm else {
        return raw;
    };
    let input = [raw[0], raw[1], raw[2], raw[3], 1.0];
    std::array::from_fn(|out| {
        (0..5).map(|i| input[i] * matrix[i][out]).sum::<f32>().clamp(0.0, 1.0)
    })
}

struct DrawAxis {
    start: u32,
    end: u32,
    dest_origin: f64,
    source_origin: f64,
    ratio: f64,
    low: i64,
    high: i64,
}

impl DrawAxis {
    fn new(dest: i32, dw: i32, source: i32, sw: i32, dest_limit: u32, src_limit: u32) -> Option<Self> {
        if dw == 0 || sw == 0 {
            return None;
        }
        let (d0, d1) = extent(dest, dw);
        let (s0, s1) = extent(source, sw);
        let low = s0.max(0);
        let high = s1.min(i64::from(src_limit)) - 1;
        (low <= high).then_some(Self {
            start: d0.clamp(0, i64::from(dest_limit)) as u32,
            end: d1.clamp(0, i64::from(dest_limit)) as u32,
            dest_origin: f64::from(dest),
            source_origin: f64::from(source),
            ratio: f64::from(sw) / f64::from(dw),
            low,
            high,
        })
    }

    fn sample(&self, pixel: u32) -> Option<[(u32, f32); 4]> {
        let center = self.source_origin + (f64::from(pixel) + 0.5 - self.dest_origin) * self.ratio;
        if center < self.low as f64 || center > (self.high + 1) as f64 {
            return None;
        }
        let point = center - 0.5;
        let first = point.floor() as i64 - 1;
        Some(std::array::from_fn(|i| {
            let tap = first + i as i64;
            (tap.clamp(self.low, self.high) as u32, cubic((point - tap as f64).abs()) as f32)
        }))
    }
}

fn extent(origin: i32, size: i32) -> (i64, i64) {
    let start = i64::from(origin);
    let end = start + i64::from(size);
    (start.min(end), start.max(end))
}

fn cubic(x: f64) -> f64 {
    if x <= 1.0 {
        ((1.5 * x - 2.5) * x) * x + 1.0
    } else {
        ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0
    }
}

fn unit(byte: u8) -> f32 {
    f32::from(byte) / 255.0
}

fn byte(value: f32) -> u8 {
    (value * 255.0).round() as u8
}

fn src_over(dest: &mut Rgba<u8>, src: [f32; 4]) {
    if src[3] <= 0.0 {
        return;
    }
    let retained = unit(dest[3]) * (1.0 - src[3]);
    let alpha = src[3] + retained;
    for i in 0..3 {
        dest[i] = byte((src[i] * src[3] + unit(dest[i]) * retained) / alpha);
    }
    dest[3] = byte(alpha);
}

fn from_argb(argb: u32) -> Rgba<u8> {
    let [a, r, g, b] = argb.to_be_bytes();
    Rgba([r, g, b, a])
}

pub(crate) fn get_color(bitmap: &RgbaImage, x: i64, y: i64) -> u32 {
    let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
        return 0;
    };
    bitmap.get_pixel_checked(x, y).map_or(0, |p| {
        let [r, g, b, a] = p.0;
        u32::from_be_bytes([a, r, g, b])
    })
}

pub(crate) fn image_rect(bitmap: &RgbaImage) -> Rect {
    Rect::new(0, 0, bitmap.width() as i32, bitmap.height() as i32)
}

pub fn load_image_from_path(path: impl AsRef<Path>) -> image::ImageResult<RgbaImage> {
    image::ImageReader::open(path)?.with_guessed_format()?.decode().map(|image| image.to_rgba8())
}

pub(crate) fn png(bitmap: &RgbaImage) -> Option<Vec<u8>> {
    let mut output = Cursor::new(Vec::new());
    bitmap.write_to(&mut output, ImageFormat::Png).ok()?;
    Some(output.into_inner())
}
