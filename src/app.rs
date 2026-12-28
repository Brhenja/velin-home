//! Lógica de la pantalla principal, independiente de Android.
use crate::{android::Android, core::{insert_slot, place, toggle, toggle_slot, AppEntry, ICON}, storage::Store};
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

pub fn run(system: Android, resumed: Rc<Cell<bool>>, active: Rc<Cell<bool>>, db: Option<PathBuf>) -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    let wall = db.as_ref().map(|p| p.with_file_name("wallpaper"));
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
    let file = wall.clone();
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
            "wallpaper" => {
                if let Err(e) = state.system.pick_wallpaper() {
                    ui.set_message(format!("No se pudo elegir: {e}").into());
                }
                return;
            }
            "no-wallpaper" => {
                if let Some(path) = &file {
                    let _ = std::fs::remove_file(path);
                }
                return;
            }
            "to-home" | "to-dock" => {
                let id = id.to_string();
                let to = to.max(0) as usize;
                state.dock.retain(|x| x != &id);
                if action == "to-home" {
                    if state.home.contains(&id) {
                        place(&mut state.home, &id, to);
                    } else {
                        insert_slot(&mut state.home, &id, to);
                    }
                } else {
                    if let Some(slot) = state.home.iter_mut().find(|x| **x == id) {
                        slot.clear();
                    }
                    let at = to.min(state.dock.len());
                    state.dock.insert(at, id);
                    state.dock.truncate(5);
                }
                let (home, dock) = (state.home.join("\n"), state.dock.join("\n"));
                state.save(&ui, "home", &home);
                state.save(&ui, "dock", &dock);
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

    // Fondo: se decodifica en otro hilo cada vez que cambia el archivo.
    let frames = Rc::new(RefCell::new(Vec::<Image>::new()));
    let animation = Timer::default();
    let (weak, shown) = (ui.as_weak(), frames.clone());
    let mut frame = 0;
    animation.start(TimerMode::Repeated, Duration::from_millis(100), move || {
        let frames = shown.borrow();
        if let (true, true, Some(ui)) = (active.get(), frames.len() > 1, weak.upgrade()) {
            frame = (frame + 1) % frames.len();
            ui.set_wallpaper(frames[frame].clone());
        }
    });
    let watch = Timer::default();
    let weak = ui.as_weak();
    let mut seen = None;
    let mut pending: Option<mpsc::Receiver<Result<crate::wallpaper::Frames, String>>> = None;
    watch.start(TimerMode::Repeated, Duration::from_millis(400), move || {
        let (Some(ui), Some(path)) = (weak.upgrade(), &wall) else { return };
        let stamp = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if stamp != seen {
            seen = stamp;
            frames.borrow_mut().clear();
            ui.set_has_wallpaper(false);
            pending = stamp.map(|_| {
                let (tx, rx) = mpsc::channel();
                let path = path.clone();
                thread::spawn(move || {
                    let _ = tx.send(system.wallpaper(&path).map_err(|e| e.to_string()));
                });
                rx
            });
        }
        if let Some(Ok(result)) = pending.as_ref().map(|rx| rx.try_recv()) {
            pending = None;
            match result {
                Ok((w, h, list)) => {
                    *frames.borrow_mut() = list.iter().map(|rgba| Image::from_rgba8(
                        SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba, w, h))).collect();
                    if let Some(first) = frames.borrow().first() {
                        ui.set_wallpaper(first.clone());
                        ui.set_has_wallpaper(true);
                    }
                }
                Err(e) => ui.set_message(format!("No se pudo leer el fondo: {e}").into()),
            }
        }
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
