//! Slide data (`$SRC` `domain/slides.ts`). Notes and titles are document content, never logged.

use crate::units::RectPt;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A slide transition as stored in the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransitionInfo {
    #[serde(rename = "type")]
    pub kind: String,
    pub duration_ms: f64,
    pub advance_on_click: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub option: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub advance_after_ms: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlideComment {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub author: Option<String>,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlideInfo {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub title: Option<String>,
    pub hidden: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub section: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub transition: Option<TransitionInfo>,
    /// Click steps of the animations; 0 means the slide shows complete at once.
    pub click_steps: u32,
    pub comments: Vec<SlideComment>,
}

/// `step` = click steps applied; `None` is the fully built slide.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlideRenderRequest {
    pub slide: u32,
    pub scale: f64,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub step: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Audio,
    Video,
}

/// Embedded audio or video; played by the UI, never by the engine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MediaItem {
    pub id: String,
    pub kind: MediaKind,
    pub mime: String,
    pub rect: RectPt,
    pub bytes: Arc<[u8]>,
}

/// Where a running show is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShowStep {
    pub slide: u32,
    /// Clicks already applied on this slide.
    pub click: u32,
    pub clicks: u32,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub transition: Option<TransitionInfo>,
    pub duration_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub auto_advance_ms: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShowStartOptions {
    pub from_slide: Option<u32>,
    pub custom_show: Option<String>,
    pub show_hidden: bool,
    #[serde(rename = "loop")]
    pub repeat: bool,
}
