#![cfg(target_os = "android")]

use std::ffi::c_void;

use ash::vk;
use bytemuck::{Pod, Zeroable};

use crate::game::{DrawItem, DrawPush, GameWorld};
use crate::mesh_gen::{MeshRange, StaticGeometry, Vertex};

const VERT_SPV: &[u8] = include_bytes!("../shaders/paper_toon.vert.spv");
const FRAG_SPV: &[u8] = include_bytes!("../shaders/paper_toon.frag.spv");

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct CameraUbo {
    pub view_proj: [[[f32; 4]; 4]; 2],
    pub eye_pos: [[f32; 4]; 2],
    pub sun_dir: [f32; 4],
}

pub struct VkRenderer {
    device: ash::Device,
    queue: vk::Queue,
    extent: vk::Extent2D,
    render_pass: vk::RenderPass,
    descriptor_set_layout: vk::DescriptorSetLayout,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    descriptor_pool: vk::DescriptorPool,
    descriptor_set: vk::DescriptorSet,
    cmd_pool: vk::CommandPool,
    cmd_buffer: vk::CommandBuffer,
    fence: vk::Fence,

    // Unified static geometry buffer (all origami/paper primitives)
    vertex_buf: vk::Buffer,
    vertex_mem: vk::DeviceMemory,
    index_buf: vk::Buffer,
    index_mem: vk::DeviceMemory,
    mesh_ranges: [MeshRange; 5],

    // Host-visible Camera UBO
    ubo_buf: vk::Buffer,
    ubo_mem: vk::DeviceMemory,
    ubo_ptr: *mut c_void,

    // Shared 2-layer stereo depth buffer
    depth_image: vk::Image,
    depth_mem: vk::DeviceMemory,
    depth_view: vk::ImageView,

    // Per-swapchain-image stereo views and framebuffers (created once, kept until shutdown)
    color_views: Vec<vk::ImageView>,
    framebuffers: Vec<vk::Framebuffer>,
}

