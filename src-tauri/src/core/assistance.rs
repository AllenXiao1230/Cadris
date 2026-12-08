use crate::{
    core::{
        paths::{library_photo_path, modified_at, unique_library_paths},
        scan::SCAN_POOL,
        thumbnails::{thumbnail_path, valid_thumbnail_cache},
    },
    models::{AssistanceResult, ThumbnailVariant},
};
use image::ImageDecoder;
use rayon::prelude::*;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

fn preferred_analysis_source(root: &Path, relative_path: &str, original: &Path) -> PathBuf {
    if let Ok(metadata) = fs::metadata(original) {
        let size = metadata.len();
        let mtime = modified_at(&metadata);
        for profile in ["balanced", "speed", "quality"] {
            let candidate = thumbnail_path(
                root,
                relative_path,
                size,
                mtime,
                ThumbnailVariant::Grid,
                profile,
            );
            if valid_thumbnail_cache(&candidate) {
                return candidate;
            }
        }
    }
    original.to_path_buf()
}

fn average_hash(path: &Path) -> Option<(u64, f32, f32)> {
    let reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut image = image::DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    let image = image
        .resize_exact(16, 16, image::imageops::FilterType::Triangle)
        .to_luma8();
    let values = image
        .pixels()
        .map(|pixel| pixel[0] as f32)
        .collect::<Vec<_>>();
    let mean = values.iter().sum::<f32>() / values.len() as f32;
    let variance = values
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f32>()
        / values.len() as f32;
    let mut hash = 0_u64;
    for row in 0..8 {
        for column in 0..8 {
            let left = image.get_pixel(column * 2, row * 2)[0];
            let right = image.get_pixel(column * 2 + 1, row * 2)[0];
            if left > right {
                hash |= 1 << (row * 8 + column);
            }
        }
    }
    Some((hash, mean, variance))
}

struct SimilarityNode {
    hash: u64,
    paths: Vec<String>,
    children: HashMap<u32, usize>,
}

pub struct SimilarityIndex {
    nodes: Vec<SimilarityNode>,
    root: Option<usize>,
}

impl SimilarityIndex {
    pub fn from_entries(entries: &[(String, (u64, f32, f32))]) -> Self {
        let mut index = Self {
            nodes: Vec::new(),
            root: None,
        };
        for (path, (hash, _, _)) in entries {
            index.insert(path.clone(), *hash);
        }
        index
    }

    fn insert(&mut self, path: String, hash: u64) {
        let Some(mut node_index) = self.root else {
            self.nodes.push(SimilarityNode {
                hash,
                paths: vec![path],
                children: HashMap::new(),
            });
            self.root = Some(0);
            return;
        };
        loop {
            let node = &mut self.nodes[node_index];
            let distance = (node.hash ^ hash).count_ones();
            if distance == 0 {
                node.paths.push(path);
                return;
            }
            if let Some(next) = node.children.get(&distance) {
                node_index = *next;
                continue;
            }
            let next = self.nodes.len();
            self.nodes.push(SimilarityNode {
                hash,
                paths: vec![path],
                children: HashMap::new(),
            });
            self.nodes[node_index].children.insert(distance, next);
            return;
        }
    }

    pub fn similar_path(&self, target_path: &str, target_hash: u64) -> Option<String> {
        let mut pending = self.root.into_iter().collect::<Vec<_>>();
        while let Some(node_index) = pending.pop() {
            let node = &self.nodes[node_index];
            let distance = (node.hash ^ target_hash).count_ones();
            if distance <= 7 {
                if distance > 0 {
                    return node.paths.first().cloned();
                }
                if let Some(path) = node.paths.iter().find(|path| path.as_str() != target_path) {
                    return Some(path.clone());
                }
            }
            let minimum = distance.saturating_sub(7);
            let maximum = distance + 7;
            pending.extend(node.children.iter().filter_map(|(edge, child)| {
                (*edge >= minimum && *edge <= maximum).then_some(*child)
            }));
        }
        None
    }
}

pub fn analyze_library_assistance(
    root_path: &Path,
    relative_paths: Vec<String>,
) -> Result<Vec<AssistanceResult>, String> {
    let paths = unique_library_paths(root_path, relative_paths)?;
    let entries = SCAN_POOL.install(|| {
        paths
            .into_par_iter()
            .filter_map(|relative_path| {
                let original = library_photo_path(root_path, &relative_path).ok()?;
                let source = preferred_analysis_source(root_path, &relative_path, &original);
                average_hash(&source).map(|metrics| (relative_path, metrics))
            })
            .collect::<Vec<_>>()
    });
    let similarity_index = SimilarityIndex::from_entries(&entries);
    let mut result = Vec::with_capacity(entries.len());
    for (relative_path, (hash, mean, variance)) in &entries {
        let group = similarity_index
            .similar_path(relative_path, *hash)
            .map(|other_path| format!("相似：{other_path}"));
        result.push(AssistanceResult {
            relative_path: relative_path.clone(),
            blur_hint: *variance < 120.0,
            exposure_hint: (*mean < 38.0)
                .then_some("偏暗".into())
                .or_else(|| (*mean > 218.0).then_some("偏亮".into())),
            similar_group: group,
            eye_hint: None,
        });
    }
    Ok(result)
}
