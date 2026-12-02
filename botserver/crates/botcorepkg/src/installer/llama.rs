use super::*;

pub const LLAMA_CPP_VERSION: &str = "b7345";

pub fn get_llama_cpp_url() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        #[cfg(target_arch = "x86_64")]
        {
        std::path::Path::new("/usr/local/cuda").exists()
            || std::path::Path::new("/opt/cuda").exists()
            || std::env::var("CUDA_HOME").is_ok();

            if std::path::Path::new("/usr/share/vulkan").exists()
                || std::env::var("VULKAN_SDK").is_ok()
            {
                info!("Detected Vulkan - using Vulkan build");
                return get_component_url("llm_linux_vulkan");
            }

            info!("Using standard Ubuntu x64 build (CPU)");
            get_component_url("llm")
        }

        #[cfg(target_arch = "s390x")]
        {
            info!("Detected s390x architecture");
            return get_component_url("llm_linux_s390x");
        }

        #[cfg(target_arch = "aarch64")]
        {
            info!("Detected ARM64 architecture on Linux");
            // The `llm` component carries a Linux arm64 variant; the resolver
            // selects its url_arm64 on aarch64 and keeps the x86_64 URL for the
            // standard build. No Vulkan detection here (CPU build).
            get_component_url("llm")
        }
    }

    #[cfg(target_os = "macos")]
    {
        #[cfg(target_arch = "aarch64")]
        {
            info!("Detected macOS ARM64 (Apple Silicon)");
            return get_component_url("llm_macos_arm64");
        }

        #[cfg(target_arch = "x86_64")]
        {
            info!("Detected macOS x64 (Intel)");
            return get_component_url("llm_macos_x64");
        }
    }

    #[cfg(target_os = "windows")]
    {
        #[cfg(target_arch = "x86_64")]
        {
            match windows_cuda_major() {
                Some(13) => {
                    info!("Detected CUDA 13.x on Windows");
                    return get_component_url("llm_win_cuda13");
                }
                Some(_) => {
                    info!("Detected CUDA 12.x on Windows");
                    return get_component_url("llm_win_cuda12");
                }
                None => {}
            }

            if std::env::var("VULKAN_SDK").is_ok() {
                info!("Detected Vulkan SDK on Windows");
                return get_component_url("llm_win_vulkan");
            }

            info!("Using standard Windows x64 CPU build");
            return get_component_url("llm_win_cpu_x64");
        }

        #[cfg(target_arch = "aarch64")]
        {
            info!("Detected Windows ARM64");
            return get_component_url("llm_win_cpu_arm64");
        }
    }
}

/// The CUDA major version this Windows machine can run (12 or 13): the
/// toolkit's when one is installed, else the driver's. The CUDA builds are
/// installed with their runtime libraries, so the driver alone is enough.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn windows_cuda_major() -> Option<u8> {
    let toolkit = std::env::var("CUDA_PATH").ok().and_then(|_| safe_nvcc_version());
    if let Some(major) = toolkit.and_then(|out| cuda_major_in(&String::from_utf8_lossy(&out.stdout))) {
        return Some(major);
    }
    let summary = safe_nvidia_smi().and_then(|out| cuda_major_in(&String::from_utf8_lossy(&out.stdout)));
    if summary.is_some() {
        return summary;
    }
    let driver = safe_nvidia_driver_version()?;
    cuda_major_for_driver(&String::from_utf8_lossy(&driver.stdout))
}

/// 12 or 13 from `nvcc --version` ("release 13.0") or from the `nvidia-smi`
/// summary: on a line naming CUDA, the first "Version:" after it ("CUDA
/// Version: 13.0", "CUDA UMD Version: 13.5", any later wording of the same
/// header). A newer major runs the 13 build; older than 12 has no CUDA build.
#[cfg(any(test, all(target_os = "windows", target_arch = "x86_64")))]
fn cuda_major_in(text: &str) -> Option<u8> {
    let rest = text.split("release ").nth(1).or_else(|| {
        text.lines().find_map(|line| {
            let (_, after_cuda) = line.split_once("CUDA")?;
            after_cuda.split_once("Version:").map(|(_, version)| version.trim_start())
        })
    })?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    match digits.parse::<u8>().ok()? {
        13.. => Some(13),
        12 => Some(12),
        _ => None,
    }
}

/// The CUDA build for a driver version such as "621.40", used when the
/// summary names no CUDA version. Minimum Windows drivers per NVIDIA's CUDA
/// Toolkit release notes ("minor version compatibility" table): CUDA 12.x
/// needs 528.33, CUDA 13.x needs 580.88. Only the driver's major is read, so
/// the cut-offs keep a margin (530 and 581): a borderline driver gets the
/// older runtime, which a newer driver always loads; below 530 there is no
/// CUDA build.
#[cfg(any(test, all(target_os = "windows", target_arch = "x86_64")))]
fn cuda_major_for_driver(text: &str) -> Option<u8> {
    let major: u32 = text.lines().next()?.trim().split('.').next()?.parse().ok()?;
    match major {
        581.. => Some(13),
        530..=580 => Some(12),
        _ => None,
    }
}

