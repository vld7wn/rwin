//! Read-only host probe. Native API bindings are confined to the Windows module.

pub mod monitor;

use rwin_core::target::{Architecture, HostInfo};

#[cfg(windows)]
mod windows;

pub fn probe_host() -> HostInfo {
    let process_architecture = Architecture::from_rust_arch(std::env::consts::ARCH);
    #[cfg(windows)]
    {
        windows::probe(process_architecture)
    }
    #[cfg(not(windows))]
    {
        HostInfo {
            os: rwin_core::target::HostOs::Other,
            process_architecture,
            native_architecture: None,
            windows: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rwin_core::target::{TargetAssessment, TargetBlock, assess_target};

    #[test]
    fn non_windows_never_reports_synthetic_windows_metadata() {
        let host = probe_host();
        if !cfg!(windows) {
            assert!(host.windows.is_none());
            assert_eq!(
                assess_target(&host),
                TargetAssessment::Blocked(TargetBlock::NonWindows)
            );
        }
    }

    #[test]
    fn process_architecture_is_observed() {
        assert_eq!(
            probe_host().process_architecture,
            Architecture::from_rust_arch(std::env::consts::ARCH)
        );
    }
}
