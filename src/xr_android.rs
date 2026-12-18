#![cfg(target_os = "android")]

use std::time::{Duration, Instant};

use android_activity::{AndroidApp, MainEvent, PollEvent};
use ash::vk::{self, Handle as _};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use log::{error, info, warn};
use openxr as xr;

use crate::game::{GameWorld, InputState, Pose};
use crate::vk_renderer::{CameraUbo, VkRenderer};

#[unsafe(no_mangle)]
pub fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("PaperWandVR"),
    );

    info!("=== Paper Wand VR (Pure Rust OpenXR + Vulkan 1.1 Multiview) starting ===");

    // Drain initial NativeActivity lifecycle events immediately so Android never ANRs
    app.poll_events(Some(Duration::ZERO), |_| {});

    if let Err(err) = run_openxr(app) {
        error!("Fatal OpenXR error: {err}");
    }
    info!("=== Paper Wand VR exited cleanly ===");
}

fn run_openxr(android_app: AndroidApp) -> Result<(), String> {
    // 1. Load Khronos Android OpenXR loader & initialize with JVM + Activity
    let entry = unsafe { xr::Entry::load() }.map_err(|e| format!("Entry::load: {e}"))?;
    entry
        .initialize_android_loader()
        .map_err(|e| format!("initialize_android_loader: {e}"))?;

    let avail = entry
        .enumerate_extensions()
        .map_err(|e| format!("enumerate_extensions: {e}"))?;
    if !avail.khr_vulkan_enable2 {
        return Err("XR_KHR_vulkan_enable2 not supported by runtime".into());
    }
    if !avail.khr_android_create_instance {
        return Err("XR_KHR_android_create_instance not supported by runtime".into());
    }

    let mut exts = xr::ExtensionSet::default();
    exts.khr_vulkan_enable2 = true;
    exts.khr_android_create_instance = true;

    let xr_instance = entry
        .create_instance(
            &xr::ApplicationInfo {
                application_name: "Paper Wand VR",
                application_version: 1,
                engine_name: "PaperWandRustVK",
                engine_version: 1,
                api_version: xr::Version::new(1, 0, 34),
            },
            &exts,
            &[],
        )
        .map_err(|e| format!("create_instance: {e}"))?;

    let props = xr_instance
        .properties()
        .map_err(|e| format!("properties: {e}"))?;
    info!(
        "OpenXR runtime: {} {}",
        props.runtime_name, props.runtime_version
    );

    let system = xr_instance
        .system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)
        .map_err(|e| format!("system: {e}"))?;

    let _reqs = xr_instance
        .graphics_requirements::<xr::Vulkan>(system)
        .map_err(|e| format!("graphics_requirements: {e}"))?;

    // 2. Create Vulkan 1.1 Instance & Device via XR_KHR_vulkan_enable2
    let vk_entry = unsafe { ash::Entry::load() }.map_err(|e| format!("ash::Entry::load: {e}"))?;
    let vk_app_info = vk::ApplicationInfo::default()
        .application_name(c"Paper Wand VR")
        .application_version(1)
        .engine_name(c"PaperWandRustVK")
        .engine_version(1)
        .api_version(vk::API_VERSION_1_1);

    let vk_instance_raw = unsafe {
        xr_instance
            .create_vulkan_instance(
                system,
                std::mem::transmute(vk_entry.static_fn().get_instance_proc_addr),
                &vk::InstanceCreateInfo::default().application_info(&vk_app_info) as *const _
                    as *const _,
            )
            .map_err(|e| format!("create_vulkan_instance XR err: {e}"))?
            .map_err(|r| format!("create_vulkan_instance VK err: {:?}", vk::Result::from_raw(r)))?
    };

    let vk_instance = unsafe {
        ash::Instance::load(
            vk_entry.static_fn(),
            vk::Instance::from_raw(vk_instance_raw as _),
        )
    };

    let vk_phys_dev = vk::PhysicalDevice::from_raw(unsafe {
        xr_instance
            .vulkan_graphics_device(system, vk_instance.handle().as_raw() as _)
            .map_err(|e| format!("vulkan_graphics_device: {e}"))? as _
    });

    // Find graphics queue family
    let queue_families =
        unsafe { vk_instance.get_physical_device_queue_family_properties(vk_phys_dev) };
    let queue_family_index = queue_families
        .iter()
        .enumerate()
        .find(|(_, p)| p.queue_flags.contains(vk::QueueFlags::GRAPHICS))
        .map(|(i, _)| i as u32)
        .ok_or_else(|| "No graphics queue family".to_string())?;

    let priorities = [1.0f32];
    let queue_infos = [vk::DeviceQueueCreateInfo::default()
        .queue_family_index(queue_family_index)
        .queue_priorities(&priorities)];

    let mut multiview_features = vk::PhysicalDeviceMultiviewFeatures::default().multiview(true);
    let dev_create_info = vk::DeviceCreateInfo::default()
        .queue_create_infos(&queue_infos)
        .push_next(&mut multiview_features);

    let vk_device_raw = unsafe {
        xr_instance
            .create_vulkan_device(
                system,
                std::mem::transmute(vk_entry.static_fn().get_instance_proc_addr),
                vk_phys_dev.as_raw() as _,
                &dev_create_info as *const _ as *const _,
            )
            .map_err(|e| format!("create_vulkan_device XR err: {e}"))?
            .map_err(|r| format!("create_vulkan_device VK err: {:?}", vk::Result::from_raw(r)))?
    };

    let vk_device = unsafe {
        ash::Device::load(
            vk_instance.fp_v1_0(),
            vk::Device::from_raw(vk_device_raw as _),
        )
    };
    let vk_queue = unsafe { vk_device.get_device_queue(queue_family_index, 0) };

    // 3. Create OpenXR Session
    let (session, mut frame_waiter, mut frame_stream) = unsafe {
        xr_instance
            .create_session::<xr::Vulkan>(
                system,
                &xr::vulkan::SessionCreateInfo {
                    instance: vk_instance.handle().as_raw() as _,
                    physical_device: vk_phys_dev.as_raw() as _,
                    device: vk_device.handle().as_raw() as _,
                    queue_family_index,
                    queue_index: 0,
                },
            )
            .map_err(|e| format!("create_session: {e}"))?
    };

    // 4. Create Reference Space (STAGE preferred, fallback to LOCAL)
    let stage_space = session
        .create_reference_space(xr::ReferenceSpaceType::STAGE, xr::Posef::IDENTITY)
        .or_else(|_| {
            warn!("STAGE space unavailable, falling back to LOCAL");
            session.create_reference_space(xr::ReferenceSpaceType::LOCAL, xr::Posef::IDENTITY)
        })
        .map_err(|e| format!("create_reference_space: {e}"))?;

    // 5. Setup Touch Plus Controller Actions (Quest 3 / 3S)
    let action_set = xr_instance
        .create_action_set("paper_wand_gameplay", "Paper Wand Gameplay", 0)
        .map_err(|e| format!("create_action_set: {e}"))?;

    let right_aim = action_set
        .create_action::<xr::Posef>("right_wand_pose", "Right Wand Aim", &[])
        .map_err(|e| format!("right_aim: {e}"))?;
    let left_grip = action_set
        .create_action::<xr::Posef>("left_grimoire_pose", "Left Grimoire Grip", &[])
        .map_err(|e| format!("left_grip: {e}"))?;
    let right_trigger = action_set
        .create_action::<f32>("cast_spell", "Cast Magic Trigger", &[])
        .map_err(|e| format!("right_trigger: {e}"))?;
    let right_grip = action_set
        .create_action::<f32>("empower_wand", "Empower Wand Grip", &[])
        .map_err(|e| format!("right_grip: {e}"))?;
    let right_a = action_set
        .create_action::<bool>("next_element", "Next Element", &[])
        .map_err(|e| format!("right_a: {e}"))?;
    let right_b = action_set
        .create_action::<bool>("prev_element", "Prev Element", &[])
        .map_err(|e| format!("right_b: {e}"))?;
    let right_haptic = action_set
        .create_action::<xr::Haptic>("wand_haptic", "Wand Haptic", &[])
        .map_err(|e| format!("right_haptic: {e}"))?;
    let left_stick = action_set
        .create_action::<xr::Vector2f>("move_stick", "Move Thumbstick", &[])
        .map_err(|e| format!("left_stick: {e}"))?;
    let left_x = action_set
        .create_action::<bool>("quick_heal", "Quick Health Magic", &[])
        .map_err(|e| format!("left_x: {e}"))?;
    let left_y = action_set
        .create_action::<bool>("reset_wave", "Reset Wave", &[])
        .map_err(|e| format!("left_y: {e}"))?;

    let touch_profile = xr_instance
        .string_to_path("/interaction_profiles/oculus/touch_controller")
        .map_err(|e| format!("profile path: {e}"))?;
    let path = |s: &str| xr_instance.string_to_path(s).unwrap();
    xr_instance
        .suggest_interaction_profile_bindings(
            touch_profile,
            &[
                xr::Binding::new(&right_aim, path("/user/hand/right/input/aim/pose")),
                xr::Binding::new(&left_grip, path("/user/hand/left/input/grip/pose")),
                xr::Binding::new(&right_trigger, path("/user/hand/right/input/trigger/value")),
                xr::Binding::new(&right_grip, path("/user/hand/right/input/squeeze/value")),
                xr::Binding::new(&right_a, path("/user/hand/right/input/a/click")),
                xr::Binding::new(&right_b, path("/user/hand/right/input/b/click")),
                xr::Binding::new(&right_haptic, path("/user/hand/right/output/haptic")),
                xr::Binding::new(&left_stick, path("/user/hand/left/input/thumbstick")),
                xr::Binding::new(&left_x, path("/user/hand/left/input/x/click")),
                xr::Binding::new(&left_y, path("/user/hand/left/input/y/click")),
            ],
        )
        .map_err(|e| format!("suggest_bindings: {e}"))?;

    session
        .attach_action_sets(&[&action_set])
        .map_err(|e| format!("attach_action_sets: {e}"))?;

    let right_aim_space = right_aim
        .create_space(&session, xr::Path::NULL, xr::Posef::IDENTITY)
        .map_err(|e| format!("right_aim_space: {e}"))?;
    let left_grip_space = left_grip
        .create_space(&session, xr::Path::NULL, xr::Posef::IDENTITY)
        .map_err(|e| format!("left_grip_space: {e}"))?;

    // 6. Create 2-layer stereo swapchain & Direct Vulkan 1.1 Multiview Renderer
    let views_cfg = xr_instance
        .enumerate_view_configuration_views(system, xr::ViewConfigurationType::PRIMARY_STEREO)
        .map_err(|e| format!("enumerate_views: {e}"))?;
    let width = views_cfg[0].recommended_image_rect_width;
    let height = views_cfg[0].recommended_image_rect_height;

    let formats = session
        .enumerate_swapchain_formats()
        .map_err(|e| format!("enumerate_formats: {e}"))?;
    let color_format = if formats.contains(&(vk::Format::R8G8B8A8_SRGB.as_raw() as u32)) {
        vk::Format::R8G8B8A8_SRGB
    } else if formats.contains(&(vk::Format::B8G8R8A8_SRGB.as_raw() as u32)) {
        vk::Format::B8G8R8A8_SRGB
    } else {
        vk::Format::from_raw(formats[0] as i32)
    };
    info!("Swapchain: {}x{} (2-layer multiview), format={:?}", width, height, color_format);

    let mut swapchain = session
        .create_swapchain(&xr::SwapchainCreateInfo {
            create_flags: xr::SwapchainCreateFlags::EMPTY,
            usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT | xr::SwapchainUsageFlags::SAMPLED,
            format: color_format.as_raw() as u32,
            sample_count: 1,
            width,
            height,
            face_count: 1,
            array_size: 2,
            mip_count: 1,
        })
        .map_err(|e| format!("create_swapchain: {e}"))?;

    let raw_images: Vec<vk::Image> = swapchain
        .enumerate_images()
        .map_err(|e| format!("enumerate_images: {e}"))?
        .into_iter()
        .map(vk::Image::from_raw)
        .collect();

    let renderer = unsafe {
        VkRenderer::new(
            &vk_instance,
            vk_phys_dev,
            vk_device.clone(),
            queue_family_index,
            vk_queue,
            color_format,
            width,
            height,
            &raw_images,
        )?
    };
    info!("Direct Vulkan 1.1 Multiview renderer initialized in <1s! Entering main loop.");

    let mut world = GameWorld::new();
    let mut event_buf = xr::EventDataBuffer::new();
    let mut session_running = false;
    let mut app_running = true;
    let mut last_time = Instant::now();
    let mut prev_a = false;
    let mut prev_b = false;
    let mut prev_x = false;
    let mut prev_y = false;
    let mut rendered_frames: u64 = 0;

    while app_running {
        // Always pump Android lifecycle events so Horizon OS never ANRs
        let poll_timeout = if session_running {
            Some(Duration::ZERO)
        } else {
            Some(Duration::from_millis(16))
        };
        android_app.poll_events(poll_timeout, |ev| {
            if let PollEvent::Main(MainEvent::Destroy) = ev {
                app_running = false;
            }
        });
        if !app_running {
            break;
        }

        // Poll OpenXR session events
        while let Some(ev) = xr_instance
            .poll_event(&mut event_buf)
            .map_err(|e| format!("poll_event: {e}"))?
        {
            match ev {
                xr::Event::SessionStateChanged(sc) => {
                    info!("OpenXR SessionState -> {:?}", sc.state());
                    match sc.state() {
                        xr::SessionState::READY => {
                            session
                                .begin(xr::ViewConfigurationType::PRIMARY_STEREO)
                                .map_err(|e| format!("session.begin: {e}"))?;
                            session_running = true;
                        }
                        xr::SessionState::STOPPING => {
                            session.end().map_err(|e| format!("session.end: {e}"))?;
                            session_running = false;
                        }
                        xr::SessionState::EXITING | xr::SessionState::LOSS_PENDING => {
                            app_running = false;
                        }
                        _ => {}
                    }
                }
                xr::Event::InstanceLossPending(_) => {
                    app_running = false;
                }
                _ => {}
            }
        }

        if !session_running || !app_running {
            continue;
        }

        // Wait & begin OpenXR frame (naturally paced to Quest 3S 72/90Hz!)
        let frame_state = frame_waiter
            .wait()
            .map_err(|e| format!("frame_waiter.wait: {e}"))?;
        frame_stream
            .begin()
            .map_err(|e| format!("frame_stream.begin: {e}"))?;

        if !frame_state.should_render {
            frame_stream
                .end(
                    frame_state.predicted_display_time,
                    xr::EnvironmentBlendMode::OPAQUE,
                    &[],
                )
                .map_err(|e| format!("frame_stream.end (empty): {e}"))?;
            continue;
        }

        let now = Instant::now();
        let dt = (now - last_time).as_secs_f32().clamp(0.001, 0.05);
        last_time = now;

        // Sync controller actions
        let _ = session.sync_actions(&[xr::ActiveActionSet::new(&action_set)]);

        // Locate stereo eye views
        let (view_flags, xr_views) = session
            .locate_views(
                xr::ViewConfigurationType::PRIMARY_STEREO,
                frame_state.predicted_display_time,
                &stage_space,
            )
            .map_err(|e| format!("locate_views: {e}"))?;

        let views_valid = view_flags.contains(xr::ViewStateFlags::ORIENTATION_VALID)
            && view_flags.contains(xr::ViewStateFlags::POSITION_VALID)
            && xr_views.len() >= 2;
        if !views_valid {
            frame_stream
                .end(
                    frame_state.predicted_display_time,
                    xr::EnvironmentBlendMode::OPAQUE,
                    &[],
                )
                .map_err(|e| format!("frame_stream.end (waiting for valid pose): {e}"))?;
            continue;
        }

        // Build input state from Quest 3S Touch Plus controllers
        let mut input = InputState::default();
        if let Some(v0) = xr_views.first() {
            let hq = xr_quat(v0.pose.orientation);
            input.head_forward_xz = (hq * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::NEG_Z);
            input.head_right_xz = (hq * Vec3::X).with_y(0.0).normalize_or(Vec3::X);
        }

        if let Ok(loc) = right_aim_space.locate(&stage_space, frame_state.predicted_display_time) {
            if loc.location_flags.contains(xr::SpaceLocationFlags::POSITION_VALID) {
                input.right_wand_tracked = true;
                input.right_wand_pose = Pose {
                    pos: xr_vec3(loc.pose.position) + world.player_offset,
                    rot: xr_quat(loc.pose.orientation),
                };
            }
        }
        if let Ok(loc) = left_grip_space.locate(&stage_space, frame_state.predicted_display_time) {
            if loc.location_flags.contains(xr::SpaceLocationFlags::POSITION_VALID) {
                input.left_grimoire_tracked = true;
                input.left_grimoire_pose = Pose {
                    pos: xr_vec3(loc.pose.position) + world.player_offset,
                    rot: xr_quat(loc.pose.orientation),
                };
            }
        }

        let trigger = right_trigger
            .state(&session, xr::Path::NULL)
            .map(|s| s.current_state)
            .unwrap_or(0.0);
        let grip = right_grip
            .state(&session, xr::Path::NULL)
            .map(|s| s.current_state)
            .unwrap_or(0.0);
        let a_now = right_a
            .state(&session, xr::Path::NULL)
            .map(|s| s.current_state)
            .unwrap_or(false);
        let b_now = right_b
            .state(&session, xr::Path::NULL)
            .map(|s| s.current_state)
            .unwrap_or(false);
        let x_now = left_x
            .state(&session, xr::Path::NULL)
            .map(|s| s.current_state)
            .unwrap_or(false);
        let y_now = left_y
            .state(&session, xr::Path::NULL)
            .map(|s| s.current_state)
            .unwrap_or(false);
        if let Ok(stick) = left_stick.state(&session, xr::Path::NULL) {
            if stick.current_state.x.abs() > 0.15 || stick.current_state.y.abs() > 0.15 {
                input.move_stick = Vec2::new(stick.current_state.x, stick.current_state.y);
            }
        }

        input.cast_pressed = trigger > 0.55;
        input.empower_held = grip > 0.40;
        input.next_element = a_now && !prev_a;
        input.prev_element = b_now && !prev_b;
        input.quick_heal = x_now && !prev_x;
        input.reset_wave = y_now && !prev_y;
        prev_a = a_now;
        prev_b = b_now;
        prev_x = x_now;
        prev_y = y_now;

        if let Some(haptic) = world.update(dt, &input) {
            let _ = right_haptic.apply_feedback(
                &session,
                xr::Path::NULL,
                &xr::HapticVibration::new()
                    .amplitude(haptic.amplitude)
                    .frequency(xr::FREQUENCY_UNSPECIFIED)
                    .duration(xr::Duration::from_nanos(haptic.duration_ms * 1_000_000)),
            );
        }

        // Compute stereo View-Projection matrices (with player locomotion offset applied!)
        let mut view_proj = [[[0.0f32; 4]; 4]; 2];
        let mut eye_pos = [[0.0f32; 4]; 2];
        for i in 0..2 {
            let v = xr_views[i];
            let pos = xr_vec3(v.pose.position) + world.player_offset;
            let rot = xr_quat(v.pose.orientation);
            let view_mat = Mat4::from_rotation_translation(rot, pos).inverse();
            let proj_mat = openxr_fov_to_vk_proj(v.fov, 0.05, 160.0);
            view_proj[i] = (proj_mat * view_mat).to_cols_array_2d();
            eye_pos[i] = [pos.x, pos.y, pos.z, 1.0];
        }

        let ubo = CameraUbo {
            view_proj,
            eye_pos,
            sun_dir: GameWorld::SUN_DIR.normalize().to_array(),
        };

        // Acquire OpenXR swapchain image -> Wait -> Render -> Release -> Submit
        let img_index = swapchain
            .acquire_image()
            .map_err(|e| format!("acquire_image: {e}"))?;
        swapchain
            .wait_image(xr::Duration::INFINITE)
            .map_err(|e| format!("wait_image: {e}"))?;

        unsafe {
            renderer.render_frame(img_index as usize, &ubo, &world.draw_list)?;
        }

        swapchain
            .release_image()
            .map_err(|e| format!("release_image: {e}"))?;

        let rect = xr::Rect2Di {
            offset: xr::Offset2Di { x: 0, y: 0 },
            extent: xr::Extent2Di {
                width: width as i32,
                height: height as i32,
            },
        };
        let proj_views = [
            xr::CompositionLayerProjectionView::new()
                .pose(xr_views[0].pose)
                .fov(xr_views[0].fov)
                .sub_image(
                    xr::SwapchainSubImage::new()
                        .swapchain(&swapchain)
                        .image_array_index(0)
                        .image_rect(rect),
                ),
            xr::CompositionLayerProjectionView::new()
                .pose(xr_views[1].pose)
                .fov(xr_views[1].fov)
                .sub_image(
                    xr::SwapchainSubImage::new()
                        .swapchain(&swapchain)
                        .image_array_index(1)
                        .image_rect(rect),
                ),
        ];

        frame_stream
            .end(
                frame_state.predicted_display_time,
                xr::EnvironmentBlendMode::OPAQUE,
                &[&xr::CompositionLayerProjection::new()
                    .space(&stage_space)
                    .views(&proj_views)],
            )
            .map_err(|e| format!("frame_stream.end: {e}"))?;

        rendered_frames += 1;
        if rendered_frames == 1 || rendered_frames == 60 || rendered_frames % 600 == 0 {
            info!("Rendered stereo frame #{rendered_frames} ({} draw items)", world.draw_list.len());
        }
    }

    // Explicit clean drop order: renderer waits for GPU idle before swapchain & Vulkan device drop!
    drop(renderer);
    drop(swapchain);
    drop(right_aim_space);
    drop(left_grip_space);
    drop(stage_space);
    drop(frame_stream);
    drop(frame_waiter);
    drop(session);
    unsafe {
        vk_device.destroy_device(None);
        vk_instance.destroy_instance(None);
    }

    Ok(())
}

fn xr_vec3(v: xr::Vector3f) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

fn xr_quat(q: xr::Quaternionf) -> Quat {
    Quat::from_xyzw(q.x, q.y, q.z, q.w)
}

/// Converts OpenXR asymmetric tangent FOV angles to a right-handed Vulkan clip-space matrix
/// (Y flipped downward for Vulkan NDC, depth mapped to [0, 1]).
fn openxr_fov_to_vk_proj(fov: xr::Fovf, near: f32, far: f32) -> Mat4 {
    let l = fov.angle_left.tan();
    let r = fov.angle_right.tan();
    let u = fov.angle_up.tan();
    let d = fov.angle_down.tan();
    let w = r - l;
    let h = u - d;
    Mat4::from_cols(
        Vec4::new(2.0 / w, 0.0, 0.0, 0.0),
        Vec4::new(0.0, -2.0 / h, 0.0, 0.0),
        Vec4::new((r + l) / w, -(u + d) / h, -far / (far - near), -1.0),
        Vec4::new(0.0, 0.0, -(far * near) / (far - near), 0.0),
    )
}
