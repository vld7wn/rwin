//! Host observations and eligibility. Eligibility is not a support claim.

use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HostOs {
    Windows,
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Architecture {
    X86_64,
    Aarch64,
    X86,
    Other,
}

impl Architecture {
    pub fn from_rust_arch(value: &str) -> Self {
        match value {
            "x86_64" => Self::X86_64,
            "aarch64" => Self::Aarch64,
            "x86" => Self::X86,
            _ => Self::Other,
        }
    }
}

impl fmt::Display for Architecture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::X86_64 => "x86_64",
            Self::Aarch64 => "aarch64",
            Self::X86 => "x86",
            Self::Other => "other",
        })
    }
}

/// Values observed locally. Unknown properties are not filled with defaults.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WindowsDetails {
    pub edition_id: Option<String>,
    pub installation_type: Option<String>,
    pub display_version: Option<String>,
    pub build: Option<u32>,
    pub update_build_revision: Option<u32>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HostInfo {
    pub os: HostOs,
    pub process_architecture: Architecture,
    pub native_architecture: Option<Architecture>,
    pub windows: Option<WindowsDetails>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowsEdition {
    Home,
    Pro,
}

impl fmt::Display for WindowsEdition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Home => "Home",
            Self::Pro => "Pro",
        })
    }
}

/// A specific edition and build, not a proof of integration compatibility.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CandidateTarget {
    pub edition: WindowsEdition,
    pub build: u32,
    pub update_build_revision: u32,
}

impl fmt::Display for CandidateTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Windows 11 {} ({}.{}, x86_64)",
            self.edition, self.build, self.update_build_revision
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TargetBlock {
    NonWindows,
    NonNativeX64,
    UnknownArchitecture,
    IncompleteWindowsMetadata,
    NonClientWindows,
    UnsupportedEdition,
    PreWindows11Build,
}

impl fmt::Display for TargetBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NonWindows => "non-Windows development host",
            Self::NonNativeX64 => "native x86_64 Windows required",
            Self::UnknownArchitecture => "native architecture unknown",
            Self::IncompleteWindowsMetadata => "required Windows metadata unavailable",
            Self::NonClientWindows => "not a Windows client installation",
            Self::UnsupportedEdition => "edition not in the initial Home/Pro scope",
            Self::PreWindows11Build => "build predates Windows 11",
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TargetAssessment {
    CandidateUnverified(CandidateTarget),
    Blocked(TargetBlock),
}

pub fn assess_target(host: &HostInfo) -> TargetAssessment {
    let blocked = TargetAssessment::Blocked;
    if host.os != HostOs::Windows {
        return blocked(TargetBlock::NonWindows);
    }
    if host.native_architecture.is_none() {
        return blocked(TargetBlock::UnknownArchitecture);
    }
    if host.native_architecture != Some(Architecture::X86_64)
        || host.process_architecture != Architecture::X86_64
    {
        return blocked(TargetBlock::NonNativeX64);
    }
    let Some(windows) = &host.windows else {
        return blocked(TargetBlock::IncompleteWindowsMetadata);
    };
    let (Some(installation), Some(edition), Some(build), Some(ubr)) = (
        windows.installation_type.as_deref(),
        windows.edition_id.as_deref(),
        windows.build,
        windows.update_build_revision,
    ) else {
        return blocked(TargetBlock::IncompleteWindowsMetadata);
    };
    if !installation.eq_ignore_ascii_case("Client") {
        return blocked(TargetBlock::NonClientWindows);
    }
    if build < 22000 {
        return blocked(TargetBlock::PreWindows11Build);
    }
    // Only canonical Home and Pro are candidates. N and other variants
    // require explicit expansion of the support matrix.
    let edition = if edition.eq_ignore_ascii_case("Core") {
        WindowsEdition::Home
    } else if edition.eq_ignore_ascii_case("Professional") {
        WindowsEdition::Pro
    } else {
        return blocked(TargetBlock::UnsupportedEdition);
    };
    TargetAssessment::CandidateUnverified(CandidateTarget {
        edition,
        build,
        update_build_revision: ubr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(edition: &str, build: u32) -> HostInfo {
        HostInfo {
            os: HostOs::Windows,
            process_architecture: Architecture::X86_64,
            native_architecture: Some(Architecture::X86_64),
            windows: Some(WindowsDetails {
                edition_id: Some(edition.into()),
                installation_type: Some("Client".into()),
                display_version: Some("test".into()),
                build: Some(build),
                update_build_revision: Some(123),
            }),
        }
    }

    #[test]
    fn home_and_pro_are_unverified_candidates() {
        for (edition, expected) in [
            ("Core", WindowsEdition::Home),
            ("Professional", WindowsEdition::Pro),
        ] {
            assert_eq!(
                assess_target(&client(edition, 26200)),
                TargetAssessment::CandidateUnverified(CandidateTarget {
                    edition: expected,
                    build: 26200,
                    update_build_revision: 123,
                })
            );
        }
    }

    #[test]
    fn non_windows_is_blocked() {
        let mut host = client("Core", 26200);
        host.os = HostOs::Other;
        assert_eq!(
            assess_target(&host),
            TargetAssessment::Blocked(TargetBlock::NonWindows)
        );
    }

    #[test]
    fn server_cannot_be_a_client_candidate() {
        let mut host = client("Professional", 26300);
        host.windows.as_mut().unwrap().installation_type = Some("Server".into());
        assert_eq!(
            assess_target(&host),
            TargetAssessment::Blocked(TargetBlock::NonClientWindows)
        );
    }

    #[test]
    fn windows_10_and_other_editions_are_blocked() {
        assert_eq!(
            assess_target(&client("Professional", 19045)),
            TargetAssessment::Blocked(TargetBlock::PreWindows11Build)
        );
        assert_eq!(
            assess_target(&client("Enterprise", 26200)),
            TargetAssessment::Blocked(TargetBlock::UnsupportedEdition)
        );
    }

    #[test]
    fn missing_metadata_and_emulation_are_blocked() {
        let mut host = client("Core", 26200);
        host.windows.as_mut().unwrap().update_build_revision = None;
        assert_eq!(
            assess_target(&host),
            TargetAssessment::Blocked(TargetBlock::IncompleteWindowsMetadata)
        );
        host.native_architecture = Some(Architecture::Aarch64);
        assert_eq!(
            assess_target(&host),
            TargetAssessment::Blocked(TargetBlock::NonNativeX64)
        );
        host.native_architecture = None;
        assert_eq!(
            assess_target(&host),
            TargetAssessment::Blocked(TargetBlock::UnknownArchitecture)
        );
    }
}
