//! UE 4.27 export bundles (SPEC §8.10). Packages wait for *numbered* bundles of the packages they
//! import, so a package that takes the place of a game package has to finish the same exports by the
//! same bundle, and packages that import each other in a circle must agree on one order. This module
//! collects what the game expects and lets `retoc::ue4_load_order` arrange the converted packages;
//! it also checks raw Zen files against it.

use crate::dlog;
use crate::pack::{Game, HeaderCache};
use iostore::{ChunkId, ChunkKind, Container, TocVersion};
use retoc::container_header::EIoContainerHeaderVersion;
use retoc::ue4_load_order::{bundle_steps, solve, FixedPackage, PackageLoadGraph, PlannedPackage, RequiredLayout, StepDependency};
use retoc::zen::FZenPackageHeader;
use retoc::zen_asset_conversion::LegacyExportBundles;
use retoc::{EIoStoreTocVersion, FPackageId};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Whether this container-header version numbers the bundles to wait for (UE 4.27). UE 5.0+ packages
/// name the import; the loader finds its bundle in the imported package itself.
pub fn numbered(header: EIoContainerHeaderVersion) -> bool {
    header <= EIoContainerHeaderVersion::Initial
}

/// The container a package is loaded from wins by UE's pak order: `_P` over the rest, `_2_P` over `_P`.
fn mount_priority(utoc: &Path) -> (u32, String) {
    let stem = utoc.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    let patch = stem.strip_suffix("_p").map_or(0, |s| s.rsplit_once('_').and_then(|x| x.1.parse::<u32>().ok()).map_or(1, |n| n.saturating_add(2)));
    (patch, stem)
}

/// The game's 4.27 packages, read as needed.
pub struct Ue4Game<'a> {
    game: &'a Game,
    toc: TocVersion,
    toc_enum: EIoStoreTocVersion,
    hv: EIoContainerHeaderVersion,
    open: HashMap<PathBuf, Option<Container>>,
    /// Versions of a package, the one the game loads last.
    versions: HashMap<FPackageId, Rc<Vec<FZenPackageHeader>>>,
    exports: HashMap<FPackageId, Option<LegacyExportBundles>>,
    /// Imported packages (all versions) and the reverse.
    imports: HashMap<FPackageId, HashSet<FPackageId>>,
    importers: HashMap<FPackageId, HashSet<FPackageId>>,
    headers: HeaderCache,
}

/// The header of a package without its export data (which can be large).
fn read_package_header(c: &Container, index: u32) -> Option<Vec<u8>> {
    let mut r = c.open_chunk(index).ok()?;
    let mut data: Vec<u8> = Vec::new();
    loop {
        if data.len() >= 60 {
            // FPackageSummary (4.27): GraphDataOffset, GraphDataSize
            let int = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
            if data.len() >= int(52).saturating_add(int(56)) {
                return Some(data);
            }
        }
        match r.next_piece().ok()? {
            Some(p) => data.extend_from_slice(p),
            None => return Some(data),
        }
    }
}

impl<'a> Ue4Game<'a> {
    pub fn new(game: &'a Game, toc: TocVersion, toc_enum: EIoStoreTocVersion, hv: EIoContainerHeaderVersion) -> Self {
        let mut headers = HeaderCache::default();
        let mut imports: HashMap<FPackageId, HashSet<FPackageId>> = HashMap::new();
        let mut importers: HashMap<FPackageId, HashSet<FPackageId>> = HashMap::new();
        for c in game.containers.iter().filter(|c| !c.is_global) {
            let Ok(Some(h)) = headers.get(&c.utoc) else { continue };
            for id in h.package_ids() {
                for i in h.get_store_entry(id).into_iter().flat_map(|e| e.imported_packages) {
                    imports.entry(id).or_default().insert(i);
                    importers.entry(i).or_default().insert(id);
                }
            }
        }
        Ue4Game { game, toc, toc_enum, hv, open: HashMap::new(), versions: HashMap::new(), exports: HashMap::new(), imports, importers, headers }
    }

