//! Where an area's exported specs go in the clone, and which repo account
//! stands in for each Auto Test account. One file per project beside the
//! Auto Test files: `<autorun root>/projects/<slug>.pwexport.json`. Kept on
//! this machine only.

use crate::autorun::recipe::project_slug;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Where one area's specs live: the feature folder's path under `suites/`,
/// such as `sl/admin/performance/definition-wizard/competencies`.
///
/// Reads the older `{side, module, feature}` shape too (as
/// `sl/<side>/<module>/<feature>`); always writes `{path}`.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct Placement {
    pub path: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Wire {
    Path { path: String },
    Old { side: String, module: String, feature: String },
}

impl<'de> Deserialize<'de> for Placement {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match Wire::deserialize(d)? {
            Wire::Path { path } => Placement { path },
            Wire::Old { side, module, feature } => Placement { path: format!("sl/{side}/{module}/{feature}") },
        })
    }
}

/// An area whose cases do not share one folder: several folders under one
/// parent, ticked by the person. Wire shape `{parent, members}`: `parent` is
/// the folder path under `suites/`, each member one folder name beneath it.
/// A group never places a case by itself - the case must be given its own
/// folder (`ExportMap::cases`) - so it only records the choices on offer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct FolderGroup {
    pub parent: String,
    pub members: Vec<String>,
}

impl FolderGroup {
    /// The full folder path of one member: the parent without a trailing
    /// `/`, then `/member`.
    pub fn member_path(&self, member: &str) -> String {
        format!("{}/{member}", self.parent.trim_end_matches('/'))
    }

    /// Checked by shape only: a member need not exist in the clone.
    pub fn validate(&self) -> Result<(), String> {
        if self.parent.trim().is_empty() {
            return Err("The group has no parent folder.".into());
        }
        if self.members.is_empty() {
            return Err(format!("The group under \"{}\" has no folders ticked.", self.parent));
        }
        let mut seen: Vec<String> = Vec::new();
        for m in &self.members {
            if m.trim().is_empty() || m.contains('/') || m.contains('\\') {
                return Err(format!("\"{m}\" is not a single folder name."));
            }
            let lower = m.to_lowercase();
            if seen.contains(&lower) {
                return Err(format!("The group lists \"{m}\" twice."));
            }
            seen.push(lower);
            Placement { path: self.member_path(m) }.validate()?;
        }
        Ok(())
    }
}

/// What an export area maps to: one folder (`{path}`, or the older
/// `{side, module, feature}`) or a `FolderGroup` (`{parent, members}`).
/// Untagged on the wire, so a map saved before groups existed loads
/// unchanged and a folder area is written exactly as it always was.
//
// `Deserialize` is hand-written, through a `Value`, for the reason
// `RecipeStep` (autorun/recipe.rs) is: a derived untagged `Deserialize` would
// lose the inner error ("missing field `path`") behind "did not match any
// variant". An object with a `members` key is a group; anything else goes to
// `Placement`'s own deserializer.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(untagged)]
pub enum AreaPlacement {
    Folder(Placement),
    Group(FolderGroup),
}

impl<'de> Deserialize<'de> for AreaPlacement {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let v = serde_json::Value::deserialize(d)?;
        if v.get("members").is_some() {
            serde_json::from_value::<FolderGroup>(v).map(AreaPlacement::Group).map_err(D::Error::custom)
        } else {
            serde_json::from_value::<Placement>(v).map(AreaPlacement::Folder).map_err(D::Error::custom)
        }
    }
}

impl From<Placement> for AreaPlacement {
    fn from(p: Placement) -> Self {
        AreaPlacement::Folder(p)
    }
}

impl AreaPlacement {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            AreaPlacement::Folder(p) => p.validate(),
            AreaPlacement::Group(g) => g.validate(),
        }
    }
}

/// A project's export choices. `accounts[env_id][tcm_account_key]` is the
/// clone's user key; `components[tcm_component_name]` is the folder name of
/// the repo's common component (`suites/common-components/<name>`) it stands
/// for. A component not listed is not mapped.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, specta::Type)]
pub struct ExportMap {
    #[serde(default)]
    pub areas: BTreeMap<String, AreaPlacement>,
    /// Cases placed apart from the rest of their area: case id to its own
    /// folder. A case not listed goes where its area does.
    #[serde(default)]
    pub cases: BTreeMap<i32, Placement>,
    #[serde(default)]
    pub accounts: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    pub components: BTreeMap<String, String>,
}

impl Placement {
    pub fn validate(&self) -> Result<(), String> {
        if self.path.trim().is_empty() {
            return Err("The path is empty.".into());
        }
        let folders: Vec<&str> = self.path.split('/').collect();
        if folders.len() < 2 {
            return Err(format!(
                "The path \"{}\" needs at least a country and a feature folder, such as sl/admin/performance/rating-methods.",
                self.path
            ));
        }
        for f in folders {
            if let Some(why) = crate::pw_repo::layout::name_problem(f) {
                return Err(format!("The path \"{}\" cannot be used: {why}.", self.path));
            }
        }
        Ok(())
    }

    /// The feature's folder path under `suites/`.
    pub fn seg(&self) -> &str {
        &self.path
    }

    /// The last folder: the feature's own name. Like `navigation_key`, this
    /// assumes a validated path (`validate`): an empty or odd one gives an
    /// empty or odd name.
    pub fn feature(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or("")
    }

