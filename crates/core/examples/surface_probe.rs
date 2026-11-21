//! Проверка пути `render_to_view` (сцена → апскейл → поверхность).
//! Запускается вручную: `cargo run -p wallgen-core --example surface_probe`.

use wallgen_core::render::AudioState;
use wallgen_core::{Gpu, Renderer};

fn mean(px: &[u8]) -> f64 {
    let mut sum = 0f64;
    for c in px.chunks_exact(4) {
        sum += (c[0] as f64 + c[1] as f64 + c[2] as f64) / 3.0;
    }
    sum / (px.len() / 4) as f64
}

fn main() -> anyhow::Result<()> {
    let mut recipe = wallgen_core::template::get("ribbon-silk")?.recipe;
    recipe.output.width = 800;
    recipe.output.height = 450;

    let gpu = Gpu::new_headless()?;
    let mut renderer = Renderer::new(gpu, 800, 450)?;

    // эталон: оффскрин-рендер (RGBA8, sRGB-байты)
    let reference = renderer.render_with_audio(&recipe, &AudioState::default(), 1.0)?;
    println!("offscreen mean = {:.2}", mean(&reference));

    // эталон в половинном разрешении: сцена 400x225
    let mut half = recipe.clone();
    half.output.width = 400;
    half.output.height = 225;
    let half_ref = renderer.render_with_audio(&half, &AudioState::default(), 1.0)?;
    println!("offscreen 400x225 mean = {:.2}", mean(&half_ref));

    for scale in [1.0f32, 0.5] {
        recipe.power.resolution_scale = scale;
        let format = wgpu::TextureFormat::Bgra8UnormSrgb;
        let (w, h) = (800u32, 450u32);
        let tex = renderer.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("probe"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        renderer.render_to_view(&recipe, &AudioState::default(), 1.0, &view, format)?;

        let padded = (w * 4).div_ceil(256) * 256;
        let buf = renderer.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe-read"),
            size: (padded * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = renderer
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        renderer.gpu.queue.submit(Some(enc.finish()));
        let slice = buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        renderer
            .gpu
            .device
            .poll(wgpu::PollType::wait_indefinitely())?;
        rx.recv()??;
        let data = slice.get_mapped_range()?;
        let mut px: Vec<u8> = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..h as usize {
            let start = row * padded as usize;
            px.extend_from_slice(&data[start..start + (w * 4) as usize]);
        }
        drop(data);
        buf.unmap();
        println!("surface scale {scale} mean = {:.2}", mean(&px));
        // BGRA -> RGBA и сохранить для визуальной проверки
        let mut rgba = Vec::with_capacity(px.len());
        for c in px.chunks_exact(4) {
            rgba.extend_from_slice(&[c[2], c[1], c[0], 255]);
        }
        let img = image::RgbaImage::from_raw(w, h, rgba).unwrap();
        img.save(format!("/tmp/surface_{scale}.png")).ok();
    }
    Ok(())
}
