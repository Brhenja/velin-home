//! Tipos y reglas del launcher, sin nada de Android.
#[derive(Debug, Clone)]
pub struct AppEntry {
    pub label: String,
    pub package: String,
    pub activity: String,
}

pub fn sort_apps(apps: &mut [AppEntry]) {
    apps.sort_by_cached_key(|a| a.label.to_lowercase());
}
