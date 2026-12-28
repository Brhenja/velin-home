//! Consulta y apertura de apps mediante las APIs oficiales, por JNI.
use crate::core::{AppEntry, ICON};
use jni::{errors::Result, objects::{JObject, JString, JValue}, JNIEnv, JavaVM};

const MAIN: &str = "android.intent.action.MAIN";
const LAUNCHER: &str = "android.intent.category.LAUNCHER";
const OWN_PACKAGE: &str = "dev.velin.home";

#[derive(Clone, Copy)]
pub struct Android {
    vm: usize,
    activity: usize,
}

impl Android {
    /// Los punteros deben venir de `AndroidApp` y siguen vivos mientras corre `android_main`.
    pub fn new(vm: *mut std::ffi::c_void, activity: *mut std::ffi::c_void) -> Self {
        Self { vm: vm as usize, activity: activity as usize }
    }

    pub(crate) fn with_env<T>(self, f: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T>) -> Result<T> {
        // SAFETY: ver `new`. `JObject` no libera la referencia global de la actividad.
        let vm = unsafe { JavaVM::from_raw(self.vm as *mut _) }?;
        let activity = unsafe { JObject::from_raw(self.activity as jni::sys::jobject) };
        let mut env = vm.attach_current_thread_permanently()?;
        let result = env.with_local_frame(32, |env| f(env, &activity));
        if result.is_err() {
            let _ = env.exception_clear();
        }
        result
    }

    pub fn list_apps(self, cached: impl Fn(&str) -> bool) -> Result<Vec<AppEntry>> {
        self.with_env(|env, activity| {
            let intent = launcher_intent(env)?;
            let pm = env.call_method(activity, "getPackageManager",
                "()Landroid/content/pm/PackageManager;", &[])?.l()?;
            let list = env.call_method(&pm, "queryIntentActivities",
                "(Landroid/content/Intent;I)Ljava/util/List;",
                &[JValue::Object(&intent), JValue::Int(0)])?.l()?;
            let size = env.call_method(&list, "size", "()I", &[])?.i()?;
            let mut apps = Vec::with_capacity(size as usize);
            for i in 0..size {
                // Un marco por app evita llenar la tabla de referencias locales.
                let app = env.with_local_frame(16, |env| -> Result<AppEntry> {
                    let info = env.call_method(&list, "get", "(I)Ljava/lang/Object;",
                        &[JValue::Int(i)])?.l()?;
                    let label = env.call_method(&info, "loadLabel",
                        "(Landroid/content/pm/PackageManager;)Ljava/lang/CharSequence;",
                        &[JValue::Object(&pm)])?.l()?;
                    let label = env.call_method(&label, "toString",
                        "()Ljava/lang/String;", &[])?.l()?;
                    let act = env.get_field(&info, "activityInfo",
                        "Landroid/content/pm/ActivityInfo;")?.l()?;
                    let package = env.get_field(&act, "packageName", "Ljava/lang/String;")?.l()?;
                    let name = env.get_field(&act, "name", "Ljava/lang/String;")?.l()?;
                    let mut entry = AppEntry {
                        label: string(env, label)?,
                        package: string(env, package)?,
                        activity: string(env, name)?,
                        icon: None,
                    };
                    if !cached(&entry.id()) {
                        entry.icon = icon(env, &info, &pm).ok();
                        if entry.icon.is_none() {
                            env.exception_clear()?;
                        }
                    }
                    Ok(entry)
                })?;
                if app.package != OWN_PACKAGE {
                    apps.push(app);
                }
            }
            Ok(apps)
        })
    }

    /// Oculta los botones de navegación; deslizar desde el borde los muestra.
    /// Debe llamarse en el hilo de la interfaz.
    pub fn immersive(self) -> Result<()> {
        self.with_env(|env, activity| {
            let window = env.call_method(activity, "getWindow", "()Landroid/view/Window;", &[])?.l()?;
            let view = env.call_method(&window, "getDecorView", "()Landroid/view/View;", &[])?.l()?;
            // LAYOUT_STABLE | LAYOUT_HIDE_NAVIGATION | HIDE_NAVIGATION | IMMERSIVE_STICKY
            env.call_method(&view, "setSystemUiVisibility", "(I)V", &[JValue::Int(0x1302)])?;
            Ok(())
        })
    }

