//! Choosing models.

use crate::client::{Client, is_cloud_name};
use crate::{AiError, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;
use ts_rs::TS;

const DEFAULT: &str = include_str!("../../../config/models.toml");

/// `models.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelConfig {
    registry: String,
    reuse_families: Vec<String>,
    chat: Vec<ChatChoice>,
    embedding: EmbeddingChoice,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChatChoice {
    min_memory_gb: u64,
    model: String,
    free_disk_gb: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct EmbeddingChoice {
    model: String,
    free_disk_gb: u64,
}

/// A model to download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "ModelSuggestion")]
pub struct Suggestion {
    /// Name with tag.
    pub model: String,
    /// Required free space, GB.
    pub free_disk_gb: u64,
}

/// What AI features can use.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AiStatus {
    /// Ollama answers.
    pub running: bool,
    /// Usable installed chat models.
    pub chat_models: Vec<String>,
    /// Chat model in use.
    pub chat: Option<String>,
    /// Embedding model in use.
    pub embedding: Option<String>,
    /// Chat model to download when none is suitable.
    pub suggest_chat: Option<Suggestion>,
    /// Embedding model to download when it is missing.
    pub suggest_embedding: Option<Suggestion>,
}

impl ModelConfig {
    /// Reads the user's file if there is one, otherwise the built-in list.
    pub fn load(user_file: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(user_file).unwrap_or_else(|_| DEFAULT.into());
        let c: Self = toml::from_str(&text).map_err(|e| AiError::Config(e.to_string()))?;
        let names = c.chat.iter().map(|m| &m.model).chain([&c.embedding.model]);
        if let Some(m) = names.into_iter().find(|m| is_cloud_name(m)) {
            return Err(AiError::CloudModel(m.clone()));
        }
        if !c.registry.starts_with("https://") {
            return Err(AiError::Config("registry must use https".into()));
        }
        Ok(c)
    }

    /// The chat model for this much memory; `None` below the smallest entry.
    fn for_memory(&self, bytes: u64) -> Option<Suggestion> {
        // Macs report slightly less than the nominal size.
        let gb = (bytes as f64 / (1u64 << 30) as f64).round() as u64;
        self.chat
            .iter()
            .filter(|c| c.min_memory_gb <= gb)
            .max_by_key(|c| c.min_memory_gb)
            .map(|c| Suggestion {
                model: c.model.clone(),
                free_disk_gb: c.free_disk_gb,
            })
    }

    fn suggestion(&self, model: &str) -> Option<Suggestion> {
        self.chat
            .iter()
            .map(|c| (&c.model, c.free_disk_gb))
            .chain([(&self.embedding.model, self.embedding.free_disk_gb)])
            .find(|(m, _)| *m == model)
            .map(|(m, d)| Suggestion {
                model: m.clone(),
                free_disk_gb: d,
            })
    }

    /// Finds usable models, preferring the user's choice, then the suggested model,
    /// then the largest installed one that fits in memory.
    pub fn status(
        &self,
        client: &Client,
        memory: u64,
        chosen: Option<&str>,
        chosen_embedding: Option<&str>,
    ) -> AiStatus {
        let suggested = self.for_memory(memory);
        let Some(all) = client.installed() else {
            return AiStatus {
                running: false,
                chat_models: vec![],
                chat: None,
                embedding: None,
                suggest_chat: suggested,
                suggest_embedding: self.suggestion(&self.embedding.model),
            };
        };
        let mut local: Vec<_> = all.into_iter().filter(|m| !m.is_cloud()).collect();
        local.sort_by_key(|m| std::cmp::Reverse(m.size));
        let has = |name: &str| local.iter().any(|m| m.name == name);
        let family = |name: &str| {
            let base = name.split(':').next().unwrap_or(name);
            self.reuse_families.iter().any(|f| f == base)
        };
        let chat_models: Vec<String> = local
            .iter()
            .filter(|m| family(&m.name) && m.size < memory / 10 * 7)
            .map(|m| m.name.clone())
            .collect();
        let chat = chosen
            .filter(|c| has(c))
            .or(suggested
                .as_ref()
                .map(|s| s.model.as_str())
                .filter(|s| has(s)))
            .map(str::to_owned)
            .or_else(|| chat_models.first().cloned());
        let embedding = chosen_embedding
            .filter(|c| has(c))
            .or(Some(self.embedding.model.as_str()).filter(|m| has(m)))
            .map(str::to_owned);
        AiStatus {
            running: true,
            suggest_chat: if chat.is_none() { suggested } else { None },
            suggest_embedding: if embedding.is_none() {
                self.suggestion(&self.embedding.model)
            } else {
                None
            },
            chat_models,
            chat,
            embedding,
        }
    }

    /// Checks that a configured tag exists and returns its download size in bytes.
    /// Contacts the Ollama registry, so call it only when the user asks to download.
    pub fn verify(&self, model: &str) -> Result<u64> {
        #[derive(Deserialize)]
        struct Layer {
            size: u64,
        }
        #[derive(Deserialize)]
        struct Manifest {
            layers: Vec<Layer>,
        }
        if self.suggestion(model).is_none() {
            return Err(AiError::Config(format!("“{model}” is not in the list")));
        }
        let (name, tag) = model.split_once(':').unwrap_or((model, "latest"));
        let name = if name.contains('/') {
            name.to_owned()
        } else {
            format!("library/{name}")
        };
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .http_status_as_error(false)
            .build()
            .new_agent();
        let mut r = agent
            .get(format!("{}/v2/{name}/manifests/{tag}", self.registry))
            .header(
                "Accept",
                "application/vnd.docker.distribution.manifest.v2+json",
            )
            .call()
            .map_err(|e| AiError::Ollama(format!("the model list cannot be reached: {e}")))?;
        if !r.status().is_success() {
            return Err(AiError::Ollama(format!(
                "“{model}” does not exist any more. Choose another in models.toml."
            )));
        }
        let m: Manifest = r
            .body_mut()
            .read_json()
            .map_err(|e| AiError::Ollama(e.to_string()))?;
        Ok(m.layers.iter().map(|l| l.size).sum())
    }

    /// Checks free space before a download.
    pub fn check_space(&self, model: &str, free_bytes: u64) -> Result<()> {
        let need = self.suggestion(model).map_or(0, |s| s.free_disk_gb);
        let free = free_bytes / 1_000_000_000;
        if free < need {
            Err(AiError::DiskSpace {
                model: model.into(),
                need,
                free,
            })
        } else {
            Ok(())
        }
    }
}
