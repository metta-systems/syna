//! Candidate validation and identity matching are separate from live mutation.
use super::*;
use std::collections::BTreeSet;
use syna_reload::Policy;

#[derive(Default, Debug)]
pub struct ReloadReport {
    pub retained: usize,
    pub moved: Vec<String>,
    pub recreated: Vec<String>,
    pub protected: Vec<String>,
}

#[derive(Default)]
struct Matches<'a> {
    unique: BTreeMap<Key, Option<&'a Mounted>>,
    counts: BTreeMap<Key, usize>,
    kept: BTreeSet<Entity>,
    moves: BTreeSet<Entity>,
}
impl<'a> Matches<'a> {
    fn index(&mut self, old: &'a Mounted) {
        if matches!(old.key, Key::Named(_)) {
            self.unique
                .entry(old.key.clone())
                .and_modify(|entry| *entry = None)
                .or_insert(Some(old));
        }
        for child in &old.children {
            self.index(child);
        }
    }
    fn count(&mut self, plan: &Plan) {
        *self.counts.entry(plan.key.clone()).or_default() += 1;
        for child in plan.children.iter() {
            self.count(child);
        }
    }
    fn pair(&mut self, plan: &Plan, local: Option<&'a Mounted>) {
        let candidate = local
            .or_else(|| {
                if self.counts[&plan.key] != 1 {
                    return None;
                }
                self.unique.get(&plan.key).copied().flatten()
            })
            .filter(|old| old.compatible(plan));
        if let Some(old) = candidate {
            self.kept.insert(old.root);
            if local.is_none() {
                self.moves.insert(old.root);
            }
        }
        for child in plan.children.iter() {
            let sibling = candidate
                .and_then(|parent| parent.children.iter().find(|old| old.key == child.key));
            self.pair(child, sibling);
        }
    }
    fn describe(&self, old: &Mounted, world: &World, report: &mut ReloadReport) {
        let name = match &old.key {
            Key::Named(key) => key.clone(),
            Key::Slot(index) => format!("{}[{index}]", old.name),
        };
        if self.kept.contains(&old.root) {
            report.retained += 1;
            if self.moves.contains(&old.root) {
                report.moved.push(name);
            }
        } else {
            match world.get::<Policy>(old.root).copied().unwrap_or_default() {
                Policy::Recreate => {}
                Policy::Preserve => report.recreated.push(name),
                Policy::Protect => report.protected.push(name),
            }
        }
        for child in &old.children {
            self.describe(child, world, report);
        }
    }
}

// Detach descendants first so a replaced ancestor cannot despawn a retained editor.
fn detach(
    ui: &mut Ui,
    node: &mut Mounted,
    moves: &BTreeSet<Entity>,
    pool: &mut BTreeMap<Key, Mounted>,
) {
    let mut retained = Vec::new();
    for mut child in node.children.drain(..) {
        detach(ui, &mut child, moves, pool);
        if moves.contains(&child.root) {
            ui.world.detach(child.root).unwrap();
            pool.insert(child.key.clone(), child);
        } else {
            retained.push(child);
        }
    }
    node.children = retained;
}
impl<C> Screen<C> {
    /// Reload a mounted screen. A protected report leaves it untouched unless
    /// the caller explicitly accepts the current candidate's destructive changes.
    pub fn reload(
        &mut self,
        ui: &mut Ui,
        document: &Document,
        model: &Model,
        accept_reset: bool,
    ) -> Result<ReloadReport, Diagnostic> {
        let mut candidate = reactive::Program::prepare(&self.registry, ui, document, model)?;
        let prepared = (|| {
            let old = self
                .root
                .as_ref()
                .ok_or_else(|| candidate.error("mount the screen before reloading".into()))?;
            if !ui.world.contains(old.root) || !ui.world.contains(self.parent.0) {
                return Err(candidate.error("removed screen".into()));
            }
            self.registry.compile(ui, document, &candidate, false)?;
            let mut ports = reactive::Ports::new();
            old.sources(&self.registry, &mut ports)
                .map_err(|message| candidate.error(message))?;
            candidate.connect(&self.registry, ui, ports.clone());
            candidate.refresh(ui)?;
            let plan = self.registry.compile(
                ui,
                candidate.document.as_ref().unwrap(),
                &candidate,
                true,
            )?;
            let mut matches = Matches::default();
            for child in &old.children {
                matches.index(child);
            }
            matches.count(&plan);
            matches.pair(&plan, Some(old));
            // Output closures capture component state. Only reuse those whose
            // exact owner survives the swap.
            fn outputs<C>(plan: &Plan, registry: &Registry<C>) -> usize {
                registry.components[&plan.name].descriptor.outputs.len()
                    + plan
                        .children
                        .iter()
                        .map(|child| outputs(child, registry))
                        .sum::<usize>()
            }
            if outputs(&plan, &self.registry) != ports.len()
                || ports
                    .values()
                    .any(|port| !matches.kept.contains(&port.owner))
            {
                return Err(candidate
                    .error("Changing component output providers requires a restart".into()));
            }
            let mut report = ReloadReport::default();
            matches.describe(old, &ui.world, &mut report);
            Ok((plan, matches.moves, report))
        })();
        let (plan, moves, report) = match prepared {
            Ok(result) => result,
            Err(error) => {
                candidate.dispose(ui);
                return Err(error);
            }
        };
        if !accept_reset && !report.protected.is_empty() {
            candidate.dispose(ui);
            return Ok(report);
        }
        let mut pool = BTreeMap::new();
        if !moves.is_empty() {
            detach(ui, self.root.as_mut().unwrap(), &moves, &mut pool);
        }
        self.dismiss(ui);
        self.program.dispose(ui);
        candidate.stats.mounted_rows = plan.mounted_rows;
        candidate.plan = Some(plan.clone());
        candidate.changed.clear();
        self.root = Some(self.registry.apply(
            ui,
            self.parent,
            plan,
            self.root.take(),
            &mut candidate.stats,
            &mut pool,
        ));
        debug_assert!(pool.is_empty());
        self.program = candidate;
        Ok(report)
    }
}
