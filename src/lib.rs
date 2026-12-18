mod desktop;
mod game;
mod mesh_gen;
mod vk_renderer;
mod xr_android;

#[cfg(not(target_os = "android"))]
pub use desktop::run_desktop;

#[cfg(target_os = "android")]
pub use xr_android::android_main;
