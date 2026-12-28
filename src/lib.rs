//! Punto de entrada. Android carga una librería (cdylib), no un `main`.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android;
mod app;
mod core;
mod storage;
mod wallpaper;

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(handle: slint::android::AndroidApp) {
    use slint::android::android_activity::{MainEvent, PollEvent};
    use std::{cell::Cell, rc::Rc};

    let system = android::Android::new(handle.vm_as_ptr().cast(), handle.activity_as_ptr().cast());
    let db = handle.internal_data_path().map(|dir| dir.join("velin.db"));
    // Se relee la lista al volver al launcher (apps instaladas o borradas).
    let resumed = Rc::new(Cell::new(true));
    let flag = resumed.clone();
    let active = Rc::new(Cell::new(true));
    let visible = active.clone();
    let window = handle.clone();
    slint::android::init_with_event_listener(handle, move |event| {
        let PollEvent::Main(event) = event else { return };
        if matches!(event, MainEvent::Pause) {
            visible.set(false);
        }
        if matches!(event, MainEvent::Resume { .. }) {
            visible.set(true);
            flag.set(true);
        }
        if matches!(event, MainEvent::Resume { .. } | MainEvent::GainedFocus) {
            window.run_on_java_main_thread(Box::new(move || {
                let _ = system.immersive();
            }));
        }
    })
    .expect("no se pudo iniciar Slint");
    app::run(system, resumed, active, db).expect("falló la interfaz");
}
