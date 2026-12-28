//! Lógica de la pantalla principal, independiente de Android.
use crate::{android::Android, core::{place, reorder, toggle, toggle_slot, AppEntry, ICON}, storage::Store};
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode, VecModel};
use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet}, path::PathBuf, rc::Rc, sync::mpsc, thread, time::Duration};

slint::include_modules!();

const DAYS: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
const MONTHS: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio",
    "agosto", "septiembre", "octubre", "noviembre", "diciembre"];

fn update_clock(ui: &MainWindow) {
    // SAFETY: localtime_r escribe solo en `tm`, que es local y válido.
    let tm = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        tm
    };
    ui.set_time(format!("{:02}:{:02}", tm.tm_hour, tm.tm_min).into());
    ui.set_date(format!("{} {} de {}", DAYS[tm.tm_wday as usize], tm.tm_mday,
        MONTHS[tm.tm_mon as usize]).into());
}

struct State {
    system: Android,
    store: Option<Store>,
    apps: Vec<AppEntry>,
    icons: HashMap<String, Image>,
    home: Vec<String>,
    dock: Vec<String>,
    hidden: Vec<String>,
    names: HashMap<String, String>,
    uses: HashMap<String, u32>,
    loading: Option<mpsc::Receiver<Result<Vec<AppEntry>, String>>>,
}

impl State {
    fn read(&self, key: &str) -> String {
        self.store.as_ref().map(|s| s.get(key)).unwrap_or_default()
    }
    fn save(&self, ui: &MainWindow, key: &str, value: &str) {
        if !matches!(self.store.as_ref().map(|s| s.set(key, value)), Some(Ok(()))) {
            ui.set_message("No se pudo guardar".into());
        }
    }
    fn item(&self, app: &AppEntry) -> Item {
        let id = app.id();
        Item {
            icon: self.icons.get(&id).cloned().unwrap_or_default(),
            label: self.name(app).into(),
            id: id.into(),
        }
    }
    fn name<'a>(&'a self, app: &'a AppEntry) -> &'a str {
        self.names.get(&app.id()).unwrap_or(&app.label)
    }
    fn pick(&self, ids: &[String]) -> ModelRc<Item> {
        let items: Vec<Item> = ids.iter()
            .map(|id| self.apps.iter().find(|a| &a.id() == id)
                .map(|a| self.item(a)).unwrap_or_default())
            .collect();
        ModelRc::new(VecModel::from(items))
    }
    fn refresh(&self, ui: &MainWindow) {
        ui.set_home(self.pick(&self.home));
        ui.set_dock(self.pick(&self.dock));
        let query = ui.get_query().to_lowercase();
        let show_hidden = ui.get_show_hidden();
        let mut drawer: Vec<Item> = self.apps.iter()
            .filter(|a| self.name(a).to_lowercase().contains(&query))
            .filter(|a| show_hidden || !self.hidden.contains(&a.id()))
            .map(|a| self.item(a)).collect();
        drawer.sort_by_cached_key(|i| i.label.to_lowercase());
        // Sugerencias: las más abiertas desde este launcher.
        let mut top: Vec<(&String, &u32)> = self.uses.iter()
            .filter(|(id, _)| !self.hidden.contains(id)).collect();
        top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let top: Vec<String> = top.into_iter().map(|(id, _)| id.clone())
            .filter(|id| self.apps.iter().any(|a| &a.id() == id))
            .take(ui.get_columns() as usize).collect();
        ui.set_suggested(self.pick(&top));
        ui.set_drawer(ModelRc::new(VecModel::from(drawer)));
    }
    /// Lee apps e iconos en otro hilo para no congelar la pantalla.
    fn reload(&mut self) {
        if self.loading.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let system = self.system;
        let cached: HashSet<String> = self.icons.keys().cloned().collect();
        thread::spawn(move || {
            let _ = tx.send(system.list_apps(|id| cached.contains(id)).map_err(|e| e.to_string()));
        });
        self.loading = Some(rx);
    }
    fn poll(&mut self, ui: &MainWindow) {
        let Some(Ok(result)) = self.loading.as_ref().map(|rx| rx.try_recv()) else { return };
        self.loading = None;
        match result {
            Ok(mut list) => {
                for app in &mut list {
                    if let Some(rgba) = app.icon.take() {
                        let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, ICON, ICON);
                        self.icons.insert(app.id(), Image::from_rgba8(buffer));
                    }
                }
                self.apps = list;
                self.refresh(ui);
            }
            Err(e) => ui.set_message(format!("No se pudieron leer las apps: {e}").into()),
        }
    }
}

