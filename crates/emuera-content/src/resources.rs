use std::{cell::Cell, collections::{HashMap, hash_map::Entry}, fs, path::{Path, PathBuf}};

use emuera_core::{Config, DiagnosticSink, EmueraError, ScriptPosition, UseLanguage, WarningLevel, decode_era_bytes};
use image::RgbaImage;

use crate::{ColorMatrix, GraphicsImage, MAX_IMAGE_SIZE, Rect, image_ops::{get_color, image_rect, png}};

#[derive(Debug, Clone)]
pub struct ConstImage {
    pub bitmap: RgbaImage,
}

impl ConstImage {
    pub fn load(path: impl AsRef<Path>) -> image::ImageResult<Self> {
        Ok(Self { bitmap: image::open(path)?.to_rgba8() })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpriteSource {
    File(String),
    Graphics { id: i32, epoch: u64 },
}

impl SpriteSource {
    fn bitmap<'a>(&self, content: &'a ContentStore) -> Option<&'a RgbaImage> {
        match self {
            Self::File(path) => content.const_images.get(path).map(|image| &image.bitmap),
            Self::Graphics { id, epoch } => content.graphics.get(id)
                .filter(|image| image.epoch == *epoch)?.bitmap(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SpriteF {
    pub parent: String,
    pub src_rect: Rect,
    pub dest_base_size: (i32, i32),
    pub dest_base_pos: (i32, i32),
}

#[derive(Debug, Clone)]
pub struct SpriteG {
    pub graphics_id: i32,
    pub graphics_epoch: u64,
    pub src_rect: Rect,
    pub dest_base_size: (i32, i32),
    pub dest_base_pos: (i32, i32),
}

impl SpriteG {
    pub fn new(graphics: &GraphicsImage, src_rect: Rect) -> Self {
        Self {
            graphics_id: graphics.id,
            graphics_epoch: graphics.epoch,
            src_rect,
            dest_base_size: (src_rect.w.saturating_abs(), src_rect.h.saturating_abs()),
            dest_base_pos: (0, 0),
        }
    }

    fn source(&self) -> SpriteSource {
        SpriteSource::Graphics { id: self.graphics_id, epoch: self.graphics_epoch }
    }

    pub fn is_created(&self, content: &ContentStore) -> bool {
        self.source().bitmap(content).is_some()
    }
}

#[derive(Debug, Clone)]
pub struct AnimeFrame {
    pub source: Option<SpriteSource>,
    pub src_rect: Rect,
    pub offset: (i32, i32),
    pub delay_ms: u64,
}

#[derive(Debug, Clone)]
pub struct SpriteAnime {
    pub dest_base_size: (i32, i32),
    pub dest_base_pos: (i32, i32),
    frames: Vec<AnimeFrame>,
    total_time_ms: u64,
    start_time_ms: Cell<Option<u64>>,
}

impl SpriteAnime {
    pub fn new(w: i32, h: i32) -> Self {
        Self {
            dest_base_size: (w, h),
            dest_base_pos: (0, 0),
            frames: Vec::new(),
            total_time_ms: 0,
            start_time_ms: Cell::new(None),
        }
    }

    pub fn add_frame(&mut self, source: SpriteSource, mut src_rect: Rect, mut offset: (i32, i32), delay_ms: i32) {
        let bounds = Rect::new(0, 0, self.dest_base_size.0, self.dest_base_size.1);
        let placed = Rect::new(offset.0, offset.1, src_rect.w, src_rect.h);
        let source = placed.intersection(bounds).map(|clipped| {
            offset = (clipped.x, clipped.y);
            // Emuera clips the size and destination while retaining the source origin.
            src_rect.w = clipped.w;
            src_rect.h = clipped.h;
            source
        });
        let delay_ms = delay_ms.max(1) as u64;
        self.total_time_ms += delay_ms;
        self.frames.push(AnimeFrame { source, src_rect, offset, delay_ms });
    }

    pub fn reset_time(&self) {
        self.start_time_ms.set(None);
    }

    pub fn active_frame(&self, now_ms: u64) -> Option<&AnimeFrame> {
        if self.total_time_ms == 0 {
            return None;
        }
        let start = self.start_time_ms.get().unwrap_or_else(|| {
            self.start_time_ms.set(Some(now_ms));
            now_ms
        });
        let mut elapsed = now_ms.saturating_sub(start) % self.total_time_ms;
        for frame in &self.frames {
            if elapsed <= frame.delay_ms {
                return Some(frame);
            }
            elapsed -= frame.delay_ms;
        }
        None
    }
}

#[derive(Debug, Clone)]
pub enum Sprite {
    SpriteF(SpriteF),
    SpriteG(SpriteG),
    SpriteAnime(SpriteAnime),
}

impl Sprite {
    pub fn is_created(&self, content: &ContentStore) -> bool {
        match self {
            Self::SpriteF(sprite) => content.const_images.contains_key(&sprite.parent),
            Self::SpriteG(sprite) => sprite.is_created(content),
            Self::SpriteAnime(_) => true,
        }
    }

    pub fn size(&self) -> (i32, i32) {
        match self {
            Self::SpriteF(sprite) => sprite.dest_base_size,
            Self::SpriteG(sprite) => sprite.dest_base_size,
            Self::SpriteAnime(sprite) => sprite.dest_base_size,
        }
    }

    pub fn dest_base_pos(&self) -> (i32, i32) {
        match self {
            Self::SpriteF(sprite) => sprite.dest_base_pos,
            Self::SpriteG(sprite) => sprite.dest_base_pos,
            Self::SpriteAnime(sprite) => sprite.dest_base_pos,
        }
    }

    fn single_source<'a>(&self, content: &'a ContentStore) -> Option<(&'a RgbaImage, Rect, (i32, i32))> {
        match self {
            Self::SpriteF(sprite) => Some((
                &content.const_images.get(&sprite.parent)?.bitmap,
                sprite.src_rect, sprite.dest_base_pos,
            )),
            Self::SpriteG(sprite) => Some((
                sprite.source().bitmap(content)?, sprite.src_rect, sprite.dest_base_pos,
            )),
            Self::SpriteAnime(_) => None,
        }
    }

    pub(crate) fn draw_plan<'a>(&self, content: &'a ContentStore, dest: Rect, now_ms: u64) -> Option<(&'a RgbaImage, Rect, Rect)> {
        self.draw_plan_with_offset(content, dest, now_ms, true)
    }

    pub(crate) fn draw_plan_with_offset<'a>(
        &self,
        content: &'a ContentStore,
        mut dest: Rect,
        now_ms: u64,
        include_base_pos: bool,
    ) -> Option<(&'a RgbaImage, Rect, Rect)> {
        if let Self::SpriteAnime(sprite) = self {
            let frame = sprite.active_frame(now_ms)?;
            let image = frame.source.as_ref()?.bitmap(content)?;
            let (w, h) = sprite.dest_base_size;
            if w == 0 || h == 0 {
                return None;
            }
            let (x, y) = if include_base_pos { sprite.dest_base_pos } else { (0, 0) };
            dest.x = dest.x.saturating_add(scale(i64::from(x) + i64::from(frame.offset.0), dest.w, w));
            dest.y = dest.y.saturating_add(scale(i64::from(y) + i64::from(frame.offset.1), dest.h, h));
            dest.w = scale(i64::from(frame.src_rect.w), dest.w, w);
            dest.h = scale(i64::from(frame.src_rect.h), dest.h, h);
            return Some((image, dest, frame.src_rect));
        }
        let (image, src, pos) = self.single_source(content)?;
        if src.w == 0 || src.h == 0 {
            return None;
        }
        if include_base_pos {
            dest.x = dest.x.saturating_add(scale(i64::from(pos.0), dest.w, src.w));
            dest.y = dest.y.saturating_add(scale(i64::from(pos.1), dest.h, src.h));
        }
        Some((image, dest, src))
    }
}

fn scale(value: i64, dest: i32, source: i32) -> i32 {
    (i128::from(value) * i128::from(dest) / i128::from(source))
        .clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32
}

#[derive(Debug, Default)]
pub struct ContentStore {
    const_images: HashMap<String, ConstImage>,
    sprites: HashMap<String, Sprite>,
    graphics: HashMap<i32, GraphicsImage>,
    graphics_epoch: u64,
    asset_revision: u64,
    /// Fonts for GDRAWTEXT / GGETTEXTSIZE (game `font/` folder, then system fonts).
    pub fonts: crate::FontStore,
}

impl ContentStore {
    pub fn asset_revision(&self) -> u64 {
        self.asset_revision
    }

