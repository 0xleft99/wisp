//! WebGL `UNMASKED_*` strings, split by OS feature so a Windows build does not
//! contain Metal / Mesa renderer text.

/// WebGL `UNMASKED_VENDOR_WEBGL` / `UNMASKED_RENDERER_WEBGL`.
///
/// Windows: ANGLE + D3D11. Linux: ANGLE + OpenGL/Mesa. macOS: ANGLE Metal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Webgl {
    pub vendor: String,
    pub renderer: String,
    pub version: Option<String>,
}

impl Webgl {
    pub fn new(vendor: impl Into<String>, renderer: impl Into<String>) -> Self {
        Self {
            vendor: vendor.into(),
            renderer: renderer.into(),
            version: Some("WebGL 1.0 (OpenGL ES 2.0 Chromium)".into()),
        }
    }

    #[cfg(feature = "fp-win")]
    /// Chrome's ANGLE string includes the PCI id: `(0x00002786)`.
    pub(crate) fn win_angle(vendor: &str, gpu: &str, pci: u32) -> Self {
        Self::new(
            format!("Google Inc. ({vendor})"),
            format!("ANGLE ({vendor}, {gpu} (0x{pci:08X}) Direct3D11 vs_5_0 ps_5_0, D3D11)"),
        )
    }

    #[cfg(feature = "fp-linux")]
    pub(crate) fn linux_nvidia(gpu: &str) -> Self {
        Self::new(
            "Google Inc. (NVIDIA)",
            format!("ANGLE (NVIDIA, {gpu}/PCIe/SSE2, OpenGL 4.5.0)"),
        )
    }

    #[cfg(feature = "fp-linux")]
    pub(crate) fn linux_amd(gpu: &str, llvm: &str) -> Self {
        Self::new(
            "Google Inc. (AMD)",
            format!("ANGLE (AMD, {gpu} (navi21, LLVM {llvm}, DRM 3.57, 6.8.0), OpenGL 4.6)"),
        )
    }

    #[cfg(feature = "fp-linux")]
    pub(crate) fn linux_intel(gpu: &str) -> Self {
        Self::new(
            "Google Inc. (Intel)",
            format!("ANGLE (Intel, Mesa {gpu}, OpenGL 4.6)"),
        )
    }

    #[cfg(feature = "fp-mac")]
    pub(crate) fn mac_metal(vendor: &str, gpu: &str) -> Self {
        Self::new(
            format!("Google Inc. ({vendor})"),
            format!("ANGLE ({vendor}, ANGLE Metal Renderer: {gpu}, Unspecified Version)"),
        )
    }
}

#[cfg(feature = "fp-win")]
impl Webgl {
    pub fn nvidia_gtx_1080() -> Self {
        Self::win_angle("NVIDIA", "NVIDIA GeForce GTX 1080", 0x1B80)
    }

    pub fn nvidia_gtx_1660_super() -> Self {
        Self::win_angle("NVIDIA", "NVIDIA GeForce GTX 1660 SUPER", 0x21C4)
    }

    pub fn nvidia_rtx_2060() -> Self {
        Self::win_angle("NVIDIA", "NVIDIA GeForce RTX 2060", 0x1F08)
    }

    pub fn nvidia_rtx_3060() -> Self {
        Self::win_angle("NVIDIA", "NVIDIA GeForce RTX 3060", 0x2504)
    }

    pub fn nvidia_rtx_3060_ti() -> Self {
        Self::win_angle("NVIDIA", "NVIDIA GeForce RTX 3060 Ti", 0x2486)
    }

    pub fn nvidia_rtx_3070() -> Self {
        Self::win_angle("NVIDIA", "NVIDIA GeForce RTX 3070", 0x2484)
    }

    pub fn nvidia_rtx_3080() -> Self {
        Self::win_angle("NVIDIA", "NVIDIA GeForce RTX 3080", 0x2206)
    }

    pub fn nvidia_rtx_4060() -> Self {
        Self::win_angle("NVIDIA", "NVIDIA GeForce RTX 4060", 0x2882)
    }

    pub fn nvidia_rtx_4070() -> Self {
        Self::win_angle("NVIDIA", "NVIDIA GeForce RTX 4070", 0x2786)
    }

    pub fn nvidia_rtx_4070_ti() -> Self {
        Self::win_angle("NVIDIA", "NVIDIA GeForce RTX 4070 Ti", 0x2782)
    }

