//! Punto de entrada. Android carga una librería (cdylib), no un `main`.
mod app;

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(android: slint::android::AndroidApp) {
    slint::android::init(android).expect("no se pudo iniciar Slint");
    app::run().expect("falló la interfaz");
}
