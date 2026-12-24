//! The way to the graphics card on Windows, chosen before any driver is started. The other apps of the family do the
//! same.
//!
//! Left alone, wgpu takes Vulkan first. 0.1.1 did, and its window was reported to flicker on a PC: Vulkan is the likely
//! cause, not a proven one, as no PC was at hand to try it on.
//! Listing the Vulkan cards can even crash inside some drivers, so Vulkan is not started at all unless there is no
//! card that can do DirectX 12.

use eframe::egui_wgpu::WgpuSetup;
use eframe::wgpu::{Backends, DeviceType, Dx12Compiler, Instance, InstanceDescriptor};

/// `cards`: the kinds of graphics card that DirectX 12 found. `Cpu` is Windows drawing without one, which is slow.
fn choose(asked: Option<Backends>, cards: &[DeviceType]) -> Backends {
    match asked {
        Some(b) => b,
        None if cards.iter().any(|c| *c != DeviceType::Cpu) => Backends::DX12,
        None => Backends::DX12 | Backends::VULKAN,
    }
}

/// `WGPU_BACKEND` and `WGPU_DX12_COMPILER` go first, to look into a problem.
pub fn configure(options: &mut eframe::NativeOptions) {
    let WgpuSetup::CreateNew(new) = &mut options.wgpu_options.wgpu_setup else { return };
    let d = &mut new.instance_descriptor;
    // the compiler that is part of Windows: otherwise it takes any other program's that it finds
    d.backend_options.dx12.shader_compiler = Dx12Compiler::from_env().unwrap_or(Dx12Compiler::Fxc);
    let asked = Backends::from_env();
    let cards: Vec<DeviceType> = if asked.is_some() {
        Vec::new()
    } else {
        let look = Instance::new(InstanceDescriptor {
            backends: Backends::DX12,
            backend_options: d.backend_options.clone(),
            ..InstanceDescriptor::new_without_display_handle()
        });
        pollster::block_on(look.enumerate_adapters(Backends::DX12)).iter().map(|a| a.get_info().device_type).collect()
    };
    d.backends = choose(asked, &cards);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vulkan_only_when_directx_has_no_card() {
        use DeviceType::*;
        assert_eq!(choose(None, &[IntegratedGpu, DiscreteGpu, Cpu]), Backends::DX12);
        assert!(choose(None, &[Cpu]).contains(Backends::VULKAN | Backends::DX12));
        assert!(choose(None, &[]).contains(Backends::VULKAN));
        assert_eq!(choose(Some(Backends::VULKAN), &[IntegratedGpu]), Backends::VULKAN);
    }
}
