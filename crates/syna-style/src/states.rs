use super::*;

/// A snapshot of one independent predicate and the rules it controls.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedState {
    pub name: Arc<str>,
    pub active: bool,
    pub rules: Vec<(Selector, Declarations)>,
}

/// Use "*" for any source or destination, including the ordinary style.
#[derive(Clone, Debug, PartialEq)]
pub struct StateTransition {
    pub from: Arc<str>,
    pub to: Arc<str>,
    pub background: Option<Timing>,
    pub offset: Option<Timing>,
    pub opacity: Option<Timing>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Group {
    states: Vec<NamedState>,
    transitions: Vec<StateTransition>,
}

impl Sheet {
    /// Append a scope. Names and directional endpoints are local to this group.
    pub fn with_states(
        mut self,
        mut states: Vec<NamedState>,
        transitions: Vec<StateTransition>,
    ) -> Result<Self, &'static str> {
        if states.is_empty() {
            return Err("transition requires a state in this scope");
        }
        for state in &mut states {
            if state.name.trim().is_empty() || &*state.name == "*" {
                return Err("expected a nonempty state name other than *");
            }
            if state.rules.is_empty() || state.rules.iter().any(|(_, values)| !values.valid()) {
                return Err("state requires valid style rules");
            }
            state
                .rules
                .sort_by_key(|(selector, _)| selector.specificity());
        }
        for (index, state) in states.iter().enumerate() {
            if states[..index].iter().any(|other| other.name == state.name) {
                return Err("duplicate state name");
            }
        }
        for (index, transition) in transitions.iter().enumerate() {
            for endpoint in [&transition.from, &transition.to] {
                if &**endpoint != "*" && !states.iter().any(|state| state.name == *endpoint) {
                    return Err("unknown transition endpoint");
                }
            }
            if transition.from == transition.to && &*transition.from != "*" {
                return Err("transition endpoints must differ");
            }
            if transition.background.is_none()
                && transition.offset.is_none()
                && transition.opacity.is_none()
            {
                return Err("transition requires at least one animation");
            }
            if transitions[..index]
                .iter()
                .any(|other| other.from == transition.from && other.to == transition.to)
            {
                return Err("duplicate transition pair");
            }
        }
        let mut groups = self.groups.to_vec();
        groups.push(Group {
            states,
            transitions,
        });
        self.groups = groups.into();
        Ok(self)
    }
}

impl Group {
    pub(super) fn apply(
        &self,
        previous: Option<&Self>,
        name: &str,
        classes: &str,
        interaction: State,
        result: &mut Declarations,
    ) {
        let mut source = [None; 3];
        let mut destination = [None; 3];
        for named in &self.states {
            let was_active = previous
                .and_then(|group| group.states.iter().find(|old| old.name == named.name))
                .map_or(named.active, |old| old.active);
            for (selector, values) in &named.rules {
                if !selector.matches(name, classes, interaction) {
                    continue;
                }
                // Keep a renderer group alive on both sides of an opacity change.
                if values.opacity.is_some() && result.opacity.is_none() {
                    result.opacity = Some(1.);
                }
                if named.active {
                    result.overlay(*values);
                }
                for (index, present) in [
                    values.background.is_some(),
                    values.translate_y.is_some(),
                    values.opacity.is_some(),
                ]
                .into_iter()
                .enumerate()
                {
                    if !present {
                        continue;
                    }
                    if was_active {
                        source[index] = Some(named.name.as_ref());
                    }
                    if named.active {
                        destination[index] = Some(named.name.as_ref());
                    }
                }
            }
        }
        for (index, timing) in [
            &mut result.animate_background,
            &mut result.animate_offset,
            &mut result.animate_opacity,
        ]
        .into_iter()
        .enumerate()
        {
            let (from, to) = (source[index], destination[index]);
            if from == to {
                continue;
            }
            let mut best = None;
            for rule in &self.transitions {
                let matches = |endpoint: &str, actual: Option<&str>| {
                    endpoint == "*" || Some(endpoint) == actual
                };
                let specificity = usize::from(&*rule.from != "*") + usize::from(&*rule.to != "*");
                if matches(&rule.from, from)
                    && matches(&rule.to, to)
                    && best.is_none_or(|score| specificity >= score)
                    && let Some(value) = [rule.background, rule.offset, rule.opacity][index]
                {
                    *timing = Some(value);
                    best = Some(specificity);
                }
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct History(pub [Option<Arc<[Group]>>; 2]);

impl Component for History {}

impl Style {
    /// Call once after resolving all properties of a styled control for this update.
    pub fn commit_states(world: &mut World, entity: Entity) {
        let sheets = [Self::SHEET, Self::SCOPE].map(|property| world.resolve(entity, property));
        if sheets
            .iter()
            .flatten()
            .all(|sheet| sheet.value.groups.is_empty())
        {
            if world.get::<History>(entity).is_some() {
                world.remove::<History>(entity);
            }
            return;
        }
        let current = History(sheets.map(|sheet| sheet.map(|sheet| sheet.value.groups)));
        if world.get::<History>(entity) != Some(&current) {
            world.insert(entity, current).unwrap();
        }
    }
}
