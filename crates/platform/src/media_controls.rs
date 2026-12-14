#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsMediaEvent {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
}

#[cfg(not(target_os = "android"))]
mod desktop {
    use super::OsMediaEvent;
    use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, PlatformConfig};
    use std::ffi::c_void;
    use std::sync::mpsc::{self, Sender};
    use std::sync::Mutex;
    use std::time::Duration;

    enum MediaCmd {
        SetMetadata {
            title: String,
            artist: String,
            duration_ms: u64,
            cover_url: Option<String>,
        },
        SetPlayback {
            playing: bool,
            paused: bool,
        },
        Shutdown,
    }

    pub struct OsMediaControls {
        tx: Mutex<Option<Sender<MediaCmd>>>,
    }

    impl OsMediaControls {
        pub fn init<F>(hwnd: isize, on_event: F) -> Self
        where
            F: Fn(OsMediaEvent) + Send + 'static,
        {
            let (tx, rx) = mpsc::channel::<MediaCmd>();
            let _ = std::thread::Builder::new()
                .name("asrx-media-controls".to_string())
                .spawn(move || {
                    let hwnd_ptr = if hwnd != 0 {
                        Some(hwnd as *mut c_void)
                    } else {
                        None
                    };
                    let config = PlatformConfig {
                        dbus_name: "asrx_music",
                        display_name: "AsrX",
                        hwnd: hwnd_ptr,
                    };
                    let Ok(mut controls) = MediaControls::new(config) else {
                        return;
                    };
                    if controls
                        .attach(move |ev: MediaControlEvent| match ev {
                            MediaControlEvent::Play => on_event(OsMediaEvent::Play),
                            MediaControlEvent::Pause => on_event(OsMediaEvent::Pause),
                            MediaControlEvent::Toggle => on_event(OsMediaEvent::Toggle),
                            MediaControlEvent::Next => on_event(OsMediaEvent::Next),
                            MediaControlEvent::Previous => on_event(OsMediaEvent::Previous),
                            MediaControlEvent::Stop => on_event(OsMediaEvent::Stop),
                            _ => {}
                        })
                        .is_err()
                    {
                        return;
                    }

                    while let Ok(cmd) = rx.recv() {
                        match cmd {
                            MediaCmd::SetMetadata {
                                title,
                                artist,
                                duration_ms,
                                cover_url,
                            } => {
                                let dur = (duration_ms > 0).then(|| Duration::from_millis(duration_ms));
                                let _ = controls.set_metadata(MediaMetadata {
                                    title: Some(title.as_str()),
                                    artist: Some(artist.as_str()),
                                    album: Some("Моя волна — AsrX"),
                                    duration: dur,
                                    cover_url: cover_url.as_deref(),
                                });
                            }
                            MediaCmd::SetPlayback { playing, paused } => {
                                let pb = if playing {
                                    MediaPlayback::Playing { progress: None }
                                } else if paused {
                                    MediaPlayback::Paused { progress: None }
                                } else {
                                    MediaPlayback::Stopped
                                };
                                let _ = controls.set_playback(pb);
                            }
                            MediaCmd::Shutdown => {
                                let _ = controls.set_playback(MediaPlayback::Stopped);
                                break;
                            }
                        }
                    }
                });
            Self {
                tx: Mutex::new(Some(tx)),
            }
        }

        pub fn update_metadata(
            &self,
            title: &str,
            artist: &str,
            duration_ms: u64,
            cover_url: Option<&str>,
        ) {
            if let Ok(guard) = self.tx.lock() {
                if let Some(ref tx) = *guard {
                    let _ = tx.send(MediaCmd::SetMetadata {
                        title: title.to_string(),
                        artist: artist.to_string(),
                        duration_ms,
                        cover_url: cover_url.map(|s| s.to_string()),
                    });
                }
            }
        }

        pub fn update_playback(&self, playing: bool, paused: bool) {
            if let Ok(guard) = self.tx.lock() {
                if let Some(ref tx) = *guard {
                    let _ = tx.send(MediaCmd::SetPlayback { playing, paused });
                }
            }
        }

        pub fn shutdown(&self) {
            if let Ok(mut guard) = self.tx.lock() {
                if let Some(tx) = guard.take() {
                    let _ = tx.send(MediaCmd::Shutdown);
                }
            }
        }
    }

    pub fn poll_android_media_action() -> Option<OsMediaEvent> {
        None
    }
}

#[cfg(target_os = "android")]
mod android {
    use super::OsMediaEvent;

    pub struct OsMediaControls;

    impl OsMediaControls {
        pub fn init<F>(_hwnd: isize, _on_event: F) -> Self
        where
            F: Fn(OsMediaEvent) + Send + 'static,
        {
            Self
        }

        pub fn update_metadata(
            &self,
            title: &str,
            artist: &str,
            duration_ms: u64,
            _cover_url: Option<&str>,
        ) {
            crate::android_audio::android_music_set_metadata(title, artist, duration_ms);
        }

        pub fn update_playback(&self, _playing: bool, _paused: bool) {}

        pub fn shutdown(&self) {}
    }

    pub fn poll_android_media_action() -> Option<OsMediaEvent> {
        match crate::android_audio::android_music_poll_action()?.as_str() {
            "play" => Some(OsMediaEvent::Play),
            "pause" => Some(OsMediaEvent::Pause),
            "toggle" => Some(OsMediaEvent::Toggle),
            "next" => Some(OsMediaEvent::Next),
            "prev" => Some(OsMediaEvent::Previous),
            "stop" => Some(OsMediaEvent::Stop),
            _ => None,
        }
    }
}

#[cfg(not(target_os = "android"))]
pub use desktop::{poll_android_media_action, OsMediaControls};

#[cfg(target_os = "android")]
pub use android::{poll_android_media_action, OsMediaControls};
