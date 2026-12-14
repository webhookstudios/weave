//! Non-blocking page, thumbnail, and text-layer cache backed by `RenderPool`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use weave_engine::DocId;
use weave_render::{PageText, RenderPool, RenderRequest, RequestKind};

const MAX_PAGE_TEXTURES: usize = 64;
const MAX_THUMB_TEXTURES: usize = 160;
const MAX_TEXT_PAGES: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PageKey {
    pub doc_id: DocId,
    pub generation: u64,
    pub page: usize,
    pub dpi_bucket: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ThumbKey {
    pub doc_id: DocId,
    pub generation: u64,
    pub page: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextKey {
    pub doc_id: DocId,
    pub generation: u64,
    pub page: usize,
}

struct CachedTex {
    handle: TextureHandle,
    last_used: u64,
}

struct CachedText {
    text: Arc<PageText>,
    last_used: u64,
}

pub struct RenderCache {
    tick: u64,
    pages: HashMap<PageKey, CachedTex>,
    thumbs: HashMap<ThumbKey, CachedTex>,
    texts: HashMap<TextKey, CachedText>,
    errors: HashMap<(DocId, u64, usize), String>,
    desired_pages: HashMap<DocId, Vec<(usize, f32, u32)>>,
    desired_thumbs: HashMap<DocId, Vec<(usize, f32)>>,
    desired_texts: HashMap<DocId, Vec<usize>>,
}

impl Default for RenderCache {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderCache {
    pub fn new() -> Self {
        Self {
            tick: 0,
            pages: HashMap::new(),
            thumbs: HashMap::new(),
            texts: HashMap::new(),
            errors: HashMap::new(),
            desired_pages: HashMap::new(),
            desired_thumbs: HashMap::new(),
            desired_texts: HashMap::new(),
        }
    }

    pub fn begin_frame(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        self.desired_pages.clear();
        self.desired_thumbs.clear();
        self.desired_texts.clear();
    }

    pub fn invalidate_doc(&mut self, doc_id: DocId) {
        self.pages.retain(|k, _| k.doc_id != doc_id);
        self.thumbs.retain(|k, _| k.doc_id != doc_id);
        self.texts.retain(|k, _| k.doc_id != doc_id);
        self.errors.retain(|k, _| k.0 != doc_id);
    }

    pub fn quantize_dpi(dpi: f32) -> u32 {
        (dpi.clamp(24.0, 400.0) / 12.0).round() as u32 * 12
    }

    pub fn request_page(&mut self, key: PageKey) -> Option<&TextureHandle> {
        self.desired_pages
            .entry(key.doc_id)
            .or_default()
            .push((key.page, key.dpi_bucket as f32 / 72.0, key.dpi_bucket));
        if let Some(entry) = self.pages.get_mut(&key) {
            entry.last_used = self.tick;
            return Some(&entry.handle);
        }
        None
    }

    /// Best fallback texture for `page` at any previously rendered scale while the target scale renders.
    pub fn fallback_page(&self, doc_id: DocId, generation: u64, page: usize) -> Option<&TextureHandle> {
        self.pages
            .iter()
            .filter(|(k, _)| k.doc_id == doc_id && k.generation == generation && k.page == page)
            .max_by_key(|(k, _)| k.dpi_bucket)
            .map(|(_, v)| &v.handle)
    }

    pub fn page_error(&self, doc_id: DocId, generation: u64, page: usize) -> Option<&str> {
        self.errors.get(&(doc_id, generation, page)).map(String::as_str)
    }

    pub fn request_thumb(&mut self, key: ThumbKey, scale: f32) -> Option<&TextureHandle> {
        self.desired_thumbs
            .entry(key.doc_id)
            .or_default()
            .push((key.page, scale));
        if let Some(entry) = self.thumbs.get_mut(&key) {
            entry.last_used = self.tick;
            return Some(&entry.handle);
        }
        None
    }

    pub fn request_text(&mut self, key: TextKey) -> Option<Arc<PageText>> {
        self.desired_texts.entry(key.doc_id).or_default().push(key.page);
        if let Some(entry) = self.texts.get_mut(&key) {
            entry.last_used = self.tick;
            return Some(entry.text.clone());
        }
        None
    }

    pub fn get_text_cached(&self, doc_id: DocId, generation: u64, page: usize) -> Option<Arc<PageText>> {
        self.texts
            .get(&TextKey {
                doc_id,
                generation,
                page,
            })
            .map(|c| c.text.clone())
    }

    pub fn sync_pool(&mut self, ctx: &Context, doc_id: DocId, generation: u64, pool: &RenderPool) {
        let mut received_any = false;
        while let Some(res) = pool.try_recv() {
            received_any = true;
            if let Some(err) = res.error {
                if res.request.kind == RequestKind::Pixels && !res.request.preview {
                    self.errors.insert((doc_id, generation, res.request.page), err);
                }
                continue;
            }
            if let Some(text) = res.text {
                let key = TextKey {
                    doc_id,
                    generation,
                    page: res.request.page,
                };
                self.texts.insert(
                    key,
                    CachedText {
                        text,
                        last_used: self.tick,
                    },
                );
                continue;
            }
            if res.width == 0 || res.height == 0 {
                continue;
            }
            let color = unpremultiply_rgba(res.width as usize, res.height as usize, &res.rgba);
            let name = format!("weave-p{}-g{}-{}", res.request.page, generation, res.request.tag);
            let handle = ctx.load_texture(name, color, TextureOptions::LINEAR);
            if res.request.preview {
                let key = ThumbKey {
                    doc_id,
                    generation,
                    page: res.request.page,
                };
                self.thumbs.insert(
                    key,
                    CachedTex {
                        handle,
                        last_used: self.tick,
                    },
                );
            } else {
                let dpi_bucket = Self::quantize_dpi(res.request.scale * 72.0);
                let key = PageKey {
                    doc_id,
                    generation,
                    page: res.request.page,
                    dpi_bucket,
                };
                self.pages.insert(
                    key,
                    CachedTex {
                        handle,
                        last_used: self.tick,
                    },
                );
                self.errors.remove(&(doc_id, generation, res.request.page));
            }
        }

        let queue = self.build_queue(doc_id, generation);
        let pending = !queue.is_empty();
        pool.set_queue(queue);
        if received_any || pending {
            ctx.request_repaint();
        }
        self.evict();
    }

    fn build_queue(&self, doc_id: DocId, generation: u64) -> Vec<RenderRequest> {
        let mut reqs = Vec::new();
        let mut seen_pages = HashSet::new();
        if let Some(list) = self.desired_pages.get(&doc_id) {
            for &(page, scale, dpi_bucket) in list {
                let key = PageKey {
                    doc_id,
                    generation,
                    page,
                    dpi_bucket,
                };
                if !self.pages.contains_key(&key)
                    && !self.errors.contains_key(&(doc_id, generation, page))
                    && seen_pages.insert((page, dpi_bucket))
                {
                    reqs.push(RenderRequest {
                        page,
                        kind: RequestKind::Pixels,
                        tile: None,
                        scale,
                        tag: u64::from(dpi_bucket),
                        preview: false,
                    });
                }
            }
        }
        let mut seen_texts = HashSet::new();
        if let Some(list) = self.desired_texts.get(&doc_id) {
            for &page in list {
                let key = TextKey {
                    doc_id,
                    generation,
                    page,
                };
                if !self.texts.contains_key(&key) && seen_texts.insert(page) {
                    reqs.push(RenderRequest {
                        page,
                        kind: RequestKind::Text,
                        tile: None,
                        scale: 1.0,
                        tag: 1,
                        preview: false,
                    });
                }
            }
        }
        let mut seen_thumbs = HashSet::new();
        if let Some(list) = self.desired_thumbs.get(&doc_id) {
            for &(page, scale) in list {
                let key = ThumbKey {
                    doc_id,
                    generation,
                    page,
                };
                if !self.thumbs.contains_key(&key) && seen_thumbs.insert(page) {
                    reqs.push(RenderRequest {
                        page,
                        kind: RequestKind::Pixels,
                        tile: None,
                        scale,
                        tag: 0,
                        preview: true,
                    });
                }
            }
        }
        reqs
    }

    fn evict(&mut self) {
        evict_oldest(&mut self.pages, MAX_PAGE_TEXTURES, |v| v.last_used);
        evict_oldest(&mut self.thumbs, MAX_THUMB_TEXTURES, |v| v.last_used);
        evict_oldest(&mut self.texts, MAX_TEXT_PAGES, |v| v.last_used);
    }
}

fn evict_oldest<K: Clone + Eq + std::hash::Hash, V>(map: &mut HashMap<K, V>, cap: usize, last_used: fn(&V) -> u64) {
    if map.len() <= cap {
        return;
    }
    let mut order: Vec<(u64, K)> = map.iter().map(|(k, v)| (last_used(v), k.clone())).collect();
    order.sort_by_key(|(tick, _)| *tick);
    let drop_count = map.len() - cap;
    for (_, key) in order.into_iter().take(drop_count) {
        map.remove(&key);
    }
}

fn unpremultiply_rgba(w: usize, h: usize, premul: &[u8]) -> ColorImage {
    let mut out = Vec::with_capacity(w * h * 4);
    for px in premul.as_chunks::<4>().0 {
        let a = px[3];
        if a == 255 || a == 0 {
            out.extend_from_slice(px);
        } else {
            let af = f32::from(a) / 255.0;
            let r = (f32::from(px[0]) / af).round().min(255.0) as u8;
            let g = (f32::from(px[1]) / af).round().min(255.0) as u8;
            let b = (f32::from(px[2]) / af).round().min(255.0) as u8;
            out.extend_from_slice(&[r, g, b, a]);
        }
    }
    ColorImage::from_rgba_unmultiplied([w, h], &out)
}
