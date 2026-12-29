use std::ffi::{CString, c_void};
use std::mem;

use ash::khr::{surface, swapchain, wayland_surface};
use ash::{Device, Entry, Instance, vk};

use crate::font::FontCache;
use crate::render::{DrawCmd, Rect, Scene};

const VERT_SPV: &[u8] = include_bytes!("../shaders/ui.vert.spv");
const FRAG_SPV: &[u8] = include_bytes!("../shaders/ui.frag.spv");

const ATLAS_SIZE: u32 = 1024;
const MAX_INSTANCES: usize = 32_768;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct GpuInstance {
    rect: [f32; 4],
    uv: [f32; 4],
    color: [f32; 4],
    params: [f32; 4], // radius, mode, softness, extra
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PushConstants {
    viewport: [f32; 2],
    atlas_inv: [f32; 2],
}

struct AtlasPacker {
    width: u32,
    height: u32,
    cursor_x: u32,
    cursor_y: u32,
    row_h: u32,
    epoch: u64,
    cpu_data: Vec<u8>,
    dirty: bool,
}

impl AtlasPacker {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            cursor_x: 1,
            cursor_y: 1,
            row_h: 0,
            epoch: 0,
            cpu_data: vec![0u8; (width * height) as usize],
            dirty: false,
        }
    }

    fn reset(&mut self, epoch: u64) {
        self.cursor_x = 1;
        self.cursor_y = 1;
        self.row_h = 0;
        self.epoch = epoch;
        self.cpu_data.fill(0);
        self.dirty = true;
    }

    fn pack(&mut self, w: u16, h: u16, alpha: &[u8]) -> Option<[u16; 4]> {
        let uw = u32::from(w);
        let uh = u32::from(h);
        if uw == 0 || uh == 0 || uw + 2 > self.width || uh + 2 > self.height {
            return None;
        }
        if self.cursor_x + uw + 1 > self.width {
            self.cursor_x = 1;
            self.cursor_y += self.row_h + 1;
            self.row_h = 0;
        }
        if self.cursor_y + uh + 1 > self.height {
            return None;
        }
        let x0 = self.cursor_x;
        let y0 = self.cursor_y;
        for row in 0..uh {
            let src_start = (row * uw) as usize;
            let dst_start = ((y0 + row) * self.width + x0) as usize;
            if src_start + uw as usize <= alpha.len() {
                self.cpu_data[dst_start..dst_start + uw as usize]
                    .copy_from_slice(&alpha[src_start..src_start + uw as usize]);
            }
        }
        self.cursor_x += uw + 1;
        self.row_h = self.row_h.max(uh);
        self.dirty = true;
        Some([x0 as u16, y0 as u16, (x0 + uw) as u16, (y0 + uh) as u16])
    }
}

pub struct VulkanRenderer {
    _entry: Entry,
    instance: Instance,
    surface_loader: surface::Instance,
    surface: vk::SurfaceKHR,
    physical_device: vk::PhysicalDevice,
    device: Device,
    queue: vk::Queue,
    swapchain_loader: swapchain::Device,
    swapchain: vk::SwapchainKHR,
    swapchain_format: vk::Format,
    extent: vk::Extent2D,
    image_views: Vec<vk::ImageView>,
    render_pass: vk::RenderPass,
    framebuffers: Vec<vk::Framebuffer>,

    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    desc_pool: vk::DescriptorPool,
    desc_set_layout: vk::DescriptorSetLayout,
    desc_set: vk::DescriptorSet,

    atlas_image: vk::Image,
    atlas_mem: vk::DeviceMemory,
    atlas_view: vk::ImageView,
    atlas_sampler: vk::Sampler,
    atlas_staging: vk::Buffer,
    atlas_staging_mem: vk::DeviceMemory,
    atlas_staging_ptr: *mut u8,
    atlas: AtlasPacker,

    instance_buf: vk::Buffer,
    instance_mem: vk::DeviceMemory,
    instance_ptr: *mut GpuInstance,

    cmd_pool: vk::CommandPool,
    cmd_buf: vk::CommandBuffer,
    sem_acquire: vk::Semaphore,
    sem_render: vk::Semaphore,
    fence: vk::Fence,

    swapchain_dirty: bool,
}