    pub fn launch(self, app: &AppEntry) -> Result<()> {
        self.with_env(|env, activity| {
            let intent = launcher_intent(env)?;
            let package = env.new_string(&app.package)?;
            let class = env.new_string(&app.activity)?;
            let component = env.new_object("android/content/ComponentName",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&package), JValue::Object(&class)])?;
            env.call_method(&intent, "setComponent",
                "(Landroid/content/ComponentName;)Landroid/content/Intent;",
                &[JValue::Object(&component)])?;
            // NEW_TASK | RESET_TASK_IF_NEEDED
            env.call_method(&intent, "addFlags", "(I)Landroid/content/Intent;",
                &[JValue::Int(0x1020_0000)])?;
            env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V",
                &[JValue::Object(&intent)])?;
            Ok(())
        })
    }
}

fn launcher_intent<'a>(env: &mut JNIEnv<'a>) -> Result<JObject<'a>> {
    let action = env.new_string(MAIN)?;
    let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;)V",
        &[JValue::Object(&action)])?;
    let category = env.new_string(LAUNCHER)?;
    env.call_method(&intent, "addCategory", "(Ljava/lang/String;)Landroid/content/Intent;",
        &[JValue::Object(&category)])?;
    Ok(intent)
}

fn string(env: &mut JNIEnv, object: JObject) -> Result<String> {
    Ok(env.get_string(&JString::from(object))?.into())
}

/// Dibuja el Drawable (también los adaptativos) en un Bitmap y copia sus píxeles.
fn icon(env: &mut JNIEnv, info: &JObject, pm: &JObject) -> Result<Vec<u8>> {
    let side = ICON as i32;
    let drawable = env.call_method(info, "loadIcon",
        "(Landroid/content/pm/PackageManager;)Landroid/graphics/drawable/Drawable;",
        &[JValue::Object(pm)])?.l()?;
    let config = env.get_static_field("android/graphics/Bitmap$Config", "ARGB_8888",
        "Landroid/graphics/Bitmap$Config;")?.l()?;
    let bitmap = env.call_static_method("android/graphics/Bitmap", "createBitmap",
        "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
        &[JValue::Int(side), JValue::Int(side), JValue::Object(&config)])?.l()?;
    let canvas = env.new_object("android/graphics/Canvas", "(Landroid/graphics/Bitmap;)V",
        &[JValue::Object(&bitmap)])?;
    env.call_method(&drawable, "setBounds", "(IIII)V",
        &[JValue::Int(0), JValue::Int(0), JValue::Int(side), JValue::Int(side)])?;
    env.call_method(&drawable, "draw", "(Landroid/graphics/Canvas;)V", &[JValue::Object(&canvas)])?;
    rgba(env, &bitmap, side, side)
}

pub(crate) fn rgba(env: &mut JNIEnv, bitmap: &JObject, w: i32, h: i32) -> Result<Vec<u8>> {
    let array = env.new_int_array(w * h)?;
    env.call_method(&bitmap, "getPixels", "([IIIIIII)V", &[JValue::Object(&array),
        JValue::Int(0), JValue::Int(w), JValue::Int(0), JValue::Int(0),
        JValue::Int(w), JValue::Int(h)])?;
    let mut pixels = vec![0; (w * h) as usize];
    env.get_int_array_region(&array, 0, &mut pixels)?;
    env.call_method(&bitmap, "recycle", "()V", &[])?;
    // ARGB de Java a RGBA.
    Ok(pixels.iter().flat_map(|p| {
        let [a, r, g, b] = p.to_be_bytes().map(|x| x as u8);
        [r, g, b, a]
    }).collect())
}