pub fn run(system: Android, resumed: Rc<Cell<bool>>, db: Option<PathBuf>) -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    let mut state = State {
        system,
        store: db.and_then(|p| Store::open(&p).ok()),
        apps: Vec::new(),
        icons: HashMap::new(),
        home: Vec::new(),
        dock: Vec::new(),
        hidden: Vec::new(),
        names: HashMap::new(),
        uses: HashMap::new(),
        loading: None,
    };
    let lines = |text: String| text.lines().map(String::from).collect::<Vec<_>>();
    state.home = lines(state.read("home"));
    state.dock = lines(state.read("dock"));
    state.hidden = lines(state.read("hidden"));
    state.names = state.read("names").lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(id, name)| (id.into(), name.into())).collect();
    state.uses = state.read("uses").lines()
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(id, n)| Some((id.into(), n.parse().ok()?))).collect();
    ui.set_columns(state.read("columns").parse().unwrap_or(4));
    ui.set_icon_px(state.read("icon").parse().unwrap_or(52));
    ui.set_gap(state.read("gap").parse().unwrap_or(8));
    ui.set_dark(state.read("dark") != "0");
    update_clock(&ui);
    let state = Rc::new(RefCell::new(state));

    let (weak, s) = (ui.as_weak(), state.clone());
    ui.on_open(move |id| {
        let mut state = s.borrow_mut();
        let Some(app) = state.apps.iter().find(|a| a.id() == id.as_str()).cloned() else { return };
        let Some(ui) = weak.upgrade() else { return };
        match state.system.launch(&app) {
            Ok(()) => {
                *state.uses.entry(app.id()).or_insert(0) += 1;
                let value: Vec<String> = state.uses.iter().map(|(k, n)| format!("{k}\t{n}")).collect();
                state.save(&ui, "uses", &value.join("\n"));
            }
            Err(e) => ui.set_message(format!("No se pudo abrir {}: {e}", app.label).into()),
        }
    });

    let (weak, s) = (ui.as_weak(), state.clone());
    ui.on_act(move |action, id, to| {
        let Some(ui) = weak.upgrade() else { return };
        let mut state = s.borrow_mut();
        let list = match action.as_str() {
            "home" => &mut state.home,
            "dock" => &mut state.dock,
            "hidden" => &mut state.hidden,
            "columns" => {
                let n = if ui.get_columns() >= 6 { 3 } else { ui.get_columns() + 1 };
                ui.set_columns(n);
                return state.save(&ui, "columns", &n.to_string());
            }
            "icon" => {
                let n = if ui.get_icon_px() >= 60 { 44 } else { ui.get_icon_px() + 8 };
                ui.set_icon_px(n);
                return state.save(&ui, "icon", &n.to_string());
            }
            "gap" => {
                let n = if ui.get_gap() >= 24 { 0 } else { ui.get_gap() + 8 };
                ui.set_gap(n);
                return state.save(&ui, "gap", &n.to_string());
            }
            "move-home" | "move-dock" => {
                let key = &action.as_str()[5..];
                let to = to.max(0) as usize;
                let list = if key == "home" {
                    place(&mut state.home, &id, to);
                    &state.home
                } else {
                    reorder(&mut state.dock, &id, to);
                    &state.dock
                };
                let value = list.join("\n");
                state.save(&ui, key, &value);
                return state.refresh(&ui);
            }
            "theme" => {
                ui.set_dark(!ui.get_dark());
                return state.save(&ui, "dark", if ui.get_dark() { "1" } else { "0" });
            }
            _ => return state.refresh(&ui),
        };
        if action == "home" {
            toggle_slot(list, &id);
        } else {
            toggle(list, &id);
        }
        if action == "dock" {
            list.truncate(5);
        }
        let value = list.join("\n");
        state.save(&ui, &action, &value);
        state.refresh(&ui);
    });

    let (weak, s) = (ui.as_weak(), state.clone());
    ui.on_rename(move |id, name| {
        let Some(ui) = weak.upgrade() else { return };
        let mut state = s.borrow_mut();
        let name = name.trim().replace(['\n', '\t'], " ");
        if name.is_empty() {
            state.names.remove(id.as_str());
        } else {
            state.names.insert(id.to_string(), name);
        }
        let value: Vec<String> = state.names.iter().map(|(k, v)| format!("{k}\t{v}")).collect();
        state.save(&ui, "names", &value.join("\n"));
        state.refresh(&ui);
    });

    let weak = ui.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(150), move || {
        if let Some(ui) = weak.upgrade() {
            update_clock(&ui);
            if resumed.replace(false) {
                state.borrow_mut().reload();
            }
            state.borrow_mut().poll(&ui);
        }
    });
    ui.run()
}
