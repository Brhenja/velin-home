//! Fondo de pantalla: JPG y PNG fijos; GIF y MP4 como cuadros en bucle.
use crate::android::{rgba, Android};
use jni::{errors::Result, objects::{JObject, JValue}, JNIEnv};
use std::path::Path;

/// Ancho, alto y cuadros RGBA.
pub type Frames = (u32, u32, Vec<Vec<u8>>);
const STEP_MS: i64 = 100;
const MAX_MS: i64 = 4000;

fn scaled(env: &mut JNIEnv, bitmap: &JObject, max_width: i32) -> Result<(u32, u32, Vec<u8>)> {
    let w = env.call_method(bitmap, "getWidth", "()I", &[])?.i()?;
    let h = env.call_method(bitmap, "getHeight", "()I", &[])?.i()?;
    let nw = w.min(max_width);
    let nh = h * nw / w.max(1);
    let small = env.call_static_method("android/graphics/Bitmap", "createScaledBitmap",
        "(Landroid/graphics/Bitmap;IIZ)Landroid/graphics/Bitmap;",
        &[JValue::Object(bitmap), JValue::Int(nw), JValue::Int(nh), JValue::Bool(1)])?.l()?;
    Ok((nw as u32, nh as u32, rgba(env, &small, nw, nh)?))
}

impl Android {
    pub fn pick_wallpaper(self) -> Result<()> {
        self.with_env(|env, activity| env.call_method(activity, "pickWallpaper", "()V", &[])?.v())
    }

    pub fn wallpaper(self, path: &Path) -> Result<Frames> {
        let kind = std::fs::read_to_string(path.with_extension("type")).unwrap_or_default();
        self.with_env(|env, _| {
            let file = env.new_string(path.to_string_lossy())?;
            let mut out: Frames = (0, 0, Vec::new());
            let mut add = |f: (u32, u32, Vec<u8>)| {
                (out.0, out.1) = (f.0, f.1);
                out.2.push(f.2);
            };
            if kind == "video/mp4" {
                let video = env.new_object("android/media/MediaMetadataRetriever", "()V", &[])?;
                env.call_method(&video, "setDataSource", "(Ljava/lang/String;)V", &[JValue::Object(&file)])?;
                // Sin leer la duración: getFrameAtTime repite el último cuadro al pasarse.
                for t in (0..MAX_MS).step_by(STEP_MS as usize) {
                    add(env.with_local_frame(16, |env| -> Result<_> {
                        let bitmap = env.call_method(&video, "getFrameAtTime", "(JI)Landroid/graphics/Bitmap;",
                            &[JValue::Long(t * 1000), JValue::Int(3)])?.l()?;
                        scaled(env, &bitmap, 360)
                    })?);
                }
                env.call_method(&video, "release", "()V", &[])?;
            } else if kind == "image/gif" {
                let movie = env.call_static_method("android/graphics/Movie", "decodeFile",
                    "(Ljava/lang/String;)Landroid/graphics/Movie;", &[JValue::Object(&file)])?.l()?;
                let length = i64::from(env.call_method(&movie, "duration", "()I", &[])?.i()?);
                let w = env.call_method(&movie, "width", "()I", &[])?.i()?;
                let h = env.call_method(&movie, "height", "()I", &[])?.i()?;
                for t in (0..length.clamp(1, MAX_MS)).step_by(STEP_MS as usize) {
                    add(env.with_local_frame(16, |env| -> Result<_> {
                        let config = env.get_static_field("android/graphics/Bitmap$Config", "ARGB_8888",
                            "Landroid/graphics/Bitmap$Config;")?.l()?;
                        let bitmap = env.call_static_method("android/graphics/Bitmap", "createBitmap",
                            "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
                            &[JValue::Int(w), JValue::Int(h), JValue::Object(&config)])?.l()?;
                        let canvas = env.new_object("android/graphics/Canvas",
                            "(Landroid/graphics/Bitmap;)V", &[JValue::Object(&bitmap)])?;
                        env.call_method(&movie, "setTime", "(I)Z", &[JValue::Int(t as i32)])?;
                        env.call_method(&movie, "draw", "(Landroid/graphics/Canvas;FF)V",
                            &[JValue::Object(&canvas), JValue::Float(0.), JValue::Float(0.)])?;
                        scaled(env, &bitmap, 360)
                    })?);
                }
            } else {
                let bitmap = env.call_static_method("android/graphics/BitmapFactory", "decodeFile",
                    "(Ljava/lang/String;)Landroid/graphics/Bitmap;", &[JValue::Object(&file)])?.l()?;
                add(scaled(env, &bitmap, 720)?);
            }
            Ok(out)
        })
    }
}