impl VulkanRenderer {
    /// SAFETY: `wl_display` and `wl_surface` must be valid live pointers from libwayland-client.
    pub unsafe fn new(
        wl_display: *mut c_void,
        wl_surface: *mut c_void,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let entry = unsafe { Entry::load() }.map_err(|e| format!("libvulkan load failed: {e}"))?;

        let app_name = CString::new("litemiyu-desktop").unwrap();
        let app_info = vk::ApplicationInfo::default()
            .application_name(&app_name)
            .application_version(vk::make_api_version(0, 0, 2, 0))
            .api_version(vk::API_VERSION_1_2);

        let exts = [
            surface::NAME.as_ptr(),
            wayland_surface::NAME.as_ptr(),
        ];
        let create_info = vk::InstanceCreateInfo::default()
            .application_info(&app_info)
            .enabled_extension_names(&exts);

        let instance = unsafe { entry.create_instance(&create_info, None) }
            .map_err(|e| format!("vkCreateInstance failed: {e}"))?;

        let surface_loader = surface::Instance::new(&entry, &instance);
        let wl_surface_loader = wayland_surface::Instance::new(&entry, &instance);
        let wl_info = vk::WaylandSurfaceCreateInfoKHR::default()
            .display(wl_display)
            .surface(wl_surface);
        let vk_surface = unsafe { wl_surface_loader.create_wayland_surface(&wl_info, None) }
            .map_err(|e| format!("vkCreateWaylandSurfaceKHR failed: {e}"))?;

        let physical_devices = unsafe { instance.enumerate_physical_devices() }
            .map_err(|e| format!("enumerate_physical_devices failed: {e}"))?;
        let (physical_device, queue_family) = physical_devices
            .into_iter()
            .find_map(|pd| {
                let qfs = unsafe { instance.get_physical_device_queue_family_properties(pd) };
                qfs.iter().enumerate().find_map(|(i, q)| {
                    let gfx = q.queue_flags.contains(vk::QueueFlags::GRAPHICS);
                    let present = unsafe {
                        surface_loader
                            .get_physical_device_surface_support(pd, i as u32, vk_surface)
                            .unwrap_or(false)
                    };
                    (gfx && present).then_some((pd, i as u32))
                })
            })
            .ok_or_else(|| "no suitable Vulkan graphics+present queue".to_owned())?;

        let mem_props = unsafe { instance.get_physical_device_memory_properties(physical_device) };
        let queue_prio = [1.0f32];
        let q_info = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family)
            .queue_priorities(&queue_prio)];
        let dev_exts = [swapchain::NAME.as_ptr()];
        let dev_info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&q_info)
            .enabled_extension_names(&dev_exts);
        let device = unsafe { instance.create_device(physical_device, &dev_info, None) }
            .map_err(|e| format!("vkCreateDevice failed: {e}"))?;
        let queue = unsafe { device.get_device_queue(queue_family, 0) };
        let swapchain_loader = swapchain::Device::new(&instance, &device);

        // Pick format
        let formats = unsafe {
            surface_loader
                .get_physical_device_surface_formats(physical_device, vk_surface)
                .unwrap_or_default()
        };
        let swapchain_format = formats
            .iter()
            .find(|f| f.format == vk::Format::B8G8R8A8_UNORM)
            .or_else(|| formats.iter().find(|f| f.format == vk::Format::R8G8B8A8_UNORM))
            .or_else(|| formats.first())
            .map(|f| f.format)
            .unwrap_or(vk::Format::B8G8R8A8_UNORM);

        let render_pass = unsafe { create_render_pass(&device, swapchain_format)? };

        // Atlas descriptor
        let bindings = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)];
        let dsl_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
        let desc_set_layout = unsafe { device.create_descriptor_set_layout(&dsl_info, None) }
            .map_err(|e| format!("create_descriptor_set_layout: {e}"))?;

        let push_ranges = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX)
            .offset(0)
            .size(mem::size_of::<PushConstants>() as u32)];
        let set_layouts = [desc_set_layout];
        let pl_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&set_layouts)
            .push_constant_ranges(&push_ranges);
        let pipeline_layout = unsafe { device.create_pipeline_layout(&pl_info, None) }
            .map_err(|e| format!("create_pipeline_layout: {e}"))?;

        let pipeline = unsafe { create_pipeline(&device, render_pass, pipeline_layout)? };

        // Command pool & buffer
        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(queue_family)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        let cmd_pool = unsafe { device.create_command_pool(&pool_info, None) }
            .map_err(|e| format!("create_command_pool: {e}"))?;
        let alloc_info = vk::CommandBufferAllocateInfo::default()
            .command_pool(cmd_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let cmd_buf = unsafe { device.allocate_command_buffers(&alloc_info) }
            .map_err(|e| format!("allocate_command_buffers: {e}"))?[0];

        // Sync objects
        let sem_acquire = unsafe { device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None) }
            .map_err(|e| format!("create_semaphore: {e}"))?;
        let sem_render = unsafe { device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None) }
            .map_err(|e| format!("create_semaphore: {e}"))?;
        let fence = unsafe {
            device.create_fence(
                &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                None,
            )
        }
        .map_err(|e| format!("create_fence: {e}"))?;

        // R8 Glyph atlas image + staging buffer
        let img_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::R8_UNORM)
            .extent(vk::Extent3D { width: ATLAS_SIZE, height: ATLAS_SIZE, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        let atlas_image = unsafe { device.create_image(&img_info, None) }
            .map_err(|e| format!("create_image: {e}"))?;
        let img_req = unsafe { device.get_image_memory_requirements(atlas_image) };
        let img_mem_type = find_mem_type(&mem_props, img_req.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)
            .ok_or_else(|| "no device-local memory for atlas".to_owned())?;
        let atlas_mem = unsafe {
            device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(img_req.size)
                    .memory_type_index(img_mem_type),
                None,
            )
        }
        .map_err(|e| format!("allocate_memory(atlas): {e}"))?;
        unsafe { device.bind_image_memory(atlas_image, atlas_mem, 0) }
            .map_err(|e| format!("bind_image_memory: {e}"))?;

        let view_info = vk::ImageViewCreateInfo::default()
            .image(atlas_image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(vk::Format::R8_UNORM)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            });
        let atlas_view = unsafe { device.create_image_view(&view_info, None) }
            .map_err(|e| format!("create_image_view(atlas): {e}"))?;

        let sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::NEAREST)
            .min_filter(vk::Filter::NEAREST)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);
        let atlas_sampler = unsafe { device.create_sampler(&sampler_info, None) }
            .map_err(|e| format!("create_sampler: {e}"))?;

        let staging_size = (ATLAS_SIZE * ATLAS_SIZE) as u64;
        let (atlas_staging, atlas_staging_mem, raw_staging) = unsafe {
            create_mapped_buffer(&device, &mem_props, staging_size, vk::BufferUsageFlags::TRANSFER_SRC)?
        };
        let atlas_staging_ptr = raw_staging.cast::<u8>();

        // Descriptor pool & set
        let pool_sizes = [vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)];
        let dp_info = vk::DescriptorPoolCreateInfo::default()
            .pool_sizes(&pool_sizes)
            .max_sets(1);
        let desc_pool = unsafe { device.create_descriptor_pool(&dp_info, None) }
            .map_err(|e| format!("create_descriptor_pool: {e}"))?;
        let ds_info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(desc_pool)
            .set_layouts(&set_layouts);
        let desc_set = unsafe { device.allocate_descriptor_sets(&ds_info) }
            .map_err(|e| format!("allocate_descriptor_sets: {e}"))?[0];

        let img_desc = [vk::DescriptorImageInfo::default()
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .image_view(atlas_view)
            .sampler(atlas_sampler)];
        let write_ds = [vk::WriteDescriptorSet::default()
            .dst_set(desc_set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(&img_desc)];
        unsafe { device.update_descriptor_sets(&write_ds, &[]) };

        // Instance buffer (host-visible coherent)
        let inst_bytes = (MAX_INSTANCES * mem::size_of::<GpuInstance>()) as u64;
        let (instance_buf, instance_mem, raw_inst) = unsafe {
            create_mapped_buffer(&device, &mem_props, inst_bytes, vk::BufferUsageFlags::VERTEX_BUFFER)?
        };
        let instance_ptr = raw_inst.cast::<GpuInstance>();

        let mut this = Self {
            _entry: entry,
            instance,
            surface_loader,
            surface: vk_surface,
            physical_device,
            device,
            queue,
            swapchain_loader,
            swapchain: vk::SwapchainKHR::null(),
            swapchain_format,
            extent: vk::Extent2D { width: width.max(1), height: height.max(1) },
            image_views: Vec::new(),
            render_pass,
            framebuffers: Vec::new(),
            pipeline_layout,
            pipeline,
            desc_pool,
            desc_set_layout,
            desc_set,
            atlas_image,
            atlas_mem,
            atlas_view,
            atlas_sampler,
            atlas_staging,
            atlas_staging_mem,
            atlas_staging_ptr,
            atlas: AtlasPacker::new(ATLAS_SIZE, ATLAS_SIZE),
            instance_buf,
            instance_mem,
            instance_ptr,
            cmd_pool,
            cmd_buf,
            sem_acquire,
            sem_render,
            fence,
            swapchain_dirty: false,
        };
        unsafe { this.recreate_swapchain(width, height)? };
        Ok(this)
    }

    pub fn mark_resize(&mut self, width: u32, height: u32) {
        if width != self.extent.width || height != self.extent.height {
            self.extent = vk::Extent2D { width: width.max(1), height: height.max(1) };
            self.swapchain_dirty = true;
        }
    }

    unsafe fn destroy_swapchain_objs(&mut self) {
        for fb in self.framebuffers.drain(..) {
            unsafe { self.device.destroy_framebuffer(fb, None) };
        }
        for iv in self.image_views.drain(..) {
            unsafe { self.device.destroy_image_view(iv, None) };
        }
    }

    unsafe fn recreate_swapchain(&mut self, width: u32, height: u32) -> Result<(), String> {
        unsafe { self.device.device_wait_idle() }.ok();
        unsafe { self.destroy_swapchain_objs() };

        let caps = unsafe {
            self.surface_loader
                .get_physical_device_surface_capabilities(self.physical_device, self.surface)
        }
        .map_err(|e| format!("surface caps: {e}"))?;

        let extent = if caps.current_extent.width != u32::MAX {
            caps.current_extent
        } else {
            vk::Extent2D {
                width: width.clamp(caps.min_image_extent.width, caps.max_image_extent.width).max(1),
                height: height.clamp(caps.min_image_extent.height, caps.max_image_extent.height).max(1),
            }
        };
        self.extent = extent;

        let min_images = (caps.min_image_count + 1).min(if caps.max_image_count == 0 { 3 } else { caps.max_image_count });
        let old = self.swapchain;
        let sc_info = vk::SwapchainCreateInfoKHR::default()
            .surface(self.surface)
            .min_image_count(min_images)
            .image_format(self.swapchain_format)
            .image_color_space(vk::ColorSpaceKHR::SRGB_NONLINEAR)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
            .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
            .pre_transform(caps.current_transform)
            .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
            .present_mode(vk::PresentModeKHR::FIFO)
            .clipped(true)
            .old_swapchain(old);

        let new_sc = unsafe { self.swapchain_loader.create_swapchain(&sc_info, None) }
            .map_err(|e| format!("create_swapchain: {e}"))?;
        if old != vk::SwapchainKHR::null() {
            unsafe { self.swapchain_loader.destroy_swapchain(old, None) };
        }
        self.swapchain = new_sc;

        let images = unsafe { self.swapchain_loader.get_swapchain_images(new_sc) }
            .map_err(|e| format!("get_swapchain_images: {e}"))?;
        for img in images {
            let iv_info = vk::ImageViewCreateInfo::default()
                .image(img)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(self.swapchain_format)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });
            let iv = unsafe { self.device.create_image_view(&iv_info, None) }
                .map_err(|e| format!("create_image_view: {e}"))?;
            let attachments = [iv];
            let fb_info = vk::FramebufferCreateInfo::default()
                .render_pass(self.render_pass)
                .attachments(&attachments)
                .width(extent.width)
                .height(extent.height)
                .layers(1);
            let fb = unsafe { self.device.create_framebuffer(&fb_info, None) }
                .map_err(|e| format!("create_framebuffer: {e}"))?;
            self.image_views.push(iv);
            self.framebuffers.push(fb);
        }
        self.swapchain_dirty = false;
        Ok(())
    }

    pub fn render(&mut self, scene: &Scene, fonts: &mut FontCache) -> Result<(), String> {
        if self.swapchain_dirty {
            unsafe { self.recreate_swapchain(self.extent.width, self.extent.height)? };
        }

        if self.atlas.epoch != fonts.epoch {
            self.atlas.reset(fonts.epoch);
        }

        unsafe {
            self.device.wait_for_fences(&[self.fence], true, u64::MAX).ok();
            self.device.reset_fences(&[self.fence]).ok();
        }

        let acquire = unsafe {
            self.swapchain_loader
                .acquire_next_image(self.swapchain, u64::MAX, self.sem_acquire, vk::Fence::null())
        };
        let img_idx = match acquire {
            Ok((idx, _)) => idx,
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                self.swapchain_dirty = true;
                return Ok(());
            }
            Err(e) => return Err(format!("acquire_next_image: {e}")),
        };

        // Build batches (grouped by scissor clip rect)
        let s = scene.scale;
        let full_clip = Rect::new(0.0, 0.0, self.extent.width as f32, self.extent.height as f32);
        let mut clips: Vec<Rect> = vec![full_clip];
        let mut batches: Vec<(vk::Rect2D, u32, u32)> = Vec::new();
        let mut cur_scissor = to_vk_rect(full_clip, self.extent);
        let mut batch_start = 0u32;
        let mut count = 0usize;

        let out_slice = unsafe { std::slice::from_raw_parts_mut(self.instance_ptr, MAX_INSTANCES) };

        for cmd in &scene.cmds {
            if count >= MAX_INSTANCES {
                break;
            }
            match cmd {
                DrawCmd::PushClip(r) => {
                    if count as u32 > batch_start {
                        batches.push((cur_scissor, batch_start, count as u32 - batch_start));
                        batch_start = count as u32;
                    }
                    let scaled = Rect::new(r.x * s, r.y * s, r.w * s, r.h * s);
                    let next = clips.last().copied().unwrap_or(full_clip).intersect(scaled);
                    clips.push(next);
                    cur_scissor = to_vk_rect(next, self.extent);
                }
                DrawCmd::PopClip => {
                    if count as u32 > batch_start {
                        batches.push((cur_scissor, batch_start, count as u32 - batch_start));
                        batch_start = count as u32;
                    }
                    if clips.len() > 1 {
                        clips.pop();
                    }
                    let top = clips.last().copied().unwrap_or(full_clip);
                    cur_scissor = to_vk_rect(top, self.extent);
                }
                DrawCmd::Rect { rect, radius, color, alpha, stroke } => {
                    out_slice[count] = GpuInstance {
                        rect: [rect.x * s, rect.y * s, rect.w * s, rect.h * s],
                        uv: [0.0; 4],
                        color: color.rgba_f32(*alpha),
                        params: [*radius * s, 0.0, *stroke * s, 0.0],
                    };
                    count += 1;
                }
                DrawCmd::Shadow { rect, radius, blur, color, alpha } => {
                    out_slice[count] = GpuInstance {
                        rect: [rect.x * s, rect.y * s, rect.w * s, rect.h * s],
                        uv: [0.0; 4],
                        color: color.rgba_f32(*alpha),
                        params: [*radius * s, 2.0, *blur * s, 0.0],
                    };
                    count += 1;
                }
                DrawCmd::Diamond { rect, color, alpha } => {
                    out_slice[count] = GpuInstance {
                        rect: [rect.x * s, rect.y * s, rect.w * s, rect.h * s],
                        uv: [0.0; 4],
                        color: color.rgba_f32(*alpha),
                        params: [0.0, 3.0, 0.0, 0.0],
                    };
                    count += 1;
                }
                DrawCmd::Moon { rect, color, alpha } => {
                    out_slice[count] = GpuInstance {
                        rect: [rect.x * s, rect.y * s, rect.w * s, rect.h * s],
                        uv: [0.0; 4],
                        color: color.rgba_f32(*alpha),
                        params: [0.0, 4.0, 0.0, 0.0],
                    };
                    count += 1;
                }
                DrawCmd::Glyph { key, x, y, color, alpha } => {
                    let Some(g) = fonts.get_mut(key) else { continue };
                    if !g.atlas_uploaded {
                        if let Some(uv) = self.atlas.pack(g.width, g.height, &g.alpha) {
                            g.atlas_uv = uv;
                            g.atlas_uploaded = true;
                        } else {
                            continue;
                        }
                    }
                    let gx = (*x * s).round() + f32::from(g.bearing_x);
                    let gy = (*y * s).round() + f32::from(g.bearing_y);
                    out_slice[count] = GpuInstance {
                        rect: [gx, gy, f32::from(g.width), f32::from(g.height)],
                        uv: [
                            f32::from(g.atlas_uv[0]),
                            f32::from(g.atlas_uv[1]),
                            f32::from(g.atlas_uv[2]),
                            f32::from(g.atlas_uv[3]),
                        ],
                        color: color.rgba_f32(*alpha),
                        params: [0.0, 1.0, 0.0, 0.0],
                    };
                    count += 1;
                }
            }
        }
        if count as u32 > batch_start {
            batches.push((cur_scissor, batch_start, count as u32 - batch_start));
        }

        // Record command buffer
        unsafe {
            self.device.reset_command_buffer(self.cmd_buf, vk::CommandBufferResetFlags::empty()).ok();
            self.device
                .begin_command_buffer(
                    self.cmd_buf,
                    &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .map_err(|e| format!("begin_command_buffer: {e}"))?;

            // Upload glyph atlas if dirty
            if self.atlas.dirty {
                std::ptr::copy_nonoverlapping(
                    self.atlas.cpu_data.as_ptr(),
                    self.atlas_staging_ptr,
                    self.atlas.cpu_data.len(),
                );
                let to_dst = vk::ImageMemoryBarrier::default()
                    .old_layout(vk::ImageLayout::UNDEFINED)
                    .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                    .src_access_mask(vk::AccessFlags::empty())
                    .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .image(self.atlas_image)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    });
                self.device.cmd_pipeline_barrier(
                    self.cmd_buf,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[to_dst],
                );
                let region = vk::BufferImageCopy::default()
                    .image_subresource(vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: 0,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .image_extent(vk::Extent3D { width: ATLAS_SIZE, height: ATLAS_SIZE, depth: 1 });
                self.device.cmd_copy_buffer_to_image(
                    self.cmd_buf,
                    self.atlas_staging,
                    self.atlas_image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[region],
                );
                let to_read = vk::ImageMemoryBarrier::default()
                    .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                    .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ)
                    .image(self.atlas_image)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    });
                self.device.cmd_pipeline_barrier(
                    self.cmd_buf,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::FRAGMENT_SHADER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[to_read],
                );
                self.atlas.dirty = false;
            }

            let bg = scene.bg.rgba_f32(1.0);
            let clear = [vk::ClearValue { color: vk::ClearColorValue { float32: bg } }];
            let rp_begin = vk::RenderPassBeginInfo::default()
                .render_pass(self.render_pass)
                .framebuffer(self.framebuffers[img_idx as usize])
                .render_area(vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: self.extent })
                .clear_values(&clear);
            self.device.cmd_begin_render_pass(self.cmd_buf, &rp_begin, vk::SubpassContents::INLINE);
            self.device.cmd_bind_pipeline(self.cmd_buf, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            self.device.cmd_bind_descriptor_sets(
                self.cmd_buf,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline_layout,
                0,
                &[self.desc_set],
                &[],
            );
            let vp = [vk::Viewport {
                x: 0.0,
                y: 0.0,
                width: self.extent.width as f32,
                height: self.extent.height as f32,
                min_depth: 0.0,
                max_depth: 1.0,
            }];
            self.device.cmd_set_viewport(self.cmd_buf, 0, &vp);

            let pc = PushConstants {
                viewport: [self.extent.width as f32, self.extent.height as f32],
                atlas_inv: [1.0 / ATLAS_SIZE as f32, 1.0 / ATLAS_SIZE as f32],
            };
            let pc_bytes = std::slice::from_raw_parts((&pc as *const PushConstants).cast::<u8>(), mem::size_of::<PushConstants>());
            self.device.cmd_push_constants(self.cmd_buf, self.pipeline_layout, vk::ShaderStageFlags::VERTEX, 0, pc_bytes);

            self.device.cmd_bind_vertex_buffers(self.cmd_buf, 0, &[self.instance_buf], &[0]);
            for (scissor, first, inst_count) in batches {
                if scissor.extent.width == 0 || scissor.extent.height == 0 {
                    continue;
                }
                self.device.cmd_set_scissor(self.cmd_buf, 0, &[scissor]);
                self.device.cmd_draw(self.cmd_buf, 4, inst_count, 0, first);
            }

            self.device.cmd_end_render_pass(self.cmd_buf);
            self.device.end_command_buffer(self.cmd_buf).map_err(|e| format!("end_command_buffer: {e}"))?;

            let wait_sems = [self.sem_acquire];
            let wait_stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
            let sig_sems = [self.sem_render];
            let cmd_bufs = [self.cmd_buf];
            let submit = [vk::SubmitInfo::default()
                .wait_semaphores(&wait_sems)
                .wait_dst_stage_mask(&wait_stages)
                .command_buffers(&cmd_bufs)
                .signal_semaphores(&sig_sems)];
            self.device.queue_submit(self.queue, &submit, self.fence).map_err(|e| format!("queue_submit: {e}"))?;

            let scs = [self.swapchain];
            let idxs = [img_idx];
            let present = vk::PresentInfoKHR::default()
                .wait_semaphores(&sig_sems)
                .swapchains(&scs)
                .image_indices(&idxs);
            match self.swapchain_loader.queue_present(self.queue, &present) {
                Ok(_) => {}
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::SUBOPTIMAL_KHR) => {
                    self.swapchain_dirty = true;
                }
                Err(e) => return Err(format!("queue_present: {e}")),
            }
        }
        Ok(())
    }
}

