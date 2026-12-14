use std::fmt;
use std::path::{Path, PathBuf};

/// Where the media is.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Location {
    /// A file on this machine.
    File(PathBuf),
    /// An `http` or `https` URL.
    Url(String),
}

// Even the path of a signed URL can be a credential.
impl fmt::Debug for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(path) => f.debug_tuple("File").field(path).finish(),
            Self::Url(_) => f.write_str("Url(<redacted>)"),
        }
    }
}

/// What to play: a file or a URL, plus the request headers a URL needs.
///
/// A backend either sends every header with every request it makes for the
/// source origin (range requests included) or fails with
/// [`ErrorKind::Unsupported`](crate::ErrorKind::Unsupported). It never
/// forwards credentials to another origin. The backend controls Range.
///
/// ```
/// use gpui_av::Source;
///
/// let film = Source::file("/Users/me/Movies/film.mkv");
/// let stream = Source::url("https://media.example.com/Videos/42/stream.mkv")
///     .header("Authorization", "MediaBrowser Token=\"abc\"");
/// assert_eq!(stream.headers().len(), 1);
/// assert!(film.path().is_some());
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct Source {
    audio_only: bool,
    low_memory: bool,
    location: Location,
    headers: Vec<(String, String)>,
}

impl Source {
    /// A file on this machine.
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self {
            location: Location::File(path.into()),
            headers: Vec::new(),
            audio_only: false,
            low_memory: false,
        }
    }

    /// An `http` or `https` URL.
    pub fn url(url: impl Into<String>) -> Self {
        Self {
            location: Location::Url(url.into()),
            headers: Vec::new(),
            audio_only: false,
            low_memory: false,
        }
    }

    /// Request audio playback without a picture, even for a movie.
    pub fn audio_only(mut self) -> Self {
        self.audio_only = true;
        self
    }

    /// Whether the host requested only the audio tracks.
    pub fn is_audio_only(&self) -> bool {
        self.audio_only
    }

    /// Prefer less video buffering when supported. This can reduce memory
    /// at the cost of scheduling slack. Backends may ignore the hint.
    ///
    /// On Linux, GStreamer can shorten the decoded queue for small local
    /// H.264 MP4s or use fewer decoder workers for eligible H.264 MKVs.
    /// This leaves audio-only sessions and network buffering unchanged.
    ///
    /// ```
    /// use gpui_av::Source;
    /// let clip = Source::file("attachment.mp4").prefer_low_memory();
    /// assert!(clip.prefers_low_memory());
    /// ```
    pub fn prefer_low_memory(mut self) -> Self {
        self.low_memory = true;
        self
    }

    /// Whether reduced video memory use was requested for this source.
    pub fn prefers_low_memory(&self) -> bool {
        self.low_memory
    }

    /// Adds a request header, for example `Authorization`. Setting a name
    /// again (in any letter case) replaces its value.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let (name, value) = (name.into(), value.into());
        match self
            .headers
            .iter_mut()
            .find(|(existing, _)| existing.eq_ignore_ascii_case(&name))
        {
            Some(entry) => *entry = (name, value),
            None => self.headers.push((name, value)),
        }
        self
    }

    // Validate once before any backend or fallback can omit or truncate
    // a credential. RFC 9110 sections 5.1 and 5.5.
    pub(crate) fn valid_headers(&self) -> bool {
        self.headers.iter().all(|(name, value)| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
                && !value.bytes().any(|b| (b < 32 && b != b'\t') || b == 127)
        })
    }

    /// Where the media is.
    pub fn location(&self) -> &Location {
        &self.location
    }

    /// The file path, when this is a file.
    pub fn path(&self) -> Option<&Path> {
        match &self.location {
            Location::File(path) => Some(path),
            Location::Url(_) => None,
        }
    }

    /// The URL, when this is a URL.
    pub fn as_url(&self) -> Option<&str> {
        match &self.location {
            Location::Url(url) => Some(url),
            Location::File(_) => None,
        }
    }

    /// The request headers, in the order they were added.
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }
}

// Header values are usually credentials, so they stay out of logs.
impl fmt::Debug for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.headers.iter().map(|(name, _)| name.as_str()).collect();
        f.debug_struct("Source")
            .field("location", &self.location)
            .field("headers", &names)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_preference_is_per_source_and_preserves_other_options() {
        let source = Source::url("https://example.test/movie").header("X-Test", "value");
        let compact = source.clone().prefer_low_memory().audio_only();
        assert!(!source.prefers_low_memory());
        assert!(compact.prefers_low_memory());
        assert!(compact.is_audio_only());
        assert_eq!(compact.headers(), source.headers());
        assert_eq!(compact.location(), source.location());
        assert_ne!(source.clone().prefer_low_memory(), source);
    }

    #[test]
    fn a_header_set_twice_keeps_the_last_value() {
        let source = Source::url("https://example.test/a.mp4")
            .header("Authorization", "one")
            .header("authorization", "two");
        assert_eq!(
            source.headers(),
            [("authorization".to_string(), "two".to_string())]
        );
    }

    #[test]
    fn signed_urls_are_private_in_debug_output() {
        let url = "https://user:password@media.test/private-key?sig=token#fragment";
        let source = Source::url(url);
        for debug in [format!("{source:?}"), format!("{:#?}", source.location())] {
            for secret in ["password", "private-key", "token", "fragment"] {
                assert!(!debug.contains(secret));
            }
        }
        assert_eq!(source.location(), &Location::Url(url.into()));
    }

    #[test]
    fn debug_output_hides_header_values() {
        let source = Source::url("https://example.test/a.mp4").header("Authorization", "secret");
        let debug = format!("{source:?}");
        assert!(debug.contains("Authorization"));
        assert!(!debug.contains("secret"));
    }
}
