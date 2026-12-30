//! Planned component boundaries and their dependency graph.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ModuleId {
    Platform,
    Design,
    Integration,
    Recovery,
    Shell,
    Panels,
    Explorer,
    Search,
    Monitor,
    Settings,
    Tools,
    Disk,
    Photo,
    Media,
    Capture,
}

impl ModuleId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Platform => "platform",
            Self::Design => "design",
            Self::Integration => "integration",
            Self::Recovery => "recovery",
            Self::Shell => "shell",
            Self::Panels => "panels",
            Self::Explorer => "explorer",
            Self::Search => "search",
            Self::Monitor => "monitor",
            Self::Settings => "settings",
            Self::Tools => "tools",
            Self::Disk => "disk",
            Self::Photo => "photo",
            Self::Media => "media",
            Self::Capture => "capture",
        }
    }
}

impl fmt::Display for ModuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ModuleId {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        CATALOG
            .iter()
            .find(|entry| entry.id.as_str() == value)
            .map(|entry| entry.id)
            .ok_or_else(|| format!("unknown module: {value}"))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModuleStage {
    Planned,
    Foundation,
}

impl fmt::Display for ModuleStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Planned => "planned",
            Self::Foundation => "foundation",
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ModuleSpec {
    pub id: ModuleId,
    pub stage: ModuleStage,
    pub dependencies: &'static [ModuleId],
    pub purpose: &'static str,
}

use ModuleId::*;

pub const CATALOG: &[ModuleSpec] = &[
    ModuleSpec {
        id: Platform,
        stage: ModuleStage::Foundation,
        dependencies: &[],
        purpose: "Read-only platform observations and native API boundary",
    },
    ModuleSpec {
        id: Design,
        stage: ModuleStage::Foundation,
        dependencies: &[],
        purpose: "Original Liquid Glass design tokens",
    },
    ModuleSpec {
        id: Recovery,
        stage: ModuleStage::Planned,
        dependencies: &[Platform],
        purpose: "Independent native recovery and rollback",
    },
    ModuleSpec {
        id: Integration,
        stage: ModuleStage::Foundation,
        dependencies: &[Platform, Recovery],
        purpose: "Dry-run dependency and acceptance gates; no installer",
    },
    ModuleSpec {
        id: Shell,
        stage: ModuleStage::Planned,
        dependencies: &[Design, Integration],
        purpose: "Independent desktop, taskbar, launcher and session",
    },
    ModuleSpec {
        id: Monitor,
        stage: ModuleStage::Planned,
        dependencies: &[Design, Integration],
        purpose: "Unified metrics, task manager and history",
    },
    ModuleSpec {
        id: Panels,
        stage: ModuleStage::Planned,
        dependencies: &[Shell, Monitor],
        purpose: "Quick settings, notifications and system panels",
    },
    ModuleSpec {
        id: Explorer,
        stage: ModuleStage::Planned,
        dependencies: &[Design, Integration],
        purpose: "File manager, file operations and pickers",
    },
    ModuleSpec {
        id: Search,
        stage: ModuleStage::Planned,
        dependencies: &[Explorer, Integration],
        purpose: "Local search and indexing",
    },
    ModuleSpec {
        id: Settings,
        stage: ModuleStage::Planned,
        dependencies: &[Design, Integration],
        purpose: "Unified system and RWin settings",
    },
    ModuleSpec {
        id: Tools,
        stage: ModuleStage::Planned,
        dependencies: &[Design, Integration],
        purpose: "Independent system utilities",
    },
    ModuleSpec {
        id: Disk,
        stage: ModuleStage::Planned,
        dependencies: &[Explorer, Monitor],
        purpose: "Disk usage, cleaning and volume management",
    },
    ModuleSpec {
        id: Photo,
        stage: ModuleStage::Planned,
        dependencies: &[Design, Integration],
        purpose: "Image viewer",
    },
    ModuleSpec {
        id: Media,
        stage: ModuleStage::Planned,
        dependencies: &[Design, Integration],
        purpose: "Media player",
    },
    ModuleSpec {
        id: Capture,
        stage: ModuleStage::Planned,
        dependencies: &[Design, Integration],
        purpose: "Screenshots and recording",
    },
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlanError {
    Duplicate(ModuleId),
    Missing(ModuleId),
    Cycle(ModuleId),
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(id) => write!(f, "duplicate module definition: {id}"),
            Self::Missing(id) => write!(f, "missing module definition: {id}"),
            Self::Cycle(id) => write!(f, "module dependency cycle at: {id}"),
        }
    }
}