    pub fn graphics(&self, id: i32) -> Option<&GraphicsImage> {
        self.graphics.get(&id)
    }

    pub fn graphics_mut(&mut self, id: i32) -> &mut GraphicsImage {
        self.asset_revision = self.asset_revision.wrapping_add(1);
        self.graphics.entry(id).or_insert_with(|| GraphicsImage::with_epoch(id, self.graphics_epoch))
    }

    pub fn sprite(&self, name: &str) -> Option<&Sprite> {
        self.sprites.get(&name.to_uppercase())
    }

    pub fn sprite_mut(&mut self, name: &str) -> Option<&mut Sprite> {
        self.asset_revision = self.asset_revision.wrapping_add(1);
        self.sprites.get_mut(&name.to_uppercase())
    }

    pub fn insert_sprite(&mut self, name: &str, sprite: Sprite) {
        self.asset_revision = self.asset_revision.wrapping_add(1);
        self.sprites.insert(name.to_uppercase(), sprite);
    }

    /// EM+EE `SPRITEDISPOSEALL`: disposes sprites made by ERB (SpriteG / animations), and with
    /// `include_csv` also the resource-CSV sprites. Returns how many were removed.
    pub fn sprite_dispose_all(&mut self, include_csv: bool) -> usize {
        let before = self.sprites.len();
        self.sprites.retain(|_, s| !include_csv && matches!(s, Sprite::SpriteF(_)));
        let removed = before - self.sprites.len();
        if removed > 0 {
            self.asset_revision = self.asset_revision.wrapping_add(1);
        }
        removed
    }