impl Drop for VulkanRenderer {
    fn drop(&mut self) {
        unsafe {
            self.device.device_wait_idle().ok();
            self.destroy_swapchain_objs();
            if self.swapchain != vk::SwapchainKHR::null() {
                self.swapchain_loader.destroy_swapchain(self.swapchain, None);
            }
            self.device.destroy_buffer(self.instance_buf, None);
            self.device.free_memory(self.instance_mem, None);
            self.device.destroy_buffer(self.atlas_staging, None);
            self.device.free_memory(self.atlas_staging_mem, None);
            self.device.destroy_sampler(self.atlas_sampler, None);
            self.device.destroy_image_view(self.atlas_view, None);
            self.device.destroy_image(self.atlas_image, None);
            self.device.free_memory(self.atlas_mem, None);
            self.device.destroy_descriptor_pool(self.desc_pool, None);
            self.device.destroy_pipeline(self.pipeline, None);
            self.device.destroy_pipeline_layout(self.pipeline_layout, None);
            self.device.destroy_descriptor_set_layout(self.desc_set_layout, None);
            self.device.destroy_render_pass(self.render_pass, None);
            self.device.destroy_fence(self.fence, None);
            self.device.destroy_semaphore(self.sem_render, None);
            self.device.destroy_semaphore(self.sem_acquire, None);
            self.device.destroy_command_pool(self.cmd_pool, None);
            self.device.destroy_device(None);
            self.surface_loader.destroy_surface(self.surface, None);
            self.instance.destroy_instance(None);
        }
    }
}