impl VkRenderer {
    pub unsafe fn new(
        instance: &ash::Instance,
        phys_dev: vk::PhysicalDevice,
        device: ash::Device,
        queue_family_index: u32,
        queue: vk::Queue,
        color_format: vk::Format,
        width: u32,
        height: u32,
        swapchain_images: &[vk::Image],
    ) -> Result<Self, String> {
        let extent = vk::Extent2D { width, height };
        let mem_props = unsafe { instance.get_physical_device_memory_properties(phys_dev) };

        // 1. Multiview RenderPass (renders both stereo eyes in 1 single pass via VK_KHR_multiview)
        let color_att = vk::AttachmentDescription::default()
            .format(color_format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);

        let depth_format = vk::Format::D32_SFLOAT;
        let depth_att = vk::AttachmentDescription::default()
            .format(depth_format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::DONT_CARE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);

        let attachments = [color_att, depth_att];
        let color_ref = [vk::AttachmentReference::default()
            .attachment(0)
            .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
        let depth_ref = vk::AttachmentReference::default()
            .attachment(1)
            .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);

        let subpass = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&color_ref)
            .depth_stencil_attachment(&depth_ref)];

        let dependency = [vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                    | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
            )
            .dst_stage_mask(
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                    | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
            )
            .dst_access_mask(
                vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                    | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            )];

        let view_masks = [0b11u32];
        let corr_masks = [0b11u32];
        let mut multiview_info = vk::RenderPassMultiviewCreateInfo::default()
            .view_masks(&view_masks)
            .correlation_masks(&corr_masks);

        let rp_info = vk::RenderPassCreateInfo::default()
            .attachments(&attachments)
            .subpasses(&subpass)
            .dependencies(&dependency)
            .push_next(&mut multiview_info);

        let render_pass = unsafe { device.create_render_pass(&rp_info, None) }
            .map_err(|e| format!("create_render_pass failed: {e:?}"))?;

        // 2. Shared 2-layer stereo depth image + view
        let depth_img_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(depth_format)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(2)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);

        let depth_image = unsafe { device.create_image(&depth_img_info, None) }
            .map_err(|e| format!("create depth image failed: {e:?}"))?;
        let depth_reqs = unsafe { device.get_image_memory_requirements(depth_image) };
        let depth_mem_type = find_memory_type(
            &mem_props,
            depth_reqs.memory_type_bits,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        )?;
        let depth_mem = unsafe {
            device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(depth_reqs.size)
                    .memory_type_index(depth_mem_type),
                None,
            )
        }
        .map_err(|e| format!("alloc depth mem failed: {e:?}"))?;
        unsafe { device.bind_image_memory(depth_image, depth_mem, 0) }
            .map_err(|e| format!("bind depth mem failed: {e:?}"))?;

        let depth_view = unsafe {
            device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(depth_image)
                    .view_type(vk::ImageViewType::TYPE_2D_ARRAY)
                    .format(depth_format)
                    .subresource_range(
                        vk::ImageSubresourceRange::default()
                            .aspect_mask(vk::ImageAspectFlags::DEPTH)
                            .level_count(1)
                            .layer_count(2),
                    ),
                None,
            )
        }
        .map_err(|e| format!("create depth view failed: {e:?}"))?;

        // 3. Per-swapchain-image 2-layer stereo views & framebuffers
        let mut color_views = Vec::with_capacity(swapchain_images.len());
        let mut framebuffers = Vec::with_capacity(swapchain_images.len());
        for &img in swapchain_images {
            let view = unsafe {
                device.create_image_view(
                    &vk::ImageViewCreateInfo::default()
                        .image(img)
                        .view_type(vk::ImageViewType::TYPE_2D_ARRAY)
                        .format(color_format)
                        .subresource_range(
                            vk::ImageSubresourceRange::default()
                                .aspect_mask(vk::ImageAspectFlags::COLOR)
                                .level_count(1)
                                .layer_count(2),
                        ),
                    None,
                )
            }
            .map_err(|e| format!("create color view failed: {e:?}"))?;

            let fb_atts = [view, depth_view];
            let fb = unsafe {
                device.create_framebuffer(
                    &vk::FramebufferCreateInfo::default()
                        .render_pass(render_pass)
                        .attachments(&fb_atts)
                        .width(width)
                        .height(height)
                        .layers(1), // Must be 1 when using VK_KHR_multiview!
                    None,
                )
            }
            .map_err(|e| format!("create framebuffer failed: {e:?}"))?;
            color_views.push(view);
            framebuffers.push(fb);
        }

        // 4. Descriptor Set Layout + Pipeline Layout (1 UBO + 112-byte Push Constants)
        let ubo_binding = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)];

        let descriptor_set_layout = unsafe {
            device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&ubo_binding),
                None,
            )
        }
        .map_err(|e| format!("create descriptor set layout failed: {e:?}"))?;

        let push_range = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            .offset(0)
            .size(std::mem::size_of::<DrawPush>() as u32)];

        let set_layouts = [descriptor_set_layout];
        let pipeline_layout = unsafe {
            device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&set_layouts)
                    .push_constant_ranges(&push_range),
                None,
            )
        }
        .map_err(|e| format!("create pipeline layout failed: {e:?}"))?;

        // 5. Graphics Pipeline from precompiled Vulkan 1.1 SPIR-V shaders (< 5 ms!)
        let vert_mod = create_shader_module(&device, VERT_SPV)?;
        let frag_mod = create_shader_module(&device, FRAG_SPV)?;
        let entry_name = c"main";

        let stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(vert_mod)
                .name(entry_name),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(frag_mod)
                .name(entry_name),
        ];

        let vert_binding = [vk::VertexInputBindingDescription::default()
            .binding(0)
            .stride(std::mem::size_of::<Vertex>() as u32)
            .input_rate(vk::VertexInputRate::VERTEX)];
        let vert_attrs = [
            vk::VertexInputAttributeDescription::default()
                .location(0)
                .binding(0)
                .format(vk::Format::R32G32B32_SFLOAT)
                .offset(0),
            vk::VertexInputAttributeDescription::default()
                .location(1)
                .binding(0)
                .format(vk::Format::R32G32B32_SFLOAT)
                .offset(12),
        ];
        let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&vert_binding)
            .vertex_attribute_descriptions(&vert_attrs);

        let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);

        let viewport = [vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: width as f32,
            height: height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        }];
        let scissor = [vk::Rect2D {
            offset: vk::Offset2D { x: 0, y: 0 },
            extent,
        }];
        let viewport_state = vk::PipelineViewportStateCreateInfo::default()
            .viewports(&viewport)
            .scissors(&scissor);

        let rasterizer = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::NONE)
            .front_face(vk::FrontFace::CLOCKWISE)
            .line_width(1.0);

        let multisampling = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);

        let depth_stencil = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(true)
            .depth_write_enable(true)
            .depth_compare_op(vk::CompareOp::LESS);

        let color_blend_att = [vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)
            .blend_enable(false)];
        let color_blend = vk::PipelineColorBlendStateCreateInfo::default()
            .attachments(&color_blend_att);

        let pipe_info = [vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vertex_input)
            .input_assembly_state(&input_assembly)
            .viewport_state(&viewport_state)
            .rasterization_state(&rasterizer)
            .multisample_state(&multisampling)
            .depth_stencil_state(&depth_stencil)
            .color_blend_state(&color_blend)
            .layout(pipeline_layout)
            .render_pass(render_pass)
            .subpass(0)];

        let pipeline = unsafe { device.create_graphics_pipelines(vk::PipelineCache::null(), &pipe_info, None) }
            .map_err(|(_, e)| format!("create_graphics_pipelines failed: {e:?}"))?[0];

        unsafe {
            device.destroy_shader_module(vert_mod, None);
            device.destroy_shader_module(frag_mod, None);
        }

        // 6. Static unified geometry buffers (host-visible coherent — tiny ~40 KB total!)
        let geom = StaticGeometry::build();
        let (vertex_buf, vertex_mem) = create_host_buffer(
            &device,
            &mem_props,
            vk::BufferUsageFlags::VERTEX_BUFFER,
            bytemuck::cast_slice(&geom.vertices),
        )?;
        let (index_buf, index_mem) = create_host_buffer(
            &device,
            &mem_props,
            vk::BufferUsageFlags::INDEX_BUFFER,
            bytemuck::cast_slice(&geom.indices),
        )?;

        // 7. Persistently mapped Camera UBO + Descriptor Pool/Set
        let ubo_size = std::mem::size_of::<CameraUbo>() as u64;
        let (ubo_buf, ubo_mem) = create_empty_host_buffer(
            &device,
            &mem_props,
            vk::BufferUsageFlags::UNIFORM_BUFFER,
            ubo_size,
        )?;
        let ubo_ptr = unsafe { device.map_memory(ubo_mem, 0, ubo_size, vk::MemoryMapFlags::empty()) }
            .map_err(|e| format!("map UBO failed: {e:?}"))?;

        let pool_sizes = [vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::UNIFORM_BUFFER)
            .descriptor_count(1)];
        let descriptor_pool = unsafe {
            device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(1)
                    .pool_sizes(&pool_sizes),
                None,
            )
        }
        .map_err(|e| format!("create descriptor pool failed: {e:?}"))?;

        let descriptor_set = unsafe {
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(descriptor_pool)
                    .set_layouts(&set_layouts),
            )
        }
        .map_err(|e| format!("alloc descriptor set failed: {e:?}"))?[0];

        let buf_info = [vk::DescriptorBufferInfo::default()
            .buffer(ubo_buf)
            .offset(0)
            .range(ubo_size)];
        let write = [vk::WriteDescriptorSet::default()
            .dst_set(descriptor_set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .buffer_info(&buf_info)];
        unsafe { device.update_descriptor_sets(&write, &[]) };

        // 8. Command pool, command buffer, and fence
        let cmd_pool = unsafe {
            device.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(queue_family_index)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )
        }
        .map_err(|e| format!("create command pool failed: {e:?}"))?;

        let cmd_buffer = unsafe {
            device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(cmd_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )
        }
        .map_err(|e| format!("alloc cmd buffer failed: {e:?}"))?[0];

        let fence = unsafe {
            device.create_fence(
                &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                None,
            )
        }
        .map_err(|e| format!("create fence failed: {e:?}"))?;

        Ok(Self {
            device,
            queue,
            extent,
            render_pass,
            descriptor_set_layout,
            pipeline_layout,
            pipeline,
            descriptor_pool,
            descriptor_set,
            cmd_pool,
            cmd_buffer,
            fence,
            vertex_buf,
            vertex_mem,
            index_buf,
            index_mem,
            mesh_ranges: geom.ranges,
            ubo_buf,
            ubo_mem,
            ubo_ptr,
            depth_image,
            depth_mem,
            depth_view,
            color_views,
            framebuffers,
        })
    }

    /// Renders the entire stereo frame in a single multiview Vulkan pass with strict fence sync.
    pub unsafe fn render_frame(
        &self,
        swapchain_index: usize,
        ubo: &CameraUbo,
        items: &[DrawItem],
    ) -> Result<(), String> {
        let fences = [self.fence];
        unsafe {
            self.device
                .wait_for_fences(&fences, true, u64::MAX)
                .map_err(|e| format!("wait_for_fences start failed: {e:?}"))?;
            self.device
                .reset_fences(&fences)
                .map_err(|e| format!("reset_fences failed: {e:?}"))?;

            // Upload Camera UBO
            std::ptr::copy_nonoverlapping(
                ubo as *const CameraUbo as *const u8,
                self.ubo_ptr as *mut u8,
                std::mem::size_of::<CameraUbo>(),
            );

            self.device
                .reset_command_buffer(self.cmd_buffer, vk::CommandBufferResetFlags::empty())
                .map_err(|e| format!("reset_command_buffer failed: {e:?}"))?;

            self.device
                .begin_command_buffer(
                    self.cmd_buffer,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .map_err(|e| format!("begin_command_buffer failed: {e:?}"))?;

            let clear_values = [
                vk::ClearValue {
                    color: vk::ClearColorValue {
                        float32: GameWorld::SKY_CLEAR,
                    },
                },
                vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue {
                        depth: 1.0,
                        stencil: 0,
                    },
                },
            ];

            let rp_begin = vk::RenderPassBeginInfo::default()
                .render_pass(self.render_pass)
                .framebuffer(self.framebuffers[swapchain_index])
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent: self.extent,
                })
                .clear_values(&clear_values);

            self.device
                .cmd_begin_render_pass(self.cmd_buffer, &rp_begin, vk::SubpassContents::INLINE);

            self.device.cmd_bind_pipeline(
                self.cmd_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline,
            );
            self.device.cmd_bind_descriptor_sets(
                self.cmd_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline_layout,
                0,
                &[self.descriptor_set],
                &[],
            );
            self.device
                .cmd_bind_vertex_buffers(self.cmd_buffer, 0, &[self.vertex_buf], &[0]);
            self.device.cmd_bind_index_buffer(
                self.cmd_buffer,
                self.index_buf,
                0,
                vk::IndexType::UINT32,
            );

            for item in items {
                let range = self.mesh_ranges[item.mesh as usize];
                self.device.cmd_push_constants(
                    self.cmd_buffer,
                    self.pipeline_layout,
                    vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                    0,
                    bytemuck::bytes_of(&item.push),
                );
                self.device.cmd_draw_indexed(
                    self.cmd_buffer,
                    range.index_count,
                    1,
                    range.index_offset,
                    0,
                    0,
                );
            }

            self.device.cmd_end_render_pass(self.cmd_buffer);
            self.device
                .end_command_buffer(self.cmd_buffer)
                .map_err(|e| format!("end_command_buffer failed: {e:?}"))?;

            let cmds = [self.cmd_buffer];
            let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
            self.device
                .queue_submit(self.queue, &submit, self.fence)
                .map_err(|e| format!("queue_submit failed: {e:?}"))?;

            // Explicit sync before xrReleaseSwapchainImage: guarantees zero Adreno GPU page fault!
            self.device
                .wait_for_fences(&fences, true, u64::MAX)
                .map_err(|e| format!("wait_for_fences end failed: {e:?}"))?;
        }
        Ok(())
    }
}