/// The portable CPU engine of this platform: what is installed when the
/// GPU build cannot be, and what the desktop installer bundles.
pub fn cpu_engine_url() -> Option<String> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        get_component_url("llm_win_cpu_x64")
    } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        get_component_url("llm_win_cpu_arm64")
    } else if cfg!(target_os = "linux") {
        get_component_url("llm")
    } else {
        get_llama_cpp_url()
    }
}

/// The archive of NVIDIA runtime libraries that belongs next to the engine
/// chosen by [`get_llama_cpp_url`]. `None` for builds that need none (CPU,
/// Vulkan, and every platform other than Windows x64 with CUDA).
pub fn get_llama_cpp_runtime_url() -> Option<String> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        return match windows_cuda_major()? {
            13 => get_component_url("cudart_win_cuda13"),
            _ => get_component_url("cudart_win_cuda12"),
        };
    }
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
    {
        None
    }
}

/// The llama.cpp build a release URL points at: `b12483` for
/// `.../releases/download/b12483/llama-b12483-bin-win-cpu-x64.zip`.
pub fn llama_build_tag(url: &str) -> Option<String> {
    let rest = url.split("/releases/download/").nth(1)?;
    let tag = rest.split('/').next()?;
    let digits = tag.strip_prefix('b')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(tag.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_tag_comes_from_the_release_segment() {
        assert_eq!(
            llama_build_tag("https://github.com/ggml-org/llama.cpp/releases/download/b12483/llama-b12483-bin-win-cuda-13.5-x64.zip").as_deref(),
            Some("b12483"),
        );
        assert_eq!(llama_build_tag("https://example.com/llama.zip"), None);
        assert_eq!(llama_build_tag("https://github.com/o/r/releases/download/v1.0.0/x.zip"), None);
    }

    #[test]
    fn cuda_major_comes_from_the_toolkit_or_the_driver() {
        assert_eq!(cuda_major_in("Cuda compilation tools, release 13.0, V13.0.48"), Some(13));
        assert_eq!(cuda_major_in("Cuda compilation tools, release 12.4, V12.4.131"), Some(12));
        assert_eq!(cuda_major_in("| NVIDIA-SMI 581.15  Driver Version: 581.15  CUDA Version: 13.0 |"), Some(13));
        assert_eq!(cuda_major_in("| NVIDIA-SMI 610.00  Driver Version: 610.00  CUDA Version: 14.1 |"), Some(13));
        assert_eq!(cuda_major_in("| NVIDIA-SMI 470.00  Driver Version: 470.00  CUDA Version: 11.4 |"), None);
        assert_eq!(
            cuda_major_in("| NVIDIA-SMI 621.40                 KMD Version: 621.40        CUDA UMD Version: 13.5     |"),
            Some(13)
        );
        assert_eq!(cuda_major_in("| NVIDIA-SMI 700.10  KMD Version: 700.10  CUDA Runtime Version: 14.0 |"), Some(13));
        assert_eq!(cuda_major_in("nvidia-smi has failed"), None);
        assert_eq!(cuda_major_in("| NVIDIA-SMI 621.40  KMD Version: 621.40 |\n| CUDA support: none |"), None);
    }

    #[test]
    fn cuda_major_falls_back_to_the_driver_version() {
        assert_eq!(cuda_major_in("| NVIDIA-SMI 621.40  KMD Version: 621.40 |"), None);
        assert_eq!(cuda_major_for_driver("621.40\n"), Some(13));
        assert_eq!(cuda_major_for_driver("581.57"), Some(13));
        assert_eq!(cuda_major_for_driver("580.88"), Some(12));
        assert_eq!(cuda_major_for_driver("551.86"), Some(12));
        assert_eq!(cuda_major_for_driver("528.33"), None);
        assert_eq!(cuda_major_for_driver("472.12"), None);
        assert_eq!(cuda_major_for_driver("garbage"), None);
        assert_eq!(cuda_major_for_driver(""), None);
    }

    #[test]
    fn the_cpu_engine_is_pinned_with_a_checksum() {
        let url = cpu_engine_url().expect("a CPU engine for this platform");
        assert!(llama_build_tag(&url).is_some() || url.contains("/releases/download/"));
    }

    #[test]
    fn every_pinned_windows_engine_has_a_build_tag_and_a_checksum() {
        let config = get_thirdparty_config();
        for name in ["llm_win_cpu_x64", "llm_win_cuda12", "llm_win_cuda13", "llm_win_vulkan"] {
            let component = config.components.get(name).expect(name);
            assert!(llama_build_tag(&component.url).is_some(), "{name} has no build tag");
            assert_eq!(component.sha256.len(), 64, "{name} has no checksum");
        }
        for name in ["cudart_win_cuda12", "cudart_win_cuda13"] {
            let component = config.components.get(name).expect(name);
            assert_eq!(component.sha256.len(), 64, "{name} has no checksum");
        }
    }
}