fn to_vk_rect(r: Rect, extent: vk::Extent2D) -> vk::Rect2D {
    let x = r.x.floor().max(0.0) as i32;
    let y = r.y.floor().max(0.0) as i32;
    let right = r.right().ceil().clamp(0.0, extent.width as f32) as i32;
    let bottom = r.bottom().ceil().clamp(0.0, extent.height as f32) as i32;
    vk::Rect2D {
        offset: vk::Offset2D { x, y },
        extent: vk::Extent2D {
            width: (right - x).max(0) as u32,
            height: (bottom - y).max(0) as u32,
        },
    }
}

fn find_mem_type(
    props: &vk::PhysicalDeviceMemoryProperties,
    filter: u32,
    req: vk::MemoryPropertyFlags,
) -> Option<u32> {
    (0..props.memory_type_count).find(|&i| {
        (filter & (1 << i)) != 0 && props.memory_types[i as usize].property_flags.contains(req)
    })
}

unsafe fn create_mapped_buffer(
    device: &Device,
    mem_props: &vk::PhysicalDeviceMemoryProperties,
    size: u64,
    usage: vk::BufferUsageFlags,
) -> Result<(vk::Buffer, vk::DeviceMemory, *mut c_void), String> {
    let buf = unsafe {
        device.create_buffer(
            &vk::BufferCreateInfo::default()
                .size(size)
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE),
            None,
        )
    }
    .map_err(|e| format!("create_buffer: {e}"))?;
    let req = unsafe { device.get_buffer_memory_requirements(buf) };
    let mem_type = find_mem_type(
        mem_props,
        req.memory_type_bits,
        vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
    )
    .ok_or_else(|| "no host-visible coherent memory".to_owned())?;
    let mem = unsafe {
        device.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(mem_type),
            None,
        )
    }
    .map_err(|e| format!("allocate_memory: {e}"))?;
    unsafe { device.bind_buffer_memory(buf, mem, 0) }.map_err(|e| format!("bind_buffer_memory: {e}"))?;
    let ptr = unsafe { device.map_memory(mem, 0, size, vk::MemoryMapFlags::empty()) }
        .map_err(|e| format!("map_memory: {e}"))?;
    Ok((buf, mem, ptr))
}

