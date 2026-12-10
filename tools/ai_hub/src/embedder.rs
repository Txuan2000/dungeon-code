use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::{Context, Result};
use candle_core::{DType, Device};
use fastembed::BertTextEmbedding;

pub struct LocalEmbedder {
    model_name: String,
    hf_repo: String,
    _cache_dir: PathBuf,
    engine: Mutex<Option<BertTextEmbedding>>,
}

impl LocalEmbedder {
    pub fn new(model_name: &str, cache_dir: PathBuf) -> Self {
        let hf_repo = resolve_hf_repo(model_name);
        Self {
            model_name: model_name.to_string(),
            hf_repo,
            _cache_dir: cache_dir,
            engine: Mutex::new(None),
        }
    }

    pub fn model_name(&self) -> &str {
        &self.model_name
    }

    fn ensure_loaded<'a>(
        &'a self,
        guard: &'a mut Option<BertTextEmbedding>,
    ) -> Result<&'a mut BertTextEmbedding> {
        if guard.is_none() {
            let model = BertTextEmbedding::from_hf(&self.hf_repo, &Device::Cpu, DType::F32, 512)
                .with_context(|| {
                    format!(
                        "initialize pure-Rust Candle BERT embedding model '{}' ({})",
                        self.model_name, self.hf_repo
                    )
                })?
                .with_batch_size(16);
            *guard = Some(model);
        }
        Ok(guard.as_mut().expect("initialized"))
    }

    pub fn embed_passages(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let mut guard = self.engine.lock().expect("embedder mutex");
        let model = self.ensure_loaded(&mut guard)?;
        let vecs = model.embed(texts)?;
        Ok(vecs.into_iter().map(l2_normalize).collect())
    }

    pub fn embed_query(&self, query: &str) -> Result<Vec<f32>> {
        let formatted = if self.hf_repo.contains("bge-") && !self.hf_repo.contains("bge-m3") {
            format!("Represent this sentence for searching relevant passages: {query}")
        } else {
            query.to_string()
        };
        let mut guard = self.engine.lock().expect("embedder mutex");
        let model = self.ensure_loaded(&mut guard)?;
        let mut vecs = model.embed(&[formatted])?;
        let vec = vecs.pop().context("empty embedding output")?;
        Ok(l2_normalize(vec))
    }
}

fn resolve_hf_repo(name: &str) -> String {
    match name.trim().to_lowercase().as_str() {
        "bge-small-en-v1.5" | "bge-small" => "BAAI/bge-small-en-v1.5".to_string(),
        "bge-base-en-v1.5" | "bge-base" => "BAAI/bge-base-en-v1.5".to_string(),
        "bge-m3" => "BAAI/bge-m3".to_string(),
        "multilingual-e5-small" | "e5-small" => "intfloat/multilingual-e5-small".to_string(),
        other if other.contains('/') => name.trim().to_string(),
        _ => "BAAI/bge-small-en-v1.5".to_string(),
    }
}

pub fn l2_normalize(mut v: Vec<f32>) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-12 {
        for x in &mut v {
            *x /= norm;
        }
    }
    v
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

pub fn encode_vec(v: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(v.len() * 4);
    for &f in v {
        bytes.extend_from_slice(&f.to_le_bytes());
    }
    bytes
}

pub fn decode_vec(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}