    pub fn nvidia_rtx_4080() -> Self {
        Self::win_angle("NVIDIA", "NVIDIA GeForce RTX 4080", 0x2704)
    }

    pub fn nvidia_rtx_4090() -> Self {
        Self::win_angle("NVIDIA", "NVIDIA GeForce RTX 4090", 0x2684)
    }

    pub fn amd_rx_6600() -> Self {
        Self::win_angle("AMD", "AMD Radeon RX 6600", 0x73FF)
    }

    pub fn amd_rx_6800() -> Self {
        Self::win_angle("AMD", "AMD Radeon RX 6800 XT", 0x73BF)
    }

    pub fn amd_rx_7800() -> Self {
        Self::win_angle("AMD", "AMD Radeon RX 7800 XT", 0x747E)
    }

    pub fn intel_uhd_620() -> Self {
        Self::win_angle("Intel", "Intel(R) UHD Graphics 620", 0x3EA0)
    }

    pub fn intel_uhd_630() -> Self {
        Self::win_angle("Intel", "Intel(R) UHD Graphics 630", 0x3E92)
    }

    pub fn intel_uhd_770() -> Self {
        Self::win_angle("Intel", "Intel(R) UHD Graphics 770", 0x4680)
    }

    pub fn intel_iris_xe() -> Self {
        Self::win_angle("Intel", "Intel(R) Iris(R) Xe Graphics", 0x9A49)
    }
}

#[cfg(feature = "fp-linux")]
impl Webgl {
    pub fn linux_nvidia_rtx_3060() -> Self {
        Self::linux_nvidia("NVIDIA GeForce RTX 3060")
    }

    pub fn linux_nvidia_rtx_4070() -> Self {
        Self::linux_nvidia("NVIDIA GeForce RTX 4070")
    }

    pub fn linux_amd_rx_6800() -> Self {
        Self::linux_amd("AMD Radeon RX 6800 XT", "17.0.6")
    }

    pub fn linux_intel_uhd_620() -> Self {
        Self::linux_intel("Intel(R) UHD Graphics 620 (KBL GT2)")
    }

    pub fn linux_intel_iris_xe() -> Self {
        Self::linux_intel("Intel(R) Iris(R) Xe Graphics (TGL GT2)")
    }
}

#[cfg(feature = "fp-mac")]
impl Webgl {
    pub fn mac_intel_uhd_630() -> Self {
        Self::mac_metal("Intel", "Intel(R) UHD Graphics 630")
    }

    pub fn mac_intel_iris_plus() -> Self {
        Self::mac_metal("Intel", "Intel(R) Iris(TM) Plus Graphics 655")
    }

    pub fn apple_m1() -> Self {
        Self::mac_metal("Apple", "Apple M1")
    }

    pub fn apple_m2() -> Self {
        Self::mac_metal("Apple", "Apple M2")
    }

    pub fn apple_m3() -> Self {
        Self::mac_metal("Apple", "Apple M3")
    }

    pub fn apple_m4() -> Self {
        Self::mac_metal("Apple", "Apple M4")
    }

    pub fn apple_m5() -> Self {
        Self::mac_metal("Apple", "Apple M5")
    }

    pub fn apple_m1_pro() -> Self {
        Self::mac_metal("Apple", "Apple M1 Pro")
    }

    pub fn apple_m1_max() -> Self {
        Self::mac_metal("Apple", "Apple M1 Max")
    }

    pub fn apple_m2_pro() -> Self {
        Self::mac_metal("Apple", "Apple M2 Pro")
    }

    pub fn apple_m2_max() -> Self {
        Self::mac_metal("Apple", "Apple M2 Max")
    }

    pub fn apple_m3_pro() -> Self {
        Self::mac_metal("Apple", "Apple M3 Pro")
    }

    pub fn apple_m3_max() -> Self {
        Self::mac_metal("Apple", "Apple M3 Max")
    }

    pub fn apple_m4_pro() -> Self {
        Self::mac_metal("Apple", "Apple M4 Pro")
    }

    pub fn apple_m4_max() -> Self {
        Self::mac_metal("Apple", "Apple M4 Max")
    }

    pub fn mac_radeon_pro_5300() -> Self {
        Self::mac_metal("AMD", "AMD Radeon Pro 5300")
    }
}