    /// The key of this feature's `navigation.json` entry. Assumes a validated
    /// path, as `feature` does.
    pub fn navigation_key(&self) -> String {
        let folders: Vec<String> = self.path.split('/').map(str::to_string).collect();
        crate::pw_repo::layout::navigation_key(&folders)
    }

    /// A first guess the person confirms: the repo feature whose last folder
    /// is the area name in kebab case (the first by path order), if any.
    pub fn suggest(area_name: &str, features: &[Vec<String>]) -> Option<Placement> {
        let mut kebab = String::new();
        for c in area_name.chars() {
            if c.is_ascii_alphanumeric() {
                kebab.push(c.to_ascii_lowercase());
            } else if !kebab.is_empty() && !kebab.ends_with('-') {
                kebab.push('-');
            }
        }
        while kebab.ends_with('-') {
            kebab.pop();
        }
        if kebab.is_empty() {
            return None;
        }
        let mut found: Vec<&Vec<String>> = features.iter().filter(|f| f.last() == Some(&kebab)).collect();
        found.sort();
        found.first().map(|f| Placement { path: f.join("/") })
    }
}

/// Where an area (or Module) is placed: its own entry, else one spelled
/// the same but for case and outer spaces.
pub fn placed<'m>(map: &'m ExportMap, name: &str) -> Option<&'m AreaPlacement> {
    map.areas.get(name).or_else(|| map.areas.iter().find(|(k, _)| same_area_name(k, name)).map(|(_, v)| v))
}

/// Two area names are the same when they differ only in letter case (every
/// letter, not just ASCII) or outer spaces. The webview compares the same way.
pub fn same_area_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// When a save turns an area from one folder (`old`) into a group (`new`),
/// every case already filed in the clone under that folder is given that
/// folder as its own (`new.cases`), so it never becomes "needs a folder".
/// A case that already has its own folder is left alone, and so is one the
/// clone does not file under that folder (Excluded ones included). Returns
/// the pinned ids, sorted.
pub fn pin_on_grouping(old: &ExportMap, new: &mut ExportMap, presence: &crate::pw_repo::presence::Presence) -> Vec<i32> {
    let mut folders: Vec<Placement> = Vec::new();
    for (key, area) in &new.areas {
        if !matches!(area, AreaPlacement::Group(_)) {
            continue;
        }
        if let Some(AreaPlacement::Folder(p)) = placed(old, key) {
            if !folders.contains(p) {
                folders.push(p.clone());
            }
        }
    }
    let mut pinned: Vec<i32> = Vec::new();
    for p in folders {
        let want: Vec<&str> = p.path.split('/').collect();
        for (id, found) in &presence.cases {
            if new.cases.contains_key(id) {
                continue;
            }
            let here = found.sections.iter().any(|s| {
                crate::pw_repo::layout::test_case_file(s).is_some_and(|f| {
                    f.len() == want.len() && f.iter().zip(&want).all(|(a, b)| a.to_lowercase() == b.to_lowercase())
                })
            });
            if here {
                new.cases.insert(*id, p.clone());
                pinned.push(*id);
            }
        }
    }
    pinned.sort_unstable();
    pinned.dedup();
    pinned
}

/// Held across anything that reads then writes the export records as a
/// whole: Save map, a folder rename's placements, and a change of the export
/// environment (which moves them). Lock order: this, then the switch lock,
/// then the environments lock. Never taken by `save`/`save_at` themselves.
pub fn records_lock() -> &'static std::sync::Mutex<()> {
    static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
    &L
}

pub fn path(root: &Path, org: &str, project: &str) -> PathBuf {
    root.join("projects").join(format!("{}.pwexport.json", project_slug(org, project)))
}

pub fn load(root: &Path, org: &str, project: &str) -> Result<ExportMap, String> {
    load_at(&path(root, org, project))
}

/// Every project's export file under `root`, sorted: what a folder rename
/// reads to move the placements that name the folder.
pub fn files(root: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(root.join("projects"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(".pwexport.json")))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// The export file at `p`; none there is an empty map.
pub fn load_at(p: &Path) -> Result<ExportMap, String> {
    match std::fs::read_to_string(p) {
        Ok(s) => {
            let s = s.strip_prefix('\u{feff}').unwrap_or(&s);
            serde_json::from_str(s).map_err(|e| format!("could not read {}: {e}", p.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ExportMap::default()),
        Err(e) => Err(format!("could not read {}: {e}", p.display())),
    }
}

pub fn save(root: &Path, org: &str, project: &str, map: &ExportMap) -> Result<(), String> {
    save_at(root, &path(root, org, project), map)
}

/// Writes the export file at `p`, replacing it whole. `p` is one of the
/// records under `root` (the Playwright folder rename rewrites them), so it
/// is guarded like `save`: refused once `root` stopped being active.
pub fn save_at(root: &Path, p: &Path, map: &ExportMap) -> Result<(), String> {
    // Refused before the folder is made.
    crate::autorun::roots::guard(root).map(drop)?;
    let body = prepare(p, map)?;
    crate::autorun::roots::write_file(root, p, &body)
}

/// Makes the folder for `p` and serialises `map`.
fn prepare(p: &Path, map: &ExportMap) -> Result<String, String> {
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("failed to create {}: {e}", dir.display()))?;
    }
    serde_json::to_string_pretty(map).map_err(|e| e.to_string())
}
