//! Tipos y reglas del launcher, sin nada de Android.
pub const ICON: u32 = 128;

#[derive(Debug, Clone)]
pub struct AppEntry {
    pub label: String,
    pub package: String,
    pub activity: String,
    /// RGBA de ICON x ICON; `None` si ya estaba en caché.
    pub icon: Option<Vec<u8>>,
}

impl AppEntry {
    pub fn id(&self) -> String {
        format!("{}/{}", self.package, self.activity)
    }
}


/// Agrega o quita `id`, conservando el orden.
pub fn toggle(list: &mut Vec<String>, id: &str) {
    match list.iter().position(|x| x == id) {
        Some(i) => {
            list.remove(i);
        }
        None => list.push(id.into()),
    }
}

/// Mueve `id` a la posición `to` (o al final si se pasa).
pub fn reorder(list: &mut Vec<String>, id: &str, to: usize) {
    if let Some(from) = list.iter().position(|x| x == id) {
        let item = list.remove(from);
        list.insert(to.min(list.len()), item);
    }
}
