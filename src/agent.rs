//! Agent definitions and multi-location resolution.
//!
//! Defines [`AgentConfig`] (the in-memory description of one AI coding
//! agent), the 20 built-in agents from the `asb` reference plus
//! Kiro/Continue/Copilot/Zed/Roo/Trae/Devin, and a [`Registry`] that merges
//! built-ins with user-defined entries from [`crate::config::Config`].

use crate::config::Config;
use crate::error::{CasbError, Result};
use crate::util::{expand_tilde, home_dir};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Where on the filesystem an agent stores its data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LocationType {
    /// `~/.something/`.
    HomeDir,
    /// `~/.config/something/` (XDG_CONFIG_HOME fallback).
    XdgConfig,
    /// `~/.local/share/something/` (XDG_DATA_HOME fallback).
    XdgData,
    /// User-defined custom path.
    Custom,
}

/// Whether the location is a directory (recursive copy) or a single file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LocationKind {
    /// A directory. Recursively backed up.
    Directory,
    /// A single file. Backed up verbatim.
    File,
}

/// One source location for an agent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentLocation {
    /// Absolute path on the user's machine.
    pub path: PathBuf,
    /// Where this location lives semantically (home, xdg-config, ...).
    pub location_type: LocationType,
    /// File or directory.
    pub kind: LocationKind,
    /// Subdirectory under the backup repo where this location is mirrored.
    pub backup_subdir: String,
}

/// High-level grouping for `casb list` output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentCategory {
    /// CLI coding assistants.
    CliCoding,
    /// IDE-integrated agents.
    Ide,
    /// Misc / general assistants.
    Assistant,
}

/// Full definition of an AI coding agent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentConfig {
    /// Stable identifier used in CLI commands.
    pub key: String,
    /// Human-readable name.
    pub display_name: String,
    /// Where this agent stores files. May contain multiple locations.
    pub locations: Vec<AgentLocation>,
    /// Category for grouping in lists.
    pub category: AgentCategory,
}

impl AgentConfig {
    /// Determine whether at least one of the agent's locations exists on disk.
    pub fn is_installed(&self) -> bool {
        self.locations.iter().any(|l| crate::util::lexists(&l.path))
    }

    /// Iterator of locations that actually exist on disk.
    ///
    /// Uses a symlink-aware existence check: a dangling symlink still
    /// counts as present, otherwise its backup copy would be treated as
    /// stale and deleted.
    pub fn installed_locations(&self) -> impl Iterator<Item = &AgentLocation> {
        self.locations
            .iter()
            .filter(|l| crate::util::lexists(&l.path))
    }

    /// The top-level subdirectory of the backup repo that holds this agent's
    /// data (`.claude` for Claude Code, `.codex` for Codex, …).
    ///
    /// Multi-location agents store each location under a nested path
    /// (`.claude/home`, `.claude/data`, `.claude/root`), so the agent's data
    /// is identified by the *first* path component. Commands that operate on
    /// "one agent's data" — git history, stats, list status — must use this
    /// rather than a single location's subdirectory, or they would only see
    /// part of the agent.
    pub fn backup_root_subdir(&self) -> String {
        self.locations
            .first()
            .map(|l| {
                l.backup_subdir
                    .split('/')
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&l.backup_subdir)
                    .to_string()
            })
            .unwrap_or_else(|| format!(".{}", self.key))
    }
}

/// Convenience constructor for [`AgentLocation`] in built-ins.
fn loc_dir(path: PathBuf, ty: LocationType, sub: &str) -> AgentLocation {
    AgentLocation {
        path,
        location_type: ty,
        kind: LocationKind::Directory,
        backup_subdir: sub.to_string(),
    }
}

fn loc_file(path: PathBuf, ty: LocationType, sub: &str) -> AgentLocation {
    AgentLocation {
        path,
        location_type: ty,
        kind: LocationKind::File,
        backup_subdir: sub.to_string(),
    }
}

