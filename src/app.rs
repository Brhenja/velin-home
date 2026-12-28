//! Lógica de la pantalla principal, independiente de Android.
use crate::{android::Android, core::{sort_apps, AppEntry}};
use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{cell::{Cell, RefCell}, rc::Rc, time::Duration};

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

fn load_apps(ui: &MainWindow, system: Android, apps: &RefCell<Vec<AppEntry>>) {
    match system.list_apps() {
        Ok(mut list) => {
            sort_apps(&mut list);
            let names: Vec<SharedString> = list.iter().map(|a| a.label.as_str().into()).collect();
            ui.set_apps(ModelRc::new(VecModel::from(names)));
            *apps.borrow_mut() = list;
            ui.set_message("".into());
        }
        Err(e) => ui.set_message(format!("No se pudieron leer las apps: {e}").into()),
    }
}

pub fn run(system: Android, resumed: Rc<Cell<bool>>) -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    let apps = Rc::new(RefCell::new(Vec::new()));
    update_clock(&ui);

    let weak = ui.as_weak();
    let list = apps.clone();
    ui.on_open(move |index| {
        let Some(app) = list.borrow().get(index as usize).cloned() else { return };
        if let (Err(e), Some(ui)) = (system.launch(&app), weak.upgrade()) {
            ui.set_message(format!("No se pudo abrir {}: {e}", app.label).into());
        }
    });

    let weak = ui.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(500), move || {
        if let Some(ui) = weak.upgrade() {
            update_clock(&ui);
            if resumed.replace(false) {
                load_apps(&ui, system, &apps);
            }
        }
    });
    ui.run()
}