impl Drop for VkRenderer {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_fence(self.fence, None);
            self.device.destroy_command_pool(self.cmd_pool, None);
            self.device.destroy_descriptor_pool(self.descriptor_pool, None);
            self.device.unmap_memory(self.ubo_mem);
            self.device.destroy_buffer(self.ubo_buf, None);
            self.device.free_memory(self.ubo_mem, None);
            self.device.destroy_buffer(self.index_buf, None);
            self.device.free_memory(self.index_mem, None);
            self.device.destroy_buffer(self.vertex_buf, None);
            self.device.free_memory(self.vertex_mem, None);
            self.device.destroy_pipeline(self.pipeline, None);
            self.device.destroy_pipeline_layout(self.pipeline_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.descriptor_set_layout, None);
            for &fb in &self.framebuffers {
                self.device.destroy_framebuffer(fb, None);
            }
            for &v in &self.color_views {
                self.device.destroy_image_view(v, None);
            }
            self.device.destroy_image_view(self.depth_view, None);
            self.device.destroy_image(self.depth_image, None);
            self.device.free_memory(self.depth_mem, None);
            self.device.destroy_render_pass(self.render_pass, None);
        }
    }
}

fn find_memory_type(
    props: &vk::PhysicalDeviceMemoryProperties,
    type_filter: u32,
    required: vk::MemoryPropertyFlags,
) -> Result<u32, String> {
    for i in 0..props.memory_type_count {
        if (type_filter & (1 << i)) != 0
            && props.memory_types[i as usize]
                .property_flags
                .contains(required)
        {
            return Ok(i);
        }
    }
    Err(format!("No suitable Vulkan memory type for {required:?}"))
}

