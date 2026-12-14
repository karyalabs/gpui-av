//! One active inline player for a list of attachments.
use super::{PlayerView, Source};
use gpui::{App, AppContext, Entity};

/// Store one of these in the parent view. Rows with no active media need
/// no player, decoder, task or timer. Notify the parent after open or close.
///
/// Use a unique ID per attachment, including when one message has many files.
/// By default a retained handle is paused on switch and can resume.
/// Use [`Self::release_on_close`] to end these sessions permanently.
pub struct AttachmentPlayer<Id> {
    active: Option<(Id, Entity<PlayerView>)>,
    volume: f32,
    muted: bool,
    release: bool,
}

impl<Id> Default for AttachmentPlayer<Id> {
    fn default() -> Self {
        Self {
            active: None,
            volume: 1.,
            muted: false,
            release: false,
        }
    }
}

impl<Id: Eq> AttachmentPlayer<Id> {
    /// Permanently release the session when switching, retrying or closing,
    /// even if a row or observer still holds a view or player handle.
    /// Retained players enter [`super::PlaybackState::Closed`] unless failed.
    #[must_use]
    pub fn release_on_close(mut self) -> Self {
        self.release = true;
        self
    }

    /// Start this attachment from the beginning. Opening the same ID again
    /// retries with a fresh source. Pass `source.audio_only()` for voice notes.
    /// Mute and volume carry over. Tracks, captions and looping are per file.
    pub fn open(&mut self, id: Id, source: Source, cx: &mut App) {
        self.close(cx);
        let view = cx.new(|cx| PlayerView::from_source(source, cx));
        view.read(cx).player().clone().update(cx, |player, cx| {
            player.set_muted(self.muted, cx);
            player.set_volume(self.volume, cx);
            player.play();
        });
        self.active = Some((id, view));
    }

    /// Return the existing view for the active row. Safe to call from render.
    pub fn view_for(&self, id: &Id) -> Option<Entity<PlayerView>> {
        self.active
            .as_ref()
            .filter(|(key, _)| key == id)
            .map(|(_, view)| view.clone())
    }

    /// Remove the active view. The default pauses the session until the
    /// final handle drops. [`Self::release_on_close`] releases it now.
    pub fn close(&mut self, cx: &mut App) {
        if let Some((_, view)) = self.active.take() {
            view.read(cx).player().clone().update(cx, |player, cx| {
                self.volume = player.volume();
                self.muted = player.muted();
                if self.release {
                    player.close(cx);
                } else {
                    player.pause();
                }
            });
        }
    }
}