    pub fn sprite_dispose(&mut self, name: &str) -> bool {
        let removed = self.sprites.remove(&name.to_uppercase()).is_some();
        if removed {
            self.asset_revision = self.asset_revision.wrapping_add(1);
        }
        removed
    }

    /// Intentional parity improvement over C# `Creator.Method.cs:3283` (whose missing parens
    /// around `<<` caused precedence garbage): returns true `0xAARRGGBB` matching `GGETCOLOR`.
    pub fn sprite_get_color(&self, name: &str, x: i32, y: i32) -> Result<u32, EmueraError> {
        let Some(sprite) = self.sprite(name) else { return Ok(0) };
        if matches!(sprite, Sprite::SpriteAnime(_)) {
            return Err(EmueraError::code("SPRITEGETCOLOR does not support animated sprites"));
        }
        Ok(sprite.single_source(self).map_or(0, |(bitmap, src, _)| {
            get_color(bitmap, i64::from(src.x) + i64::from(x), i64::from(src.y) + i64::from(y))
        }))
    }

    pub fn sprite_size(&self, name: &str) -> Option<(i32, i32)> {
        let sprite = self.sprite(name)?;
        sprite.is_created(self).then(|| sprite.size())
    }

    /// Declared `DestBaseSize` regardless of whether a backing graphics bitmap is currently created.
    pub fn sprite_base_size(&self, name: &str) -> Option<(i32, i32)> {
        self.sprite(name).map(Sprite::size)
    }

    /// Configured `DestBasePosition` offset (`SPRITESETPOS` / `SPRITEMOVE` / CSV columns 6..=7).
    pub fn sprite_pos(&self, name: &str) -> Option<(i32, i32)> {
        self.sprite(name).map(Sprite::dest_base_pos)
    }