    pub fn versions(&mut self, package: FPackageId) -> Rc<Vec<FZenPackageHeader>> {
        if let Some(v) = self.versions.get(&package) {
            return v.clone();
        }
        let mut files = ChunkId::create(package.0, 0, ChunkKind::ExportBundleData, self.toc).and_then(|c| self.game.by_id.get(&c)).cloned().unwrap_or_default();
        files.sort_by_cached_key(|f| mount_priority(&f.utoc));
        let mut out = Vec::new();
        for f in files {
            let entry = self.headers.get(&f.utoc).ok().flatten().and_then(|h| h.get_store_entry(package));
            let container = self.open.entry(f.utoc.clone()).or_insert_with(|| crate::pack::open_quiet(&f.utoc).ok());
            let data = container.as_ref().and_then(|c| read_package_header(c, f.index));
            match data.map(|d| crate::validate::read_header(&mut std::io::Cursor::new(d), entry, self.toc_enum, self.hv)) {
                Some(Ok(h)) => out.push(h),
                other => dlog!("  bundles: {} in {} can't be read ({})", f.full.as_deref().unwrap_or("?"), f.utoc.display(), other.and_then(|x| x.err()).unwrap_or_default()),
            }
        }
        let out = Rc::new(out);
        self.versions.insert(package, out.clone());
        out
    }

    fn resolve(&mut self, package: FPackageId, import: retoc::script_objects::FPackageObjectIndex, command: retoc::zen::EExportCommandType, name: Option<&str>) -> Option<i32> {
        if !self.exports.contains_key(&package) {
            let e = self.versions(package).last().map(LegacyExportBundles::from_header);
            self.exports.insert(package, e);
        }
        self.exports[&package].as_ref()?.resolve(import, command, name)
    }

    pub fn importers(&self, package: FPackageId) -> impl Iterator<Item = FPackageId> + '_ {
        self.importers.get(&package).into_iter().flatten().copied()
    }

    /// What the game's packages (other than those in `replaced`) expect of `package`'s bundles;
    /// `None` when the game doesn't have it.
    pub fn required(&mut self, package: FPackageId, replaced: &HashSet<FPackageId>) -> Option<RequiredLayout> {
        let versions = self.versions(package);
        let first = versions.first()?;
        let shape = bundle_steps(first);
        if versions.iter().all(|v| bundle_steps(v) == shape) {
            return Some(RequiredLayout::from_header(first));
        }
        // versions with different bundles (a patch, a mod): fit everything that is really waited for
        let importers: Vec<FPackageId> = self.importers(package).filter(|p| !replaced.contains(p)).collect();
        let mut referenced = BTreeSet::new();
        for i in importers {
            for h in self.versions(i).iter() {
                let arcs = h.external_package_dependencies.iter().filter(|d| d.from_package_id == package).flat_map(|d| &d.legacy_dependency_arcs);
                referenced.extend(arcs.filter_map(|a| u32::try_from(a.from_export_bundle_index).ok()));
            }
        }
        dlog!("  bundles: {} has {} versions with different bundles; waited for: {referenced:?}", first.source_package_name(), versions.len());
        Some(RequiredLayout::from_versions(&versions.iter().collect::<Vec<_>>(), &referenced))
    }

    /// Everything reachable from `start` (without the start itself, unless it's in a circle).
    fn reach(start: &HashSet<FPackageId>, edges: &HashMap<FPackageId, HashSet<FPackageId>>) -> HashSet<FPackageId> {
        let mut seen = HashSet::new();
        let mut stack: Vec<FPackageId> = start.iter().copied().collect();
        while let Some(p) = stack.pop() {
            for n in edges.get(&p).into_iter().flatten() {
                if seen.insert(*n) {
                    stack.push(*n);
                }
            }
        }
        seen
    }

    fn name(&mut self, package: FPackageId) -> String {
        self.versions(package).last().map(|h| h.source_package_name()).unwrap_or_else(|| format!("{:016x}", package.0))
    }
}