unsafe fn create_render_pass(device: &Device, format: vk::Format) -> Result<vk::RenderPass, String> {
    let color_att = [vk::AttachmentDescription::default()
        .format(format)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(vk::ImageLayout::PRESENT_SRC_KHR)];
    let color_ref = [vk::AttachmentReference::default()
        .attachment(0)
        .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&color_ref)];
    let dep = [vk::SubpassDependency::default()
        .src_subpass(vk::SUBPASS_EXTERNAL)
        .dst_subpass(0)
        .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
        .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
        .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(&color_att)
        .subpasses(&subpass)
        .dependencies(&dep);
    unsafe { device.create_render_pass(&info, None) }.map_err(|e| format!("create_render_pass: {e}"))
}

fn spv_to_u32(bytes: &[u8]) -> Vec<u32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

unsafe fn create_pipeline(
    device: &Device,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
) -> Result<vk::Pipeline, String> {
    let vert_words = spv_to_u32(VERT_SPV);
    let frag_words = spv_to_u32(FRAG_SPV);
    let vert_mod = unsafe {
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vert_words), None)
    }
    .map_err(|e| format!("vert shader: {e}"))?;
    let frag_mod = unsafe {
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&frag_words), None)
    }
    .map_err(|e| format!("frag shader: {e}"))?;

    let entry = c"main";
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vert_mod)
            .name(entry),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(frag_mod)
            .name(entry),
    ];

    let binding = [vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(mem::size_of::<GpuInstance>() as u32)
        .input_rate(vk::VertexInputRate::INSTANCE)];
    let attrs = [
        vk::VertexInputAttributeDescription::default().location(0).binding(0).format(vk::Format::R32G32B32A32_SFLOAT).offset(0),
        vk::VertexInputAttributeDescription::default().location(1).binding(0).format(vk::Format::R32G32B32A32_SFLOAT).offset(16),
        vk::VertexInputAttributeDescription::default().location(2).binding(0).format(vk::Format::R32G32B32A32_SFLOAT).offset(32),
        vk::VertexInputAttributeDescription::default().location(3).binding(0).format(vk::Format::R32G32B32A32_SFLOAT).offset(48),
    ];
    let vi = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&binding)
        .vertex_attribute_descriptions(&attrs);
    let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_STRIP);
    let vp_state = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
    let rast = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .line_width(1.0);
    let ms = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let blend_att = [vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let cb = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
    let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let ds = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);

    let gp_info = [vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vi)
        .input_assembly_state(&ia)
        .viewport_state(&vp_state)
        .rasterization_state(&rast)
        .multisample_state(&ms)
        .color_blend_state(&cb)
        .dynamic_state(&ds)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0)];

    let pipeline = unsafe { device.create_graphics_pipelines(vk::PipelineCache::null(), &gp_info, None) }
        .map_err(|(_, e)| format!("create_graphics_pipelines: {e}"))?[0];

    unsafe {
        device.destroy_shader_module(vert_mod, None);
        device.destroy_shader_module(frag_mod, None);
    }
    Ok(pipeline)
}
