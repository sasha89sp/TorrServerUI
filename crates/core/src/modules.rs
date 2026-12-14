use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub trait AppModule: Send + Sync {
    fn id(&self) -> &str;
    fn title(&self) -> &str;
    fn version(&self) -> &str;
    fn is_external(&self) -> bool;
    fn enabled(&self) -> bool;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltinModule {
    pub id: String,
    pub title: String,
    pub version: String,
    pub enabled: bool,
}

impl AppModule for BuiltinModule {
    fn id(&self) -> &str {
        &self.id
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn version(&self) -> &str {
        &self.version
    }

    fn is_external(&self) -> bool {
        false
    }

    fn enabled(&self) -> bool {
        self.enabled
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalPluginDescriptor {
    pub id: String,
    pub title: String,
    pub version: String,
    pub executable_path: PathBuf,
    pub enabled: bool,
}

impl AppModule for ExternalPluginDescriptor {
    fn id(&self) -> &str {
        &self.id
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn version(&self) -> &str {
        &self.version
    }

    fn is_external(&self) -> bool {
        true
    }

    fn enabled(&self) -> bool {
        self.enabled
    }
}

#[derive(Default)]
pub struct ModuleRegistry {
    modules: Vec<Box<dyn AppModule>>,
}

impl ModuleRegistry {
    pub fn with_builtins(app_version: &str) -> Self {
        let mut registry = Self::default();
        let defaults = [
            ("torrents", "Torrents"),
            ("search", "Search & Top 24h"),
            ("downloads", "Downloads"),
            ("music", "My Wave (Music)"),
            ("community", "Community P2P"),
            ("history", "History & Favorites"),
            ("workspace", "Workspace Builder"),
            ("diagnostics", "Diagnostics & Profiler"),
            ("settings", "Settings"),
            ("about", "About"),
        ];
        for (id, title) in defaults {
            registry.register(Box::new(BuiltinModule {
                id: id.to_string(),
                title: title.to_string(),
                version: app_version.to_string(),
                enabled: true,
            }));
        }
        registry
    }

    pub fn register(&mut self, module: Box<dyn AppModule>) {
        if self.modules.iter().any(|existing| existing.id() == module.id()) {
            return;
        }
        self.modules.push(module);
    }

    pub fn list(&self) -> &[Box<dyn AppModule>] {
        &self.modules
    }

    pub fn external_count(&self) -> usize {
        self.modules.iter().filter(|m| m.is_external()).count()
    }
}