/// The plan for one converted package.
pub struct Planned {
    pub plan: PlannedPackage,
    /// Imports whose bundle isn't known (their package is neither in the game nor in the copy).
    pub unresolved: Vec<String>,
    /// Packages that wait for each other, this one among them; empty = none.
    pub circle: Vec<String>,
}

/// Arranges the converted packages (parallel to `graphs`; `names`: for messages) for the game.
pub fn plan(graphs: &[PackageLoadGraph], names: &[String], game: &mut Ue4Game) -> Result<Vec<Planned>, String> {
    let started = std::time::Instant::now();
    let own: HashSet<FPackageId> = graphs.iter().map(|g| g.package_id).collect();
    let mut required = HashMap::new();
    for id in &own {
        if let Some(r) = game.required(*id, &own) {
            required.insert(*id, r);
        }
    }
    // game packages that wait for converted ones and are waited for by them
    let waited: HashSet<FPackageId> = graphs.iter().flat_map(|g| g.dependencies.iter().flatten()).filter_map(|d| if let StepDependency::External { package, .. } = d { Some(*package) } else { None }).filter(|p| !own.contains(p)).collect();
    let mut below = Ue4Game::reach(&waited, &game.imports);
    below.extend(&waited);
    let above = Ue4Game::reach(&own, &game.importers);
    let mut between: Vec<FPackageId> = below.intersection(&above).copied().filter(|p| !own.contains(p)).collect();
    between.sort_by_key(|p| p.0);
    let fixed: Vec<FixedPackage> = between.iter().filter_map(|p| Some(FixedPackage::from_header(*p, game.versions(*p).last()?))).collect();
    let solution = solve(graphs, &required, &fixed).map_err(|e| format!("{e:#}"))?;
    let circle: HashSet<FPackageId> = solution.cycle.iter().copied().collect();
    let mut circle_names: Vec<String> = Vec::new();
    for id in &solution.cycle {
        circle_names.push(match graphs.iter().position(|g| g.package_id == *id) {
            Some(i) => names[i].clone(),
            None => game.name(*id),
        });
    }
    let plans = solution.plans(graphs, |package, import, command, name| game.resolve(package, import, command, name));
    dlog!("  bundles: {} packages ({} in the game), {} game packages in a circle with them, {} waiting for each other, {} ms", graphs.len(), required.len(), fixed.len(), circle.len(), started.elapsed().as_millis());
    Ok(plans
        .into_iter()
        .zip(graphs)
        .map(|((plan, unresolved), g)| Planned { plan, unresolved, circle: if circle.contains(&g.package_id) { circle_names.clone() } else { Vec::new() } })
        .collect())
}

/// A raw or converted package that takes the place of `package`: exports it finishes later than the
/// game's importers wait for, and whether it has fewer bundles than they count on.
pub fn check(game: &mut Ue4Game, package: FPackageId, new: &FZenPackageHeader, replaced: &HashSet<FPackageId>) -> Option<(Vec<String>, bool)> {
    if !game.importers(package).any(|p| !replaced.contains(&p)) {
        return None;
    }
    let (late, fewer) = game.required(package, replaced)?.violations(new);
    let mut names: Vec<String> = late.into_iter().map(|x| x.0).collect();
    names.sort();
    names.dedup();
    (!names.is_empty() || fewer).then_some((names, fewer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_win() {
        let p = |s: &str| mount_priority(Path::new(s));
        assert!(p("x/pakchunk0-Win.utoc") < p("x/A_P.utoc"));
        assert!(p("x/z_P.utoc") < p("x/a_0_P.utoc"));
        assert!(p("x/a_1_P.utoc") < p("x/a_10_P.utoc"));
    }
}