    pub fn draw_graphics(&mut self, dest_id: i32, src_id: i32, dest: Rect, src: Rect, cm: Option<&ColorMatrix>) {
        self.asset_revision = self.asset_revision.wrapping_add(1);
        if dest_id == src_id {
            if let Some(image) = self.graphics.get_mut(&dest_id) {
                image.g_draw_self(dest, src, cm);
            }
        } else if let [Some(target), Some(source)] = self.graphics.get_disjoint_mut([&dest_id, &src_id]) {
            target.g_draw_g(source, dest, src, cm);
        }
    }

    pub fn draw_graphics_with_mask(&mut self, dest_id: i32, src_id: i32, mask_id: i32, x: i32, y: i32) {
        self.asset_revision = self.asset_revision.wrapping_add(1);
        // Removing the target gives independent access to the other inputs.
        let Some(mut target) = self.graphics.remove(&dest_id) else { return };
        let original = (dest_id == src_id || dest_id == mask_id).then(|| target.canvas.clone());
        let bitmap = |id| {
            if id == dest_id { original.as_ref() } else { self.graphics.get(&id)?.bitmap() }
        };
        if let (Some(src), Some(mask)) = (bitmap(src_id), bitmap(mask_id)) {
            target.draw_mask(src, mask, x, y);
        }
        self.graphics.insert(dest_id, target);
    }

    pub fn draw_sprite(&mut self, dest_id: i32, name: &str, dest: Rect, cm: Option<&ColorMatrix>, now_ms: u64) {
        self.asset_revision = self.asset_revision.wrapping_add(1);
        // Take the target out so the source bitmap can be borrowed instead of cloned (a sheet
        // image is often megabytes and games draw dozens of sprites per screen).
        let Some(mut target) = self.graphics.remove(&dest_id) else { return };
        let drawn = match self.sprite(name) {
            Some(sprite) => match sprite.draw_plan(self, dest, now_ms) {
                Some((bitmap, dest, source)) => {
                    target.draw(bitmap, dest, source, cm);
                    true
                }
                None => false,
            },
            None => true,
        };
        self.graphics.insert(dest_id, target);
        if drawn {
            return;
        }
        // The sprite's source may be the target itself (not borrowable while taken out).
        let Some(sprite) = self.sprite(name) else { return };
        let Some((bitmap, dest, source)) = sprite.draw_plan(self, dest, now_ms) else { return };
        let bitmap = bitmap.clone();
        if let Some(target) = self.graphics.get_mut(&dest_id) {
            target.draw(&bitmap, dest, source, cm);
        }
    }

    pub fn render_sprite_png(&mut self, name: &str, now_ms: u64) -> Option<Vec<u8>> {
        self.sprite_png(name, now_ms)
    }

    pub(crate) fn sprite_png(&self, name: &str, now_ms: u64) -> Option<Vec<u8>> {
        let sprite = self.sprite(name)?;
        let (w, h) = self.sprite_size(name)?;
        let mut target = GraphicsImage::new(0);
        // Resource images above MAX_IMAGE_SIZE remain usable.
        if w <= 0 || h <= 0 {
            return None;
        }
        target.g_create_from_image(RgbaImage::new(w as u32, h as u32));
        if let Some((bitmap, dest, source)) = sprite.draw_plan_with_offset(self, Rect::new(0, 0, w, h), now_ms, false) {
            target.draw(bitmap, dest, source, None);
        }
        png(&target.canvas)
    }

    /// Encodes the current bitmap of a created graphics slot.
    pub fn render_graphics_png(&self, id: i32) -> Option<Vec<u8>> {
        png(self.graphics(id)?.bitmap()?)
    }

    pub fn unload_contents(&mut self) {
        self.const_images.clear();
        self.sprites.clear();
        self.unload_graphic_list();
    }

    pub fn unload_graphic_list(&mut self) {
        self.asset_revision = self.asset_revision.wrapping_add(1);
        self.graphics_epoch = self.graphics.values().map(|image| image.epoch)
            .fold(self.graphics_epoch, u64::max) + 1;
        self.graphics.clear();
    }

