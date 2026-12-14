#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("Windows returned an error: {0}")]
    Windows(#[from] windows::core::Error),
    #[error("audio stream error: {0}")]
    Wasapi(#[from] wasapi::WasapiError),
    /// Holds the session instance identifier.
    #[error("audio session not found: {0}")]
    SessionNotFound(String),
    #[error("the program is muted")]
    Muted,
    #[error("Stentor cannot boost a program it was started from")]
    OwnProcess,
    #[error("the audio thread panicked")]
    ThreadPanicked,
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
}
