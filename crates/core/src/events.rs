use crate::models::{DiagnosticEvent, EngineHealth, LayoutMode};
use crate::settings::{Language, SidebarMode, ThemeMode};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

const MAX_RECENT_EVENTS: usize = 256;

#[derive(Debug, Clone)]
pub enum AppEvent {
    ThemeChanged(ThemeMode),
    AccentChanged(String),
    LanguageChanged(Language),
    SidebarModeChanged(SidebarMode),
    LayoutModeChanged(LayoutMode),
    ReadOnlyModeEntered(String),
    EngineHealthChanged(EngineHealth),
    LogEmitted(DiagnosticEvent),
    SettingsSaved { revision: u64 },
}

#[derive(Clone, Default)]
pub struct EventBus {
    inner: Arc<Mutex<VecDeque<AppEvent>>>,
}

impl EventBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn publish(&self, event: AppEvent) {
        if let Ok(mut queue) = self.inner.lock() {
            if queue.len() >= MAX_RECENT_EVENTS {
                queue.pop_front();
            }
            queue.push_back(event);
        }
    }

    pub fn drain_all(&self) -> Vec<AppEvent> {
        match self.inner.lock() {
            Ok(mut queue) => queue.drain(..).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.inner.lock().map(|q| q.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