    pub fn load_contents(&mut self, game_dir: impl AsRef<Path>, _config: &Config, diag: &mut DiagnosticSink) -> Result<(), EmueraError> {
        self.fonts = crate::FontStore::new(Some(game_dir.as_ref().join("font")));
        let root = game_dir.as_ref().join("resources");
        if !root.try_exists()? {
            return Ok(());
        }
        let mut paths = Vec::new();
        csv_paths(&root, &mut paths)?;
        let texts = paths
            .iter()
            .map(|path| Ok(decode_era_bytes(&fs::read(path)?, UseLanguage::Japanese)))
            .collect::<Result<Vec<_>, EmueraError>>()?;
        // Decoding the images dominates startup for variants with hundreds of them, and each is
        // independent: decode every referenced file up front on worker threads. `load_csv` still
        // walks the lines in order and only takes the decoded image where it would have loaded it,
        // so sprites and warnings are unchanged.
        let mut decoded = self.decode_referenced_images(&paths, &texts);
        for (path, text) in paths.iter().zip(&texts) {
            self.load_csv(path, text, &mut decoded, diag);
        }
        Ok(())
    }

    /// Decodes (in parallel) every image file the resource CSVs refer to that is not loaded yet,
    /// keyed like `const_images`.
    fn decode_referenced_images(
        &self,
        paths: &[PathBuf],
        texts: &[String],
    ) -> HashMap<String, image::ImageResult<ConstImage>> {
        let mut seen = std::collections::HashSet::new();
        let mut wanted: Vec<(String, PathBuf)> = Vec::new();
        for (path, text) in paths.iter().zip(texts) {
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with(';') {
                    continue;
                }
                let tokens: Vec<_> = line.split(',').collect();
                let [name, arg2, ..] = tokens.as_slice() else { continue };
                if name.trim().is_empty() || arg2.is_empty() || arg2.eq_ignore_ascii_case("ANIME") || !arg2.contains('.') {
                    continue;
                }
                let (parent, parent_path) = image_key(path, arg2);
                if !self.const_images.contains_key(&parent) && seen.insert(parent.clone()) {
                    let resolved = resolve_image(&parent, parent_path);
                    wanted.push((parent, resolved));
                }
            }
        }
        let images = emuera_core::parallel::map_ordered(&wanted, |(_, resolved)| ConstImage::load(resolved));
        wanted.into_iter().map(|(parent, _)| parent).zip(images).collect()
    }

