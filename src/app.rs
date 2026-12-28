//! Lógica de la pantalla principal, independiente de Android.
use crate::{android::Android, core::{sort_apps, toggle, AppEntry, ICON}, storage::Store};
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode, VecModel};
use std::{cell::{Cell, RefCell}, collections::HashMap, path::PathBuf, rc::Rc, time::Duration};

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
            label: app.label.as_str().into(),
            id: id.into(),
        }
    }
    fn pick(&self, ids: &[String]) -> ModelRc<Item> {
        let items: Vec<Item> = ids.iter()
            .filter_map(|id| self.apps.iter().find(|a| &a.id() == id))
            .map(|a| self.item(a)).collect();
        ModelRc::new(VecModel::from(items))
    }
    fn refresh(&self, ui: &MainWindow) {
        ui.set_home(self.pick(&self.home));
        ui.set_dock(self.pick(&self.dock));
        let query = ui.get_query().to_lowercase();
        let show_hidden = ui.get_show_hidden();
        let drawer: Vec<Item> = self.apps.iter()
            .filter(|a| a.label.to_lowercase().contains(&query))
            .filter(|a| show_hidden || !self.hidden.contains(&a.id()))
            .map(|a| self.item(a)).collect();
        ui.set_drawer(ModelRc::new(VecModel::from(drawer)));
    }
    fn reload(&mut self, ui: &MainWindow) {
        match self.system.list_apps(|id| self.icons.contains_key(id)) {
            Ok(mut list) => {
                for app in &mut list {
                    if let Some(rgba) = app.icon.take() {
                        let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, ICON, ICON);
                        self.icons.insert(app.id(), Image::from_rgba8(buffer));
                    }
                }
                sort_apps(&mut list);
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
    };
    let lines = |text: String| text.lines().map(String::from).collect::<Vec<_>>();
    state.home = lines(state.read("home"));
    state.dock = lines(state.read("dock"));
    state.hidden = lines(state.read("hidden"));
    ui.set_columns(state.read("columns").parse().unwrap_or(4));
    ui.set_dark(state.read("dark") != "0");
    update_clock(&ui);
    let state = Rc::new(RefCell::new(state));

    let (weak, s) = (ui.as_weak(), state.clone());
    ui.on_open(move |id| {
        let state = s.borrow();
        let Some(app) = state.apps.iter().find(|a| a.id() == id.as_str()) else { return };
        if let (Err(e), Some(ui)) = (state.system.launch(app), weak.upgrade()) {
            ui.set_message(format!("No se pudo abrir {}: {e}", app.label).into());
        }
    });

    let (weak, s) = (ui.as_weak(), state.clone());
    ui.on_act(move |action, id| {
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
            "theme" => {
                ui.set_dark(!ui.get_dark());
                return state.save(&ui, "dark", if ui.get_dark() { "1" } else { "0" });
            }
            _ => return state.refresh(&ui),
        };
        toggle(list, &id);
        if action == "dock" {
            list.truncate(5);
        }
        let value = list.join("\n");
        state.save(&ui, &action, &value);
        state.refresh(&ui);
    });

    let weak = ui.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(500), move || {
        if let Some(ui) = weak.upgrade() {
            update_clock(&ui);
            if resumed.replace(false) {
                state.borrow_mut().reload(&ui);
            }
        }
    });
    ui.run()
}