/// Build the list of 20 built-in agents.
///
/// Multi-location agents (claude, opencode) carry several entries, each with
/// a distinct `backup_subdir` so that a flat-merge into a single backup repo
/// avoids collisions.
pub fn builtin_agents() -> Result<Vec<AgentConfig>> {
    let home = home_dir()?;
    let xdg_config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let xdg_data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local").join("share"));

    let agents = vec![
        // 1. Claude Code (multi-location)
        AgentConfig {
            key: "claude".into(),
            display_name: "Claude Code".into(),
            category: AgentCategory::CliCoding,
            locations: vec![
                loc_dir(home.join(".claude"), LocationType::HomeDir, ".claude/home"),
                loc_dir(
                    xdg_data.join("claude"),
                    LocationType::XdgData,
                    ".claude/data",
                ),
                loc_file(
                    home.join(".claude.json"),
                    LocationType::HomeDir,
                    ".claude/root",
                ),
            ],
        },
        // 2. Codex
        AgentConfig {
            key: "codex".into(),
            display_name: "OpenAI Codex CLI".into(),
            category: AgentCategory::CliCoding,
            locations: vec![loc_dir(
                home.join(".codex"),
                LocationType::HomeDir,
                ".codex",
            )],
        },
        // 3. Cursor
        AgentConfig {
            key: "cursor".into(),
            display_name: "Cursor".into(),
            category: AgentCategory::Ide,
            locations: vec![loc_dir(
                home.join(".cursor"),
                LocationType::HomeDir,
                ".cursor",
            )],
        },
        // 4. Gemini
        AgentConfig {
            key: "gemini".into(),
            display_name: "Google Gemini".into(),
            category: AgentCategory::CliCoding,
            locations: vec![loc_dir(
                home.join(".gemini"),
                LocationType::HomeDir,
                ".gemini",
            )],
        },
        // 5. Cline
        AgentConfig {
            key: "cline".into(),
            display_name: "Cline".into(),
            category: AgentCategory::Ide,
            locations: vec![loc_dir(
                home.join(".cline"),
                LocationType::HomeDir,
                ".cline",
            )],
        },
        // 6. Amp
        AgentConfig {
            key: "amp".into(),
            display_name: "Amp (Sourcegraph)".into(),
            category: AgentCategory::CliCoding,
            locations: vec![loc_dir(home.join(".amp"), LocationType::HomeDir, ".amp")],
        },
        // 7. Aider
        AgentConfig {
            key: "aider".into(),
            display_name: "Aider".into(),
            category: AgentCategory::CliCoding,
            locations: vec![loc_dir(
                home.join(".aider"),
                LocationType::HomeDir,
                ".aider",
            )],
        },
        // 8. OpenCode (multi-location)
        AgentConfig {
            key: "opencode".into(),
            display_name: "OpenCode".into(),
            category: AgentCategory::CliCoding,
            locations: vec![
                loc_dir(
                    xdg_config.join("opencode"),
                    LocationType::XdgConfig,
                    ".opencode/config",
                ),
                loc_dir(
                    xdg_data.join("opencode"),
                    LocationType::XdgData,
                    ".opencode/data",
                ),
            ],
        },
        // 9. Factory
        AgentConfig {
            key: "factory".into(),
            display_name: "Factory Droid".into(),
            category: AgentCategory::CliCoding,
            locations: vec![loc_dir(
                home.join(".factory"),
                LocationType::HomeDir,
                ".factory",
            )],
        },
        // 10. Windsurf
        AgentConfig {
            key: "windsurf".into(),
            display_name: "Windsurf".into(),
            category: AgentCategory::Ide,
            locations: vec![loc_dir(
                home.join(".windsurf"),
                LocationType::HomeDir,
                ".windsurf",
            )],
        },
        // 11. Plandex
        AgentConfig {
            key: "plandex".into(),
            display_name: "Plandex".into(),
            category: AgentCategory::CliCoding,
            locations: vec![loc_dir(
                home.join(".plandex-home"),
                LocationType::HomeDir,
                ".plandex",
            )],
        },
        // 12. Qwen Code
        AgentConfig {
            key: "qwencode".into(),
            display_name: "Qwen Code".into(),
            category: AgentCategory::CliCoding,
            locations: vec![loc_dir(home.join(".qwen"), LocationType::HomeDir, ".qwen")],
        },
        // 13. Amazon Q
        AgentConfig {
            key: "amazonq".into(),
            display_name: "Amazon Q".into(),
            category: AgentCategory::CliCoding,
            locations: vec![loc_dir(home.join(".q"), LocationType::HomeDir, ".amazonq")],
        },
        // 14. Kiro (NEW)
        AgentConfig {
            key: "kiro".into(),
            display_name: "Kiro".into(),
            category: AgentCategory::CliCoding,
            locations: vec![loc_dir(home.join(".kiro"), LocationType::HomeDir, ".kiro")],
        },
        // 15. Continue (NEW)
        AgentConfig {
            key: "continue".into(),
            display_name: "Continue".into(),
            category: AgentCategory::Ide,
            locations: vec![loc_dir(
                home.join(".continue"),
                LocationType::HomeDir,
                ".continue",
            )],
        },
        // 16. GitHub Copilot CLI (NEW)
        AgentConfig {
            key: "copilot".into(),
            display_name: "GitHub Copilot CLI".into(),
            category: AgentCategory::CliCoding,
            locations: vec![loc_dir(
                home.join(".copilot"),
                LocationType::HomeDir,
                ".copilot",
            )],
        },
        // 17. Zed (NEW)
        AgentConfig {
            key: "zed".into(),
            display_name: "Zed Editor".into(),
            category: AgentCategory::Ide,
            locations: vec![loc_dir(home.join(".zed"), LocationType::HomeDir, ".zed")],
        },
        // 18. Roo (NEW)
        AgentConfig {
            key: "roo".into(),
            display_name: "Roo Code".into(),
            category: AgentCategory::Ide,
            locations: vec![loc_dir(home.join(".roo"), LocationType::HomeDir, ".roo")],
        },
        // 19. Trae (NEW)
        AgentConfig {
            key: "trae".into(),
            display_name: "Trae".into(),
            category: AgentCategory::Ide,
            locations: vec![loc_dir(home.join(".trae"), LocationType::HomeDir, ".trae")],
        },
        // 20. Devin CLI (NEW)
        //
        // Devin CLI follows XDG: user config (config.json, mcp_config.json,
        // skills/, AGENTS.md, hooks) lives in the config dir, while the data
        // dir holds credentials.toml, persisted MCP OAuth tokens and the
        // downloaded CLI itself under cli/_versions/ (hundreds of MB).
        // The cli/ tree and mcp/oauth/ are excluded via agent_exclusions()
        // in config.rs; credentials.toml is caught by the built-in secret
        // patterns (`**/credentials.toml`).
        AgentConfig {
            key: "devin".into(),
            display_name: "Devin CLI".into(),
            category: AgentCategory::CliCoding,
            locations: vec![
                loc_dir(
                    xdg_config.join("devin"),
                    LocationType::XdgConfig,
                    ".devin/config",
                ),
                loc_dir(xdg_data.join("devin"), LocationType::XdgData, ".devin/data"),
            ],
        },
    ];

    Ok(agents)
}

