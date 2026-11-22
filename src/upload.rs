//! HTTP routes and the upload storage boundary.

use std::{
    borrow::Cow,
    io::{
        self,
        Write,
    },
    path::{
        Path,
        PathBuf,
    },
    sync::Arc,
    time::Duration,
};

use axum::{
    Router,
    body::{
        Body,
        HttpBody,
    },
    extract::{
        Path as RoutePath,
        State,
    },
    http::{
        HeaderMap,
        StatusCode,
        header,
    },
    response::{
        Html,
        IntoResponse,
        Response,
    },
    routing::{
        get,
        post,
    },
};
use tempfile::NamedTempFile;
use tokio::{
    fs::File,
    sync::Semaphore,
};

const IDLE_TIMEOUT: Duration = Duration::from_secs(30);
const INVALID_NAME: UploadError = (StatusCode::BAD_REQUEST, "Invalid file name.");
const TOO_LARGE: UploadError = (
    StatusCode::PAYLOAD_TOO_LARGE,
    "File exceeds the size limit.",
);
type UploadError = (StatusCode, &'static str);

#[derive(Debug)]
struct Receiver {
    directory: PathBuf,
    max_bytes: Option<u64>,
    slots: Semaphore,
}

/// Route the upload page and file receiver. Never serve the destination directory.
pub fn router(directory: PathBuf, max_bytes: Option<u64>) -> Router {
    Router::new()
        .route("/", get(page))
        .route("/assets/{name}", get(asset))
        .route("/upload", post(upload))
        .with_state(Arc::new(Receiver {
            directory,
            max_bytes,
            slots: Semaphore::new(8),
        }))
}

async fn page(State(receiver): State<Arc<Receiver>>) -> impl IntoResponse {
    let template = include_str!("../assets/index.html");
    let page = receiver.max_bytes.map_or(Cow::Borrowed(template), |limit| {
        Cow::Owned(template.replace(
            "<!-- upload-limit -->",
            &format!("<p id=\"limit\">Maximum file size: {limit} bytes.</p>"),
        ))
    });
    (
        [(
            header::CONTENT_SECURITY_POLICY,
            concat!(
                "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; ",
                "connect-src 'self'; img-src data:; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
            ),
        )],
        Html(page),
    )
}

async fn asset(RoutePath(name): RoutePath<String>) -> Response {
    let (kind, bytes): (&str, &[u8]) = match name.as_str() {
        "upload.js" => ("text/javascript", include_bytes!("../assets/upload.js")),
        "style.css" => ("text/css", include_bytes!("../assets/style.css")),
        "archivo-black.woff2" => {
            (
                "font/woff2",
                include_bytes!("../assets/fonts/archivo-black.woff2"),
            )
        }
        "space-mono.woff2" => {
            (
                "font/woff2",
                include_bytes!("../assets/fonts/space-mono.woff2"),
            )
        }
        "work-sans.woff2" => {
            (
                "font/woff2",
                include_bytes!("../assets/fonts/work-sans.woff2"),
            )
        }
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    (
        [
            (header::CONTENT_TYPE, kind),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        bytes,
    )
        .into_response()
}

async fn upload(
    State(receiver): State<Arc<Receiver>>,
    headers: HeaderMap,
    body: Body,
) -> Result<(StatusCode, &'static str), UploadError> {
    if receiver
        .max_bytes
        .is_some_and(|limit| body.size_hint().lower() > limit)
    {
        return Err(TOO_LARGE);
    }
    // A browser on another origin cannot send this header without CORS permission.
    let mut names = headers.get_all("x-filename").iter();
    let encoded = names
        .next()
        .and_then(|name| name.to_str().ok())
        .ok_or(INVALID_NAME)?;
    if names.next().is_some() {
        return Err(INVALID_NAME);
    }
    let name = percent_encoding::percent_decode_str(encoded)
        .decode_utf8()
        .map_err(|_| INVALID_NAME)?;
    if !safe_filename(&name) {
        return Err(INVALID_NAME);
    }
    let _slot = receiver.slots.try_acquire().map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "Too many active uploads. Try again.",
        )
    })?;
    store(&receiver.directory, &name, body, receiver.max_bytes).await?;
    Ok((StatusCode::CREATED, "File received."))
}

fn safe_filename(name: &str) -> bool {
    if name.is_empty()
        || name.len() > 255
        || name.starts_with('.')
        || name.ends_with(['.', ' '])
        || name.contains(['/', '\\', ':', '"', '<', '>', '|', '?', '*'])
        || name.chars().any(char::is_control)
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

async fn store(
    directory: &Path,
    name: &str,
    mut body: Body,
    mut remaining: Option<u64>,
) -> Result<(), UploadError> {
    use http_body_util::BodyExt as _;
    use tokio::io::AsyncWriteExt as _;

    let staged: NamedTempFile = tempfile::Builder::new()
        .prefix(".recv-")
        .tempfile_in(directory)
        .map_err(|error| storage_error(&error))?;
    let mut output = File::from_std(
        staged
            .as_file()
            .try_clone()
            .map_err(|error| storage_error(&error))?,
    );
    while let Some(frame) = tokio::time::timeout(IDLE_TIMEOUT, body.frame())
        .await
        .map_err(|_| (StatusCode::REQUEST_TIMEOUT, "Upload timed out."))?
    {
        let frame = frame.map_err(|_| (StatusCode::BAD_REQUEST, "Incomplete upload."))?;
        if let Ok(data) = frame.into_data() {
            if let Some(remaining) = &mut remaining {
                *remaining = remaining.checked_sub(data.len() as u64).ok_or(TOO_LARGE)?;
            }
            output
                .write_all(&data)
                .await
                .map_err(|error| storage_error(&error))?;
        }
    }
    output
        .flush()
        .await
        .map_err(|error| storage_error(&error))?;
    output
        .sync_all()
        .await
        .map_err(|error| storage_error(&error))?;
    drop(output);
    staged
        .persist_noclobber(directory.join(name))
        .map_err(|error| {
            if error.error.kind() == io::ErrorKind::AlreadyExists {
                (
                    StatusCode::CONFLICT,
                    "A file with this name already exists.",
                )
            } else {
                storage_error(&error.error)
            }
        })?;
    Ok(())
}

fn storage_error(error: &io::Error) -> UploadError {
    let _ = writeln!(io::stderr().lock(), "Upload storage error: {error}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Could not save the file.",
    )
}
