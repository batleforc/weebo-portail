//! `/api/v1/daily`: the message and memes of the day, from `[features.daily]`.
//! No cluster call, no token used: the session only gates the read. The
//! images are served same-origin at `/daily/memes/<file>` (`img-src 'self'`).

use axum::Json;
use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use portal_auth::Viewer;
use serde::Serialize;
use utoipa::ToSchema;

use crate::AppState;
use crate::config::DailyConfig;
use crate::error::ErrorBody;

/// Where the listed images are served.
pub const MEMES_PATH: &str = "/daily/memes/";
/// Beyond this an image is warned about at start (RGESN: light media).
pub const MEME_MAX_BYTES: u64 = 300 * 1024;

/// The images to warn about at start: missing, or over [`MEME_MAX_BYTES`].
pub fn heavy_or_missing(d: &DailyConfig) -> Vec<String> {
    let Some(dir) = &d.memes_dir else {
        return Vec::new();
    };
    d.memes
        .iter()
        .filter(|m| std::fs::metadata(dir.join(&m.file)).map_or(true, |f| f.len() > MEME_MAX_BYTES))
        .map(|m| m.file.clone())
        .collect()
}

/// The images are behind the session, like every read of the portal.
pub async fn signed_in(_viewer: Viewer, req: Request, next: Next) -> Response {
    next.run(req).await
}

#[derive(Serialize, ToSchema, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Daily {
    /// The message of the day; `null`: none.
    pub message: Option<String>,
    /// Who wrote the message; `null`: unsigned.
    pub message_by: Option<String>,
    /// Empty when the feature is off: the UI hides the band.
    pub memes: Vec<Meme>,
}

#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Meme {
    /// Same-origin path of the image, `/daily/memes/<file>`.
    pub src: String,
    /// The image's text alternative.
    pub alt: String,
    /// Who posted it.
    pub by: Option<String>,
}

/// The message and memes of the day
#[utoipa::path(
    get,
    path = "/daily",
    tag = "daily",
    responses(
        (status = 200, description = "The message and memes of the day, empty when off", body = Daily),
        (status = 401, description = "No valid session", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn get_daily(State(state): State<AppState>, _viewer: Viewer) -> Json<Daily> {
    let Some(d) = state.daily.as_deref() else {
        return Json(Daily::default());
    };
    Json(Daily {
        message: d.message.clone().filter(|m| !m.trim().is_empty()),
        message_by: d.message_by.clone().filter(|m| !m.trim().is_empty()),
        memes: d
            .memes
            .iter()
            .map(|m| Meme {
                src: format!("{MEMES_PATH}{}", m.file),
                alt: m.alt.clone(),
                by: m.by.clone(),
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MemeConfig;

    #[test]
    fn missing_and_heavy_memes_are_named() {
        let dir = std::env::temp_dir().join(format!("daily-sizes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ok.webp"), [0u8; 10]).unwrap();
        std::fs::write(dir.join("big.jpg"), vec![0u8; 300 * 1024 + 1]).unwrap();
        let meme = |f: &str| MemeConfig {
            file: f.into(),
            alt: "x".into(),
            by: None,
        };
        let d = DailyConfig {
            message: None,
            message_by: None,
            memes_dir: Some(dir.clone()),
            memes: vec![meme("ok.webp"), meme("big.jpg"), meme("gone.png")],
        };
        assert_eq!(heavy_or_missing(&d), ["big.jpg", "gone.png"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
