//! Local AI. Every command checks that the user turned AI on.

use crate::error::{UiError, UiResult};
use crate::events::{self, AnswerPart};
use crate::state::{AppState, update_index};
use ferret_ai::ask::{self, Answer};
use ferret_ai::models::AiStatus;
use ferret_core::search::SearchRequest;
use std::path::PathBuf;
use tauri::{AppHandle, State};

fn chat_model(state: &AppState) -> UiResult<(String, Option<String>)> {
    if !state.settings()?.ai_enabled {
        return Err(UiError::new("ai", "Local AI is turned off."));
    }
    let s = state.ai_status()?;
    let chat = s
        .chat
        .ok_or_else(|| UiError::new("ai", "No suitable local model is installed."))?;
    Ok((chat, s.embedding))
}

#[tauri::command(async)]
pub fn ai_status(state: State<'_, AppState>) -> UiResult<AiStatus> {
    state.ai_status()
}

/// Download size of a suggested model. Asks the Ollama registry.
#[tauri::command(async)]
pub fn ai_model_size(state: State<'_, AppState>, model: String) -> UiResult<u64> {
    let models = state.models()?;
    let free = free_space(&state)?;
    models.check_space(&model, free)?;
    Ok(models.verify(&model)?)
}

/// Downloads a model after the user saw its size and agreed.
#[tauri::command(async)]
pub fn ai_download(
    app: AppHandle,
    state: State<'_, AppState>,
    model: String,
    task: String,
) -> UiResult<()> {
    let models = state.models()?;
    models.check_space(&model, free_space(&state)?)?;
    models.verify(&model)?;
    state.task(&app, task, |ctl| Ok(state.ai.pull(&model, ctl)?))?;
    update_index(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn ai_search(
    app: AppHandle,
    state: State<'_, AppState>,
    sentence: String,
    task: String,
) -> UiResult<SearchRequest> {
    let (model, _) = chat_model(&state)?;
    state.task(&app, task, |ctl| {
        Ok(ask::to_search(&state.ai, &model, &sentence, ctl)?)
    })
}

#[tauri::command(async)]
pub fn ai_tags(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    existing: Vec<String>,
    task: String,
) -> UiResult<Vec<String>> {
    let (model, _) = chat_model(&state)?;
    let text = state.index.text_of(&path)?;
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    state.task(&app, task, |ctl| {
        Ok(ask::suggest_tags(
            &state.ai, &model, &name, &text, &existing, ctl,
        )?)
    })
}

#[tauri::command(async)]
pub fn ai_ask(
    app: AppHandle,
    state: State<'_, AppState>,
    question: String,
    task: String,
) -> UiResult<Answer> {
    let (model, embedding) = chat_model(&state)?;
    let (handle, id) = (app.clone(), task.clone());
    state.task(&app, task, |ctl| {
        Ok(ask::ask(
            &state.ai,
            &model,
            embedding.as_deref(),
            &state.index,
            &question,
            ctl,
            |text| {
                events::send(
                    &handle,
                    "answer-part",
                    AnswerPart {
                        task: id.clone(),
                        text: text.into(),
                    },
                );
            },
        )?)
    })
}

/// Free space where models are stored.
fn free_space(state: &AppState) -> UiResult<u64> {
    Ok(ferret_core::ops::free_space(&state.home)?)
}