    fn load_csv(
        &mut self,
        path: &Path,
        text: &str,
        decoded: &mut HashMap<String, image::ImageResult<ConstImage>>,
        diag: &mut DiagnosticSink,
    ) {
        let filename = path.file_name().unwrap_or_default().to_string_lossy();
        let mut current_anime = None;
        let mut duplicate_anime = false;
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            let tokens: Vec<_> = line.split(',').collect();
            let [name, arg2, ..] = tokens.as_slice() else { continue };
            let name = name.trim().to_uppercase();
            if name.is_empty() || arg2.is_empty() {
                continue;
            }
            let pos = ScriptPosition::new(filename.as_ref(), (index + 1) as i32);
            let mut warn = |message| diag.warn(message, Some(pos.clone()), WarningLevel::Warn);
            let sprite = if arg2.eq_ignore_ascii_case("ANIME") {
                let Some([w, h]) = numbers(&tokens, 2)
                    .filter(|size| size.iter().all(|d| (1..=MAX_IMAGE_SIZE).contains(d)))
                else {
                    warn(format!("Invalid animation size: {name}"));
                    continue;
                };
                Sprite::SpriteAnime(SpriteAnime::new(w, h))
            } else {
                if !arg2.contains('.') {
                    warn(format!("Image filename lacks an extension: {arg2}"));
                    continue;
                }
                let (parent, parent_path) = image_key(path, arg2);
                if let Entry::Vacant(entry) = self.const_images.entry(parent.clone()) {
                    let loaded = decoded.remove(&parent).unwrap_or_else(|| ConstImage::load(&resolve_image(&parent, parent_path)));
                    let image = match loaded {
                        Ok(image) => image,
                        Err(error) => {
                            warn(format!("Could not load image {arg2}: {error}"));
                            continue;
                        }
                    };
                    let bounds = image_rect(&image.bitmap);
                    if bounds.w > MAX_IMAGE_SIZE || bounds.h > MAX_IMAGE_SIZE {
                        warn(format!("Image dimensions exceed {MAX_IMAGE_SIZE}: {arg2}"));
                    }
                    entry.insert(image);
                }
                let bounds = image_rect(&self.const_images[&parent].bitmap);
                let src_rect = numbers(&tokens, 2).map_or(bounds, |[x, y, w, h]| Rect::new(x, y, w, h));
                if src_rect.intersection(bounds).is_none() {
                    warn(format!("Invalid sprite rectangle: {name}"));
                    continue;
                }
                let [x, y] = numbers(&tokens, 6).unwrap_or_default();
                let delay = match tokens.get(8).map(|value| value.trim().parse::<i32>()) {
                    Some(Ok(delay)) if delay <= 0 => {
                        warn(format!("Invalid frame delay: {name}"));
                        continue;
                    }
                    Some(Ok(delay)) => delay,
                    Some(Err(_)) => 1,
                    None => 1000,
                };
                if current_anime.as_ref() == Some(&name) {
                    if !duplicate_anime && let Some(Sprite::SpriteAnime(anime)) = self.sprites.get_mut(&name) {
                        anime.add_frame(SpriteSource::File(parent), src_rect, (x, y), delay);
                    }
                    continue;
                }
                Sprite::SpriteF(SpriteF {
                    parent, src_rect, dest_base_size: (src_rect.w, src_rect.h), dest_base_pos: (x, y),
                })
            };
            let is_anime = matches!(sprite, Sprite::SpriteAnime(_));
            current_anime = is_anime.then(|| name.clone());
            duplicate_anime = false;
            match self.sprites.entry(name) {
                Entry::Vacant(entry) => { entry.insert(sprite); }
                Entry::Occupied(entry) => {
                    // A duplicate declaration consumes its own continuation lines.
                    duplicate_anime = is_anime;
                    diag.warn(format!("Duplicate sprite: {}", entry.key()), Some(pos), WarningLevel::Info);
                }
            }
        }
    }
}

/// `const_images` key (upper-cased path) and the path as written for an image named in a
/// resource CSV (relative to that CSV). No file system access: variants list the same sheet for
/// thousands of sprites, so the existence check is left to [`resolve_image`] for new keys only.
fn image_key(csv_path: &Path, name: &str) -> (String, PathBuf) {
    let parent_path = csv_path.parent().unwrap_or_else(|| Path::new("")).join(name.replace('\\', std::path::MAIN_SEPARATOR_STR));
    let parent = parent_path.to_string_lossy().to_uppercase();
    (parent, parent_path)
}

/// The file to open for [`image_key`]'s result: the path as written, else the upper-cased one.
fn resolve_image(parent: &str, parent_path: PathBuf) -> PathBuf {
    if parent_path.is_file() { parent_path } else { PathBuf::from(parent) }
}

fn numbers<const N: usize>(tokens: &[&str], first: usize) -> Option<[i32; N]> {
    let mut values = [0; N];
    for (out, token) in values.iter_mut().zip(tokens.get(first..first + N)?) {
        *out = token.trim().parse().ok()?;
    }
    Some(values)
}

fn csv_paths(dir: &Path, paths: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut files = Vec::new();
    let mut subdirs = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            subdirs.push(path);
        } else if kind.is_file() && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("csv")) {
            files.push(path);
        }
    }
    let key = |p: &Path| p.to_string_lossy().to_lowercase();
    files.sort_by_key(|a| key(a));
    subdirs.sort_by_key(|a| key(a));
    paths.extend(files);
    for sub in subdirs {
        csv_paths(&sub, paths)?;
    }
    Ok(())
}
