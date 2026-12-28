//! Lógica de la pantalla principal, independiente de Android.
use slint::{ComponentHandle, Timer, TimerMode};
use std::time::Duration;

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

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn run() -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    update_clock(&ui);
    let weak = ui.as_weak();
    let timer = Timer::default();
    // Slint solo redibuja cuando el texto cambia.
    timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        if let Some(ui) = weak.upgrade() {
            update_clock(&ui);
        }
    });
    ui.run()
}
