use image::{GrayImage, RgbaImage};
use std::collections::HashMap;

pub type TensorMap = HashMap<String, (Vec<usize>, Vec<f32>)>;

/// Ephemeral per-execution store of native image, mask, and tensor handles exposed to Rhai scripts.
pub struct ScriptSessionStore {
    next_handle: i64,
    images: HashMap<i64, RgbaImage>,
    masks: HashMap<i64, GrayImage>,
    tensors: HashMap<i64, TensorMap>,
    output_handle: Option<i64>,
}

impl Default for ScriptSessionStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptSessionStore {
    pub fn new() -> Self {
        Self {
            next_handle: 1,
            images: HashMap::new(),
            masks: HashMap::new(),
            tensors: HashMap::new(),
            output_handle: None,
        }
    }

    fn alloc_handle(&mut self) -> i64 {
        let h = self.next_handle;
        self.next_handle += 1;
        h
    }

    pub fn insert_image(&mut self, img: RgbaImage) -> i64 {
        let h = self.alloc_handle();
        self.images.insert(h, img);
        h
    }

    pub fn get_image(&self, handle: i64) -> Option<&RgbaImage> {
        self.images.get(&handle)
    }

    pub fn insert_mask(&mut self, mask: GrayImage) -> i64 {
        let h = self.alloc_handle();
        self.masks.insert(h, mask);
        h
    }

    pub fn get_mask(&self, handle: i64) -> Option<&GrayImage> {
        self.masks.get(&handle)
    }

    pub fn insert_tensors(&mut self, map: TensorMap) -> i64 {
        let h = self.alloc_handle();
        self.tensors.insert(h, map);
        h
    }

    pub fn get_tensors(&self, handle: i64) -> Option<&TensorMap> {
        self.tensors.get(&handle)
    }

    pub fn set_output_handle(&mut self, handle: i64) -> bool {
        if self.images.contains_key(&handle) {
            self.output_handle = Some(handle);
            true
        } else {
            false
        }
    }

    pub fn take_output_image(&mut self) -> Option<RgbaImage> {
        let h = self.output_handle?;
        self.images.remove(&h)
    }
}