impl std::error::Error for PlanError {}

/// Returns a deterministic dependency-first plan. It does not activate anything.
pub fn dependency_plan(
    catalog: &[ModuleSpec],
    requested: &[ModuleId],
) -> Result<Vec<ModuleId>, PlanError> {
    let mut defs = BTreeMap::new();
    for spec in catalog {
        if defs.insert(spec.id, spec).is_some() {
            return Err(PlanError::Duplicate(spec.id));
        }
    }
    let mut visiting = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut ordered = Vec::new();
    for &id in requested {
        visit(id, &defs, &mut visiting, &mut visited, &mut ordered)?;
    }
    Ok(ordered)
}

fn visit(
    id: ModuleId,
    defs: &BTreeMap<ModuleId, &ModuleSpec>,
    visiting: &mut BTreeSet<ModuleId>,
    visited: &mut BTreeSet<ModuleId>,
    ordered: &mut Vec<ModuleId>,
) -> Result<(), PlanError> {
    if visited.contains(&id) {
        return Ok(());
    }
    if !visiting.insert(id) {
        return Err(PlanError::Cycle(id));
    }
    let spec = defs.get(&id).ok_or(PlanError::Missing(id))?;
    for &dependency in spec.dependencies {
        visit(dependency, defs, visiting, visited, ordered)?;
    }
    visiting.remove(&id);
    visited.insert(id);
    ordered.push(id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entire_catalog_is_acyclic_and_depends_on_declared_modules() {
        let requested: Vec<_> = CATALOG.iter().map(|spec| spec.id).collect();
        let ordered = dependency_plan(CATALOG, &requested).unwrap();
        assert_eq!(ordered.len(), CATALOG.len());
        for spec in CATALOG {
            let position = ordered.iter().position(|id| *id == spec.id).unwrap();
            for dependency in spec.dependencies {
                let earlier = ordered.iter().position(|id| id == dependency).unwrap();
                assert!(earlier < position);
            }
        }
    }

    #[test]
    fn shared_dependencies_are_deduplicated() {
        let plan = dependency_plan(CATALOG, &[Shell, Monitor, Shell]).unwrap();
        assert_eq!(plan, vec![Design, Platform, Recovery, Integration, Shell, Monitor]);
    }

    #[test]
    fn invalid_graphs_fail_closed() {
        let a = ModuleSpec {
            id: Platform,
            stage: ModuleStage::Planned,
            dependencies: &[Design],
            purpose: "",
        };
        let b = ModuleSpec {
            id: Design,
            dependencies: &[Platform],
            ..a
        };
        assert_eq!(
            dependency_plan(&[a, b], &[Platform]),
            Err(PlanError::Cycle(Platform))
        );
        assert_eq!(
            dependency_plan(&[a], &[Platform]),
            Err(PlanError::Missing(Design))
        );
        assert_eq!(
            dependency_plan(&[a, a], &[Platform]),
            Err(PlanError::Duplicate(Platform))
        );
    }

    #[test]
    fn ids_round_trip() {
        for spec in CATALOG {
            assert_eq!(spec.id.as_str().parse::<ModuleId>().unwrap(), spec.id);
        }
        assert!("windows".parse::<ModuleId>().is_err());
    }
}