/// Whether `key` is safe to interpolate into a backup path.
///
/// Custom agent keys become `backup_subdir` values (`.{key}`), so they
/// must match `[a-z0-9_-]+` — anything else (`/`, `..`, leading `.`)
/// would escape the agent's directory inside the backup repo.
pub(crate) fn valid_agent_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// In-memory registry of all known agents (built-in + user-configured).
#[derive(Debug, Clone)]
pub struct Registry {
    agents: Vec<AgentConfig>,
}

impl Registry {
    /// Build a registry from an explicit list of agent definitions.
    ///
    /// Unlike [`Registry::from_config`], this keeps each agent's
    /// `backup_subdir` exactly as given, which is what multi-location agents
    /// need: their locations live under nested paths (`.claude/home`,
    /// `.claude/data`) rather than a single flat directory.
    pub fn from_agents(agents: Vec<AgentConfig>) -> Self {
        let mut agents = agents;
        agents.sort_by(|a, b| a.key.cmp(&b.key));
        Self { agents }
    }

    /// Build a registry by merging built-in agents with overrides from `cfg`.
    ///
    /// User entries with `enabled = false` remove the matching built-in.
    /// User entries with explicit `locations` replace the built-in's
    /// locations entirely. Entirely new keys are appended.
    pub fn from_config(cfg: &Config) -> Result<Self> {
        let mut agents = builtin_agents()?;

        for (key, custom) in &cfg.agents {
            // The key is interpolated verbatim into `backup_subdir`
            // (`format!(".{key}")`), which becomes a path inside the
            // backup repo — a key like `a/../../b` is a path traversal.
            // Restrict custom keys to the same safe alphabet as built-ins.
            if !valid_agent_key(key) {
                return Err(CasbError::InvalidArgument(format!(
                    "invalid agent key {key:?}: only [a-z0-9_-] is allowed"
                )));
            }
            if !custom.enabled {
                agents.retain(|a| a.key != *key);
                continue;
            }
            // Compute resolved locations (custom or inherit existing).
            let resolved_locations: Vec<AgentLocation> = if custom.locations.is_empty() {
                Vec::new()
            } else {
                // Every location needs its OWN backup_subdir. Assigning the
                // same `.{key}` to all of them made each location sync into
                // the same directory: the walkdir prune then deleted the
                // previous location's files, so only the last location
                // survived — silent data loss in the backup repo.
                //
                // A single location keeps the flat `.{key}` layout (and the
                // backup layout existing users already have). Multiple
                // locations nest under `.{key}/loc<N>` so they never
                // collide; identical paths share one subdir.
                let multi = custom.locations.len() > 1;
                let mut subdir_by_path: std::collections::HashMap<PathBuf, String> =
                    std::collections::HashMap::new();
                custom
                    .locations
                    .iter()
                    .enumerate()
                    .map(|(i, p)| -> Result<AgentLocation> {
                        let path = expand_tilde(p);
                        // A relative path resolves against whatever
                        // directory `casb` happens to be invoked from —
                        // the same config would silently back up different
                        // trees (or nothing) depending on cwd. Require an
                        // absolute path or a `~` prefix.
                        if path.is_relative() {
                            return Err(CasbError::InvalidArgument(format!(
                                "agent '{key}' location {p:?} is not absolute; \
                                 use ~ or an absolute path"
                            )));
                        }
                        let kind = if path.is_file() {
                            LocationKind::File
                        } else {
                            LocationKind::Directory
                        };
                        let backup_subdir = if !multi {
                            format!(".{key}")
                        } else {
                            match subdir_by_path.get(&path) {
                                Some(existing) => existing.clone(),
                                None => {
                                    let sub = format!(".{key}/loc{i}");
                                    subdir_by_path.insert(path.clone(), sub.clone());
                                    sub
                                }
                            }
                        };
                        Ok(AgentLocation {
                            path,
                            location_type: LocationType::Custom,
                            kind,
                            backup_subdir,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?
            };

            if let Some(existing) = agents.iter_mut().find(|a| a.key == *key) {
                if let Some(name) = &custom.display_name {
                    existing.display_name = name.clone();
                }
                if !resolved_locations.is_empty() {
                    existing.locations = resolved_locations;
                }
            } else {
                agents.push(AgentConfig {
                    key: key.clone(),
                    display_name: custom.display_name.clone().unwrap_or_else(|| key.clone()),
                    category: AgentCategory::CliCoding,
                    locations: resolved_locations,
                });
            }
        }

        agents.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(Self { agents })
    }

    /// Get every agent in the registry.
    pub fn all(&self) -> &[AgentConfig] {
        &self.agents
    }

    /// Look up an agent by key.
    pub fn get(&self, key: &str) -> Result<&AgentConfig> {
        self.agents
            .iter()
            .find(|a| a.key == key)
            .ok_or_else(|| CasbError::AgentNotFound { key: key.into() })
    }

    /// Iterate over only the agents that are installed (have at least one
    /// existing location on disk).
    pub fn installed(&self) -> impl Iterator<Item = &AgentConfig> {
        self.agents.iter().filter(|a| a.is_installed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_path(name: &str) -> String {
        std::env::temp_dir()
            .join(name)
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn twenty_builtin_agents_with_unique_keys() {
        let agents = builtin_agents().unwrap();
        assert_eq!(agents.len(), 20);
        let mut keys: Vec<_> = agents.iter().map(|a| a.key.as_str()).collect();
        keys.sort();
        let mut deduped = keys.clone();
        deduped.dedup();
        assert_eq!(keys.len(), deduped.len(), "agent keys must be unique");
    }

    #[test]
    fn claude_has_three_locations() {
        let agents = builtin_agents().unwrap();
        let claude = agents.iter().find(|a| a.key == "claude").unwrap();
        assert_eq!(claude.locations.len(), 3);
        assert!(claude
            .locations
            .iter()
            .any(|l| l.kind == LocationKind::File));
    }

    #[test]
    fn opencode_has_two_locations() {
        let agents = builtin_agents().unwrap();
        let oc = agents.iter().find(|a| a.key == "opencode").unwrap();
        assert_eq!(oc.locations.len(), 2);
    }

    #[test]
    fn devin_has_two_xdg_locations() {
        let agents = builtin_agents().unwrap();
        let devin = agents.iter().find(|a| a.key == "devin").unwrap();
        assert_eq!(devin.locations.len(), 2);
        assert!(devin
            .locations
            .iter()
            .all(|l| matches!(l.kind, LocationKind::Directory)));
        assert_eq!(devin.backup_root_subdir(), ".devin");
    }

    #[test]
    fn registry_merges_custom_agent() {
        let mut cfg = Config::default();
        cfg.agents.insert(
            "myagent".to_string(),
            crate::config::CustomAgentConfig {
                enabled: true,
                display_name: Some("My Agent".into()),
                locations: vec![tmp_path("myagent")],
                exclusions: vec![],
            },
        );
        let reg = Registry::from_config(&cfg).unwrap();
        assert!(reg.get("myagent").is_ok());
        assert_eq!(reg.get("myagent").unwrap().display_name, "My Agent");
    }

    /// Regression (bead custom-multilocation-data-loss-zwi): every location
    /// of a multi-location custom agent must get a DISTINCT backup_subdir.
    /// Sharing `.{key}` made each location prune the previous one's files.
    #[test]
    fn multi_location_custom_agent_gets_distinct_subdirs() {
        let mut cfg = Config::default();
        cfg.agents.insert(
            "multi".to_string(),
            crate::config::CustomAgentConfig {
                enabled: true,
                display_name: None,
                locations: vec![tmp_path("loc-a"), tmp_path("loc-b")],
                exclusions: vec![],
            },
        );
        let reg = Registry::from_config(&cfg).unwrap();
        let agent = reg.get("multi").unwrap();
        assert_eq!(agent.locations.len(), 2);
        assert_ne!(
            agent.locations[0].backup_subdir, agent.locations[1].backup_subdir,
            "locations must not share a backup_subdir"
        );
        assert!(agent.locations[0].backup_subdir.starts_with(".multi/"));
        assert!(agent.locations[1].backup_subdir.starts_with(".multi/"));
        // Top-level subdir stays `.multi` so prune/history still scope right.
        assert_eq!(agent.backup_root_subdir(), ".multi");
    }

    /// A single-location custom agent keeps the flat `.{key}` layout.
    #[test]
    fn single_location_custom_agent_keeps_flat_subdir() {
        let mut cfg = Config::default();
        cfg.agents.insert(
            "solo".to_string(),
            crate::config::CustomAgentConfig {
                enabled: true,
                display_name: None,
                locations: vec![tmp_path("solo")],
                exclusions: vec![],
            },
        );
        let reg = Registry::from_config(&cfg).unwrap();
        assert_eq!(reg.get("solo").unwrap().locations[0].backup_subdir, ".solo");
    }

    #[test]
    fn registry_disables_builtin() {
        let mut cfg = Config::default();
        cfg.agents.insert(
            "claude".to_string(),
            crate::config::CustomAgentConfig {
                enabled: false,
                ..Default::default()
            },
        );
        let reg = Registry::from_config(&cfg).unwrap();
        assert!(reg.get("claude").is_err());
    }

    /// Regression (bead hz4): agent keys are interpolated into
    /// `backup_subdir` verbatim — `a/../../b` would escape the agent's
    /// directory inside the backup repo. Only [a-z0-9_-] is allowed.
    #[test]
    fn invalid_agent_keys_are_rejected() {
        for bad in ["a/../../b", "../x", ".hidden", "a.b", "A", "", "a b", "a/b"] {
            let mut cfg = Config::default();
            cfg.agents.insert(
                bad.to_string(),
                crate::config::CustomAgentConfig {
                    enabled: true,
                    locations: vec![tmp_path("x")],
                    ..Default::default()
                },
            );
            assert!(
                Registry::from_config(&cfg).is_err(),
                "key {bad:?} must be rejected"
            );
        }
        for good in ["my-agent_2", "x"] {
            let mut cfg = Config::default();
            cfg.agents.insert(
                good.to_string(),
                crate::config::CustomAgentConfig {
                    enabled: true,
                    locations: vec![tmp_path("x")],
                    ..Default::default()
                },
            );
            assert!(Registry::from_config(&cfg).is_ok(), "key {good:?} ok");
        }
    }

    /// Regression (bead id9): a relative custom location resolves against
    /// the invocation cwd — the same config would back up different trees
    /// depending on where `casb` runs. Reject it outright.
    #[test]
    fn relative_custom_location_is_rejected() {
        let mut cfg = Config::default();
        cfg.agents.insert(
            "rel".to_string(),
            crate::config::CustomAgentConfig {
                enabled: true,
                locations: vec!["relative/path".into()],
                ..Default::default()
            },
        );
        assert!(Registry::from_config(&cfg).is_err());
    }
}
