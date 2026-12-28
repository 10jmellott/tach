use super::{wgpu_backend_display_name, wgpu_backend_key, DetectedGpuBackend, NativeBenchProbeReport};

fn device_type_rank(ty: wgpu::DeviceType) -> u8 {
    match ty {
        wgpu::DeviceType::DiscreteGpu => 5,
        wgpu::DeviceType::IntegratedGpu => 4,
        wgpu::DeviceType::VirtualGpu => 3,
        wgpu::DeviceType::Other => 2,
        wgpu::DeviceType::Cpu => 1,
    }
}

fn device_type_label(ty: wgpu::DeviceType) -> &'static str {
    match ty {
        wgpu::DeviceType::DiscreteGpu => "Discrete GPU",
        wgpu::DeviceType::IntegratedGpu => "Integrated GPU",
        wgpu::DeviceType::VirtualGpu => "Virtual GPU",
        wgpu::DeviceType::Cpu => "CPU Software",
        wgpu::DeviceType::Other => "Other",
    }
}

/// Enumerates native GPU backends available on the current OS/hardware.
pub fn probe_native_backends() -> NativeBenchProbeReport {
    let candidates = [
        ("vulkan", "Vulkan", wgpu::Backends::VULKAN),
        ("dx12", "DirectX 12", wgpu::Backends::DX12),
        ("metal", "Metal", wgpu::Backends::METAL),
        ("opengl", "OpenGL", wgpu::Backends::GL),
    ];

    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::VULKAN
        | wgpu::Backends::DX12
        | wgpu::Backends::METAL
        | wgpu::Backends::GL;
    desc.flags = wgpu::InstanceFlags::empty();
    let instance = wgpu::Instance::new(desc);

    let mut backends = Vec::with_capacity(candidates.len());
    for (api_key, display_name, flag) in candidates {
        let mut adapters = pollster::block_on(instance.enumerate_adapters(flag));
        adapters.retain(|a| a.get_info().backend != wgpu::Backend::Noop);
        adapters.sort_by(|a, b| {
            let ia = a.get_info();
            let ib = b.get_info();
            device_type_rank(ib.device_type).cmp(&device_type_rank(ia.device_type))
        });

        if let Some(best) = adapters.first() {
            let info = best.get_info();
            let features = best.features();
            let limits = best.limits();
            backends.push(DetectedGpuBackend {
                api: wgpu_backend_key(info.backend).to_string(),
                display_name: wgpu_backend_display_name(info.backend).to_string(),
                available: true,
                adapter_name: Some(info.name),
                device_type: Some(device_type_label(info.device_type).to_string()),
                driver: (!info.driver.is_empty()).then_some(info.driver),
                driver_info: (!info.driver_info.is_empty()).then_some(info.driver_info),
                supports_timestamps: features.contains(wgpu::Features::TIMESTAMP_QUERY),
                max_texture_dim: limits.max_texture_dimension_2d,
            });
        } else {
            backends.push(DetectedGpuBackend {
                api: api_key.to_string(),
                display_name: display_name.to_string(),
                available: false,
                adapter_name: None,
                device_type: None,
                driver: None,
                driver_info: None,
                supports_timestamps: false,
                max_texture_dim: 0,
            });
        }
    }

    // Prefer hardware Vulkan / DX12 / Metal over OpenGL and software CPU adapters.
    let recommended_api = backends
        .iter()
        .filter(|b| b.available)
        .max_by_key(|b| {
            let hw = if b.device_type.as_deref() == Some("CPU Software") {
                0u8
            } else {
                10u8
            };
            let api_pref = match b.api.as_str() {
                "vulkan" => 4,
                "dx12" => 4,
                "metal" => 4,
                "opengl" => 2,
                _ => 1,
            };
            hw + api_pref
        })
        .map(|b| b.api.clone())
        .unwrap_or_else(|| "auto".to_string());

    NativeBenchProbeReport {
        platform: std::env::consts::OS.to_string(),
        recommended_api,
        backends,
    }
}
