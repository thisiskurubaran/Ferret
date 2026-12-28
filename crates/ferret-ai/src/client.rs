//! Minimal Ollama client.

use crate::{AiError, Result};
use ferret_core::task::Ctl;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use ureq::Agent;

/// An installed model.
#[derive(Debug, Clone, Deserialize)]
pub struct Installed {
    /// Name with tag.
    pub name: String,
    /// Size in bytes.
    #[serde(default)]
    pub size: u64,
    /// Set for models that run elsewhere.
    #[serde(default)]
    remote_host: Option<String>,
    #[serde(default)]
    remote_model: Option<String>,
}

impl Installed {
    /// True when the model does not run on this Mac.
    pub fn is_cloud(&self) -> bool {
        is_cloud_name(&self.name)
            || self.remote_host.as_deref().is_some_and(|s| !s.is_empty())
            || self.remote_model.as_deref().is_some_and(|s| !s.is_empty())
    }
}

/// True for names Ollama uses for cloud models, such as `x:cloud` and `x:120b-cloud`.
pub fn is_cloud_name(name: &str) -> bool {
    let tag = name.rsplit_once(':').map_or("", |(_, t)| t).to_lowercase();
    tag == "cloud" || tag.ends_with("-cloud")
}

/// Talks to Ollama on a loopback address.
pub struct Client {
    base: String,
    quick: Agent,
    slow: Agent,
}

fn agent(timeout: Option<Duration>) -> Agent {
    Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(2)))
        .timeout_global(timeout)
        .http_status_as_error(false)
        // A proxy or redirect could send file contents to another computer.
        .proxy(None)
        .max_redirects(0)
        .build()
        .new_agent()
}

impl Default for Client {
    fn default() -> Self {
        Self::at(SocketAddr::from(([127, 0, 0, 1], 11434)))
            .unwrap_or_else(|_| unreachable!("127.0.0.1 is loopback"))
    }
}

impl Client {
    /// Uses another port or loopback address. Other addresses are refused.
    pub fn at(addr: SocketAddr) -> Result<Self> {
        let ip: IpAddr = addr.ip();
        if !ip.is_loopback() {
            return Err(AiError::Config("Ollama must run on this Mac.".into()));
        }
        Ok(Self {
            base: format!("http://{addr}"),
            quick: agent(Some(Duration::from_secs(5))),
            slow: agent(None),
        })
    }

    /// Installed models, cloud models included; `None` when Ollama is not running.
    pub fn installed(&self) -> Option<Vec<Installed>> {
        #[derive(Deserialize)]
        struct Tags {
            models: Vec<Installed>,
        }
        let mut r = self
            .quick
            .get(format!("{}/api/tags", self.base))
            .call()
            .ok()?;
        r.body_mut().read_json::<Tags>().ok().map(|t| t.models)
    }

    /// Refuses a model unless it is installed and runs on this Mac.
    fn ensure_local(&self, model: &str) -> Result<()> {
        if is_cloud_name(model) {
            return Err(AiError::CloudModel(model.into()));
        }
        let all = self.installed().ok_or(AiError::NotRunning)?;
        match all
            .iter()
            .find(|m| m.name == model || m.name == format!("{model}:latest"))
        {
            Some(m) if m.is_cloud() => Err(AiError::CloudModel(model.into())),
            Some(_) => Ok(()),
            None => Err(AiError::Ollama(format!(
                "the model “{model}” is not installed"
            ))),
        }
    }

    /// Sends a request and passes each JSON line to `each`.
    fn stream(
        &self,
        path: &str,
        body: &Value,
        ctl: &Ctl,
        mut each: impl FnMut(&Value) -> Result<()>,
    ) -> Result<()> {
        ctl.check()?;
        let r = self
            .slow
            .post(format!("{}{path}", self.base))
            .send_json(body)
            .map_err(|_| AiError::NotRunning)?;
        let ok = r.status().is_success();
        for line in BufReader::new(r.into_body().into_reader()).lines() {
            // Dropping the connection makes Ollama stop.
            ctl.check()?;
            let line = line.map_err(|e| AiError::Ollama(e.to_string()))?;
            if line.trim().is_empty() {
                continue;
            }
            let v: Value =
                serde_json::from_str(&line).map_err(|e| AiError::Ollama(e.to_string()))?;
            if let Some(e) = v["error"].as_str() {
                return Err(AiError::Ollama(e.into()));
            }
            each(&v)?;
        }
        if ok {
            Ok(())
        } else {
            Err(AiError::Ollama("the request failed".into()))
        }
    }

    /// Downloads a model.
    pub fn pull(&self, model: &str, ctl: &Ctl) -> Result<()> {
        if is_cloud_name(model) {
            return Err(AiError::CloudModel(model.into()));
        }
        self.stream(
            "/api/pull",
            &json!({ "model": model, "stream": true }),
            ctl,
            |v| {
                let n = |k: &str| v[k].as_u64().unwrap_or(0);
                ctl.report(
                    n("completed"),
                    n("total"),
                    v["status"].as_str().unwrap_or_default(),
                );
                Ok(())
            },
        )
    }

    /// Asks a chat model. `format` is a JSON schema for structured answers; `each`
    /// receives text as it arrives.
    pub fn chat(
        &self,
        model: &str,
        system: &str,
        user: &str,
        format: Option<Value>,
        ctl: &Ctl,
        mut each: impl FnMut(&str),
    ) -> Result<String> {
        self.ensure_local(model)?;
        let mut body = json!({
            "model": model,
            "stream": true,
            "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user }],
            "options": { "temperature": 0.2, "num_ctx": 8192 },
        });
        if let Some(f) = format {
            body["format"] = f;
            // Reasoning would only delay a structured answer.
            body["think"] = json!(false);
        }
        let mut out = String::new();
        self.stream("/api/chat", &body, ctl, |v| {
            if let Some(t) = v["message"]["content"].as_str() {
                out.push_str(t);
                each(t);
            }
            Ok(())
        })?;
        Ok(out)
    }

    /// Embeds texts.
    pub fn embed(&self, model: &str, texts: &[String], ctl: &Ctl) -> Result<Vec<Vec<f32>>> {
        self.ensure_local(model)?;
        let mut out = Vec::new();
        self.stream(
            "/api/embed",
            &json!({ "model": model, "input": texts, "truncate": true }),
            ctl,
            |v| {
                out = serde_json::from_value(v["embeddings"].clone())
                    .map_err(|e| AiError::Ollama(e.to_string()))?;
                Ok(())
            },
        )?;
        if out.len() == texts.len() {
            Ok(out)
        } else {
            Err(AiError::Ollama("embeddings are missing".into()))
        }
    }
}
