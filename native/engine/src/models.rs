//! The models Tabwise can download: small base models (they continue text instead of answering it, which is exactly
//! what a suggestion is, and they need no chat template). Same files as the Mac app's catalog.

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogModel {
    pub id: &'static str,
    pub name: &'static str,
    pub repository: &'static str,
    pub file: &'static str,
    pub size_mb: u32,
}

pub const CATALOG: &[CatalogModel] = &[
    CatalogModel {
        id: "qwen3-0.6b",
        name: "Qwen3 0.6B Base (snelst)",
        repository: "mradermacher/Qwen3-0.6B-Base-i1-GGUF",
        file: "Qwen3-0.6B-Base.i1-Q4_K_M.gguf",
        size_mb: 400,
    },
    CatalogModel {
        id: "qwen3-1.7b",
        name: "Qwen3 1.7B Base (snel en goed)",
        repository: "mradermacher/Qwen3-1.7B-Base-i1-GGUF",
        file: "Qwen3-1.7B-Base.i1-Q4_K_M.gguf",
        size_mb: 1100,
    },
    CatalogModel {
        id: "gemma3-1b",
        name: "Gemma 3 1B",
        repository: "mradermacher/gemma-3-1b-pt-i1-GGUF",
        file: "gemma-3-1b-pt.i1-Q4_K_M.gguf",
        size_mb: 810,
    },
    CatalogModel {
        id: "qwen3-4b",
        name: "Qwen3 4B Base (beste suggesties)",
        repository: "mradermacher/Qwen3-4B-Base-i1-GGUF",
        file: "Qwen3-4B-Base.i1-Q4_K_M.gguf",
        size_mb: 2500,
    },
    CatalogModel {
        id: "gemma3-4b",
        name: "Gemma 3 4B (beter Nederlands, trager)",
        repository: "mradermacher/gemma-3-4b-pt-i1-GGUF",
        file: "gemma-3-4b-pt.i1-Q4_K_M.gguf",
        size_mb: 2500,
    },
    CatalogModel {
        id: "qwen3.5-0.8b",
        name: "Qwen3.5 0.8B Base",
        repository: "mradermacher/Qwen3.5-0.8B-Base-i1-GGUF",
        file: "Qwen3.5-0.8B-Base.i1-Q4_K_M.gguf",
        size_mb: 560,
    },
    CatalogModel {
        id: "qwen3.5-2b",
        name: "Qwen3.5 2B Base",
        repository: "mradermacher/Qwen3.5-2B-Base-i1-GGUF",
        file: "Qwen3.5-2B-Base.i1-Q4_K_M.gguf",
        size_mb: 1300,
    },
    CatalogModel {
        id: "qwen3.5-4b",
        name: "Qwen3.5 4B Base",
        repository: "mradermacher/Qwen3.5-4B-Base-i1-GGUF",
        file: "Qwen3.5-4B-Base.i1-Q4_K_M.gguf",
        size_mb: 2700,
    },
    CatalogModel {
        id: "gemma4-e2b",
        name: "Gemma 4 E2B",
        repository: "mradermacher/gemma-4-E2B-i1-GGUF",
        file: "gemma-4-E2B.i1-Q4_K_M.gguf",
        size_mb: 3400,
    },
];

impl CatalogModel {
    pub fn url(&self) -> String {
        format!("https://huggingface.co/{}/resolve/main/{}", self.repository, self.file)
    }

    pub fn path(&self) -> PathBuf {
        crate::paths::models_dir().join(self.file)
    }

    pub fn by_id(id: &str) -> Option<&'static CatalogModel> {
        CATALOG.iter().find(|m| m.id.eq_ignore_ascii_case(id))
    }
}

/// The GPU "auto" can count on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gpu {
    None,
    Integrated,
    /// A graphics card with this many MB free.
    Card(u64),
}

/// What "auto" means: the 4B model on a graphics card with room for it (about 130 ms a suggestion on a laptop RTX
/// 3050), the 1.7B one on a small card (about 65 ms there), the 0.6B one on integrated graphics and the CPU.
///
/// Integrated graphics and the CPU are too slow for the 1.7B one: on a Core Ultra 5 225U (Arrow Lake-U) it takes a
/// median 390 ms a suggestion on the GPU and 303 ms on the CPU, the 0.6B one 132 ms on the CPU. The 0.6B one still
/// writes plain, correct Dutch ("voor de volgende week", "om half acht"); the 1.7B one is better at longer phrases.
pub fn auto_model(gpu: Gpu) -> &'static CatalogModel {
    let id = match gpu {
        Gpu::Card(free) if free >= 3000 => "qwen3-4b",
        Gpu::Card(_) => "qwen3-1.7b",
        Gpu::Integrated | Gpu::None => "qwen3-0.6b",
    };
    CatalogModel::by_id(id).expect("catalog")
}

/// The model the config asks for: a catalog model (maybe still to download) or a file of the user's own.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelChoice {
    Catalog(&'static CatalogModel),
    File(PathBuf),
}

impl ModelChoice {
    pub fn from_config(value: &str, gpu: Gpu) -> Self {
        let value = value.trim();
        if value.is_empty() || value.eq_ignore_ascii_case("auto") {
            return Self::Catalog(auto_model(gpu));
        }
        if let Some(model) = CatalogModel::by_id(value) {
            return Self::Catalog(model);
        }
        Self::File(PathBuf::from(value))
    }

    pub fn label(&self) -> String {
        match self {
            Self::Catalog(m) => m.name.to_string(),
            Self::File(p) => p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices() {
        assert_eq!(auto_model(Gpu::Card(3370)).id, "qwen3-4b");
        assert_eq!(auto_model(Gpu::Card(2000)).id, "qwen3-1.7b");
        assert_eq!(auto_model(Gpu::Integrated).id, "qwen3-0.6b");
        assert_eq!(auto_model(Gpu::None).id, "qwen3-0.6b");
        assert_eq!(ModelChoice::from_config("QWEN3-4B", Gpu::None), ModelChoice::Catalog(CatalogModel::by_id("qwen3-4b").unwrap()));
        assert!(matches!(ModelChoice::from_config("C:/x.gguf", Gpu::None), ModelChoice::File(_)));
    }
}
