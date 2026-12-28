//! Consulta y apertura de apps mediante las APIs oficiales, por JNI.
use crate::core::AppEntry;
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

    fn with_env<T>(self, f: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T>) -> Result<T> {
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

    pub fn list_apps(self) -> Result<Vec<AppEntry>> {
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
                    Ok(AppEntry {
                        label: string(env, label)?,
                        package: string(env, package)?,
                        activity: string(env, name)?,
                    })
                })?;
                if app.package != OWN_PACKAGE {
                    apps.push(app);
                }
            }
            Ok(apps)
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
