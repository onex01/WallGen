//! Инициализация wgpu без окна (headless) — годится для CLI и для batch-рендера.

use anyhow::{Context, Result};

use crate::raw_window_handle;

pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
}

impl Gpu {
    /// Создать headless-контекст. Backend можно задать через `WGPU_BACKEND`.
    pub fn new_headless() -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        Self::from_instance(instance, None)
    }

    /// Создать headless-контекст с предпочтением backend'а.
    ///
    /// На Android Vulkan-драйверы (особенно PowerVR) бывают заметно медленнее
    /// GLES, поэтому там имеет смысл попробовать GL.
    pub fn new_headless_with(backends: wgpu::Backends) -> Result<Self> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        let instance = wgpu::Instance::new(desc);
        Self::from_instance(instance, Some(backends))
    }

    /// Создать контекст с явным display handle — нужно на Android
    /// (поверхность создаётся из `ANativeWindow`, без display Vulkan её не принимает).
    pub fn new_with_display(display: raw_window_handle::RawDisplayHandle) -> Result<Self> {
        Self::new_with_display_and_backends(display, wgpu::Backends::all())
    }

    /// То же, но с явным набором backend'ов.
    pub fn new_with_display_and_backends(
        display: raw_window_handle::RawDisplayHandle,
        backends: wgpu::Backends,
    ) -> Result<Self> {
        let mut desc = wgpu::InstanceDescriptor {
            display: Some(Box::new(DisplayWrapper(display))),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        };
        desc.backends = backends;
        let instance = wgpu::Instance::new(desc);
        Self::from_instance(instance, Some(backends))
    }

    fn from_instance(instance: wgpu::Instance, backends: Option<wgpu::Backends>) -> Result<Self> {

        let _ = backends;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        }))
        .context("не найден GPU-адаптер (нет Vulkan/GL?)")?;

        let info = adapter.get_info();
        let limits = adapter.limits();

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("wallgen"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default().using_resolution(limits),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .context("не удалось создать wgpu-устройство")?;

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            info,
        })
    }

    pub fn max_dimension(&self) -> u32 {
        self.adapter.limits().max_texture_dimension_2d
    }
}

/// Обёртка display handle для `InstanceDescriptor::display`.
#[derive(Debug)]
struct DisplayWrapper(raw_window_handle::RawDisplayHandle);

// Display handle — непрозрачный указатель платформы; живёт дольше инстанса.
unsafe impl Send for DisplayWrapper {}
unsafe impl Sync for DisplayWrapper {}

impl raw_window_handle::HasDisplayHandle for DisplayWrapper {
    fn display_handle(
        &self,
    ) -> std::result::Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError>
    {
        let raw = self.0;
        Ok(unsafe { raw_window_handle::DisplayHandle::borrow_raw(raw) })
    }
}
