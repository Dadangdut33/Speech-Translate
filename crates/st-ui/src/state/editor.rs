use st_audio::AudioPlayer;
use st_core::Transcript;
use std::sync::Arc;

#[derive(Clone)]
pub enum EditorSource {
    Hub(String),
    History(String),
}

pub struct EditorState {
    pub checkpoint: Option<Transcript>,
    pub pending_open: Option<EditorSource>,
    pub saving: bool,
    pub close_requested: bool,
    pub quit_requested: bool,
    pub clock: Option<std::time::Instant>,
    pub streams: Vec<String>,
    pub audio_index: usize,
    pub opening_project: Option<Arc<()>>,
    pub importing: bool,
    pub audio_request: Option<Arc<()>>,
    pub message: String,
    pub revision: u64,
    pub home: bool,
    pub transcript: Transcript,
    pub media_filename: Option<String>,
    pub waveform_peaks: Vec<f32>,
    pub duration_ms: u64,
    pub playhead_ms: u64,
    pub selected_index: Option<usize>,
    pub undo_stack: Vec<Transcript>,
    pub redo_stack: Vec<Transcript>,
    pub player: AudioPlayer,
    pub video_duration_ms: u64,
    pub audio_loaded: bool,
    pub muted: bool,
    pub timeline_zoom: f32,
    /// `updated_at` timestamp of the Hub `MediaProject` last loaded/saved into this EditorState.
    pub synced_updated_at: Option<String>,
    /// Set when a background batch reprocess updated the project on disk while unsaved edits existed.
    pub external_update_notice: Option<String>,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            checkpoint: None,
            pending_open: None,
            saving: false,
            close_requested: false,
            quit_requested: false,
            clock: None,
            streams: vec![],
            audio_index: 0,
            opening_project: None,
            importing: false,
            audio_request: None,
            message: String::new(),
            revision: 0,
            home: true,
            transcript: Transcript::new("Untitled Subtitle Project", "auto"),
            media_filename: None,
            waveform_peaks: Vec::new(),
            duration_ms: 0,
            playhead_ms: 0,
            selected_index: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            player: AudioPlayer::new(),
            video_duration_ms: 0,
            audio_loaded: false,
            muted: false,
            timeline_zoom: 1.0,
            synced_updated_at: None,
            external_update_notice: None,
        }
    }
}

impl EditorState {
    pub fn toggle_playback(&mut self) {
        if self.clock.take().is_some() {
            self.player.pause();
            return;
        }
        if self.playhead_ms >= self.duration_ms {
            self.playhead_ms = 0;
        }
        self.duration_ms = self.duration_ms.max(1000);
        self.clock = Some(std::time::Instant::now());
        if self.audio_loaded && !self.muted {
            self.player.seek_ms(self.playhead_ms);
            self.player.play();
        }
    }

    pub fn tick(&mut self, now: std::time::Instant) {
        if let Some(last) = self.clock {
            self.clock = Some(now);
            self.playhead_ms = if self.audio_loaded && self.player.is_playing() {
                self.player.position_ms()
            } else {
                self.playhead_ms
                    .saturating_add(now.saturating_duration_since(last).as_millis() as u64)
            };
            if self.playhead_ms >= self.duration_ms {
                self.playhead_ms = self.duration_ms;
                self.player.pause();
                self.clock = None;
            }
        }
    }

    pub fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.duration_ms = self
            .duration_ms
            .max(self.transcript.timeline_end().saturating_add(1000));
        self.selected_index = self
            .selected_index
            .filter(|&i| i < self.transcript.segments.len());
    }

    pub fn dirty(&self) -> bool {
        self.checkpoint
            .as_ref()
            .is_some_and(|tr| tr != &self.transcript)
    }

    pub fn remember_saved(&mut self) {
        if self.checkpoint.is_none() {
            self.checkpoint = Some(self.transcript.clone());
        }
    }

    pub fn push_undo(&mut self) {
        self.remember_saved();
        self.undo_stack.push(self.transcript.clone());
        if self.undo_stack.len() > 50 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.remember_saved();
            self.redo_stack.push(self.transcript.clone());
            self.transcript = prev;
            self.changed();
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.remember_saved();
            self.undo_stack.push(self.transcript.clone());
            self.transcript = next;
            self.changed();
            true
        } else {
            false
        }
    }
}