fn create_shader_module(device: &ash::Device, bytes: &[u8]) -> Result<vk::ShaderModule, String> {
    if bytes.len() % 4 != 0 {
        return Err("SPIR-V bytecode length is not a multiple of 4".into());
    }
    let words: Vec<u32> = bytes
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    let info = vk::ShaderModuleCreateInfo::default().code(&words);
    unsafe { device.create_shader_module(&info, None) }
        .map_err(|e| format!("create_shader_module failed: {e:?}"))
}

fn create_empty_host_buffer(
    device: &ash::Device,
    mem_props: &vk::PhysicalDeviceMemoryProperties,
    usage: vk::BufferUsageFlags,
    size: u64,
) -> Result<(vk::Buffer, vk::DeviceMemory), String> {
    let buf = unsafe {
        device.create_buffer(
            &vk::BufferCreateInfo::default()
                .size(size)
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE),
            None,
        )
    }
    .map_err(|e| format!("create_buffer failed: {e:?}"))?;
    let reqs = unsafe { device.get_buffer_memory_requirements(buf) };
    let mem_type = find_memory_type(
        mem_props,
        reqs.memory_type_bits,
        vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
    )?;
    let mem = unsafe {
        device.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(reqs.size)
                .memory_type_index(mem_type),
            None,
        )
    }
    .map_err(|e| format!("allocate_memory failed: {e:?}"))?;
    unsafe { device.bind_buffer_memory(buf, mem, 0) }
        .map_err(|e| format!("bind_buffer_memory failed: {e:?}"))?;
    Ok((buf, mem))
}

fn create_host_buffer(
    device: &ash::Device,
    mem_props: &vk::PhysicalDeviceMemoryProperties,
    usage: vk::BufferUsageFlags,
    data: &[u8],
) -> Result<(vk::Buffer, vk::DeviceMemory), String> {
    let (buf, mem) = create_empty_host_buffer(device, mem_props, usage, data.len() as u64)?;
    unsafe {
        let ptr = device
            .map_memory(mem, 0, data.len() as u64, vk::MemoryMapFlags::empty())
            .map_err(|e| format!("map_memory failed: {e:?}"))?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr as *mut u8, data.len());
        device.unmap_memory(mem);
    }
    Ok((buf, mem))
}
