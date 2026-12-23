use {
    super::*,
    crate::{drawing::*, metrics::width},
    std::collections::BTreeMap,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    pub id: String,
    pub branch: usize,
    pub parents: Vec<usize>,
    pub tags: Vec<String>,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GitGraph {
    pub commits: Vec<Commit>,
    pub branches: Vec<String>,
    pub direction: String,
    pub parallel: bool,
    pub show_labels: bool,
    pub show_branches: bool,
}

fn token<'a>(line: &Statement, text: &'a str) -> Result<(&'a str, &'a str), Error> {
    let text = text.trim_start();
    if let Some(quoted) = text.strip_prefix('"') {
        quoted
            .split_once('"')
            .ok_or_else(|| line.syntax("unclosed Git label"))
    } else if text.is_empty() {
        Err(line.syntax("missing Git argument"))
    } else {
        Ok(text.split_once(char::is_whitespace).unwrap_or((text, "")))
    }
}

pub(super) fn parse(lines: Vec<Statement>, header: &str, config: Config) -> Result<Diagram, Error> {
    let main = if config.main_branch.is_empty() {
        "main".into()
    } else {
        config.main_branch
    };
    let mut branches = BTreeMap::from([(main.clone(), 0usize)]);
    let mut heads = vec![None];
    let mut ordered = vec![(config.main_order.unwrap_or(0), 0, main)];
    let mut current = 0;
    let mut commits: Vec<Commit> = Vec::new();
    let mut by_id = BTreeMap::<String, usize>::new();
    for line in &lines {
        let (command, mut body) = line.parts();
        let invalid = |message| line.error(ErrorKind::Semantic, message);
        let mut parents: Vec<usize> = heads[current].into_iter().collect();
        match command {
            "checkout" | "switch" => {
                current = *branches
                    .get(unquote(body))
                    .ok_or_else(|| invalid("unknown branch"))?;
                continue;
            }
            "branch" => {
                let (name, rest) = token(line, body)?;
                if branches.contains_key(name) {
                    return Err(invalid("branch already exists"));
                }
                let order = if rest.trim().is_empty() {
                    0
                } else {
                    rest.trim()
                        .strip_prefix("order:")
                        .and_then(|value| value.trim().parse().ok())
                        .ok_or_else(|| line.syntax("invalid branch order"))?
                };
                heads.push(heads[current]);
                current = heads.len() - 1;
                branches.insert(name.into(), current);
                ordered.push((order, current, name.into()));
                continue;
            }
            "merge" => {
                let (name, rest) = token(line, body)?;
                let branch = *branches
                    .get(name)
                    .ok_or_else(|| invalid("unknown merge branch"))?;
                let target = heads[branch].ok_or_else(|| invalid("empty merge branch"))?;
                if heads[current].is_none()
                    || heads[current] == Some(target)
                    || commits[parents[0]].branch == branch
                {
                    return Err(invalid("invalid merge parents"));
                }
                parents.push(target);
                body = rest;
            }
            "commit" | "cherry-pick" => {}
            _ => return Err(line.syntax("unknown gitGraph command")),
        }
        let mut id = None;
        let mut target = None;
        let mut parent = None;
        let mut tags = Vec::new();
        let mut kind = if command == "merge" {
            "merge"
        } else {
            "normal"
        }
        .to_owned();
        while !body.trim().is_empty() {
            let (property, tail) = body
                .trim()
                .split_once(':')
                .ok_or_else(|| line.syntax("expected commit property"))?;
            let (value, rest) = token(line, tail)?;
            match property.trim() {
                "id" => id = Some(value),
                "tag" => tags.push(value.into()),
                "type" if matches!(value, "NORMAL" | "HIGHLIGHT" | "REVERSE") => {
                    kind = value.to_ascii_lowercase()
                }
                "parent" => parent = Some(value),
                "targetId" => target = Some(value),
                _ => return Err(line.syntax("unknown commit property")),
            }
            body = rest;
        }
        if command == "cherry-pick" {
            let source = *id
                .and_then(|id| by_id.get(id))
                .ok_or_else(|| invalid("unknown cherry-pick source"))?;
            let original = &commits[source];
            if parents.is_empty()
                || original.branch == current
                || original.parents.len() > 1 && parent.is_none()
                || parent.is_some_and(|id| {
                    !original
                        .parents
                        .iter()
                        .any(|&index| commits[index].id == id)
                })
            {
                return Err(invalid("invalid cherry-pick parent"));
            }
            parents.push(source);
            kind = "cherry-pick".into();
            id = target;
        }
        let index = commits.len();
        let id = id.map_or_else(|| format!("{index}-commit"), String::from);
        if command == "merge" && by_id.contains_key(&id) {
            return Err(invalid("duplicate merge id"));
        }
        by_id.insert(id.clone(), index);
        heads[current] = Some(index);
        commits.push(Commit {
            id,
            branch: current,
            parents,
            tags,
            kind,
        });
    }
    ordered.sort();
    let mut positions = vec![0; heads.len()];
    let branches = ordered
        .into_iter()
        .enumerate()
        .map(|(index, (_, branch, name))| {
            positions[branch] = index;
            name
        })
        .collect();
    for commit in &mut commits {
        commit.branch = positions[commit.branch]
    }
    Ok(Diagram::GitGraph(GitGraph {
        commits,
        branches,
        direction: header
            .trim_end_matches(':')
            .split_whitespace()
            .nth(1)
            .unwrap_or("LR")
            .into(),
        parallel: config.parallel,
        show_labels: !config.hide_commits,
        show_branches: !config.hide_branches,
    }))
}

impl GitGraph {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("gitGraph");
        let vertical = self.direction != "LR";
        let lane_label = if self.show_branches {
            self.branches
                .iter()
                .map(|name| width(name, 14.))
                .fold(0., f64::max)
                + 24.
        } else {
            0.
        };
        let label_span = self
            .commits
            .iter()
            .flat_map(|commit| {
                commit
                    .tags
                    .iter()
                    .chain(self.show_labels.then_some(&commit.id))
            })
            .map(|text| width(text, 12.))
            .fold(44., f64::max)
            .min(360.)
            + 20.;
        let step = if vertical { 64. } else { label_span };
        let spacing = if vertical {
            (label_span + 30.).max(lane_label)
        } else {
            80.
        };
        let mut columns: Vec<usize> = Vec::new();
        for (index, commit) in self.commits.iter().enumerate() {
            columns.push(if self.parallel {
                commit
                    .parents
                    .iter()
                    .map(|&parent| columns[parent] + 1)
                    .max()
                    .unwrap_or(0)
            } else {
                index
            });
        }
        let length = step * (*columns.iter().max().unwrap_or(&0) + 1) as f64;
        let position = |offset: f64, branch: usize| {
            let lane = spacing * (branch as f64 + 0.5);
            match self.direction.as_str() {
                "BT" => [lane, length - offset],
                "TB" => [lane, offset + 32.],
                _ => [lane_label + offset, lane],
            }
        };
        for (index, name) in self.branches.iter().enumerate() {
            let [x, y] = position(0., index);
            drawing.line("pele-branch", [[x, y], position(length, index)], BORDER);
            if self.show_branches {
                drawing.text(
                    "pele-branch-label",
                    if vertical { x } else { lane_label / 2. },
                    if vertical {
                        if self.direction == "BT" {
                            y + 22.
                        } else {
                            y - 12.
                        }
                    } else {
                        y + 5.
                    },
                    name,
                    14.,
                    series(index),
                );
            }
        }
        let center = |index: usize| {
            position(
                step * (columns[index] as f64 + 0.5),
                self.commits[index].branch,
            )
        };
        for (index, commit) in self.commits.iter().enumerate() {
            let [x, y] = center(index);
            for &parent in &commit.parents {
                let [left, top] = center(parent);
                let mut points = vec![[left, top]];
                if vertical {
                    cubic(
                        &mut points,
                        [left, (top + y) / 2.],
                        [x, (top + y) / 2.],
                        [x, y],
                    )
                } else {
                    cubic(
                        &mut points,
                        [(left + x) / 2., top],
                        [(left + x) / 2., y],
                        [x, y],
                    )
                }
                drawing.line("pele-edge", points, series(commit.branch));
            }
        }
        for (index, commit) in self.commits.iter().enumerate() {
            let [x, y] = center(index);
            let ink = series(commit.branch);
            let element = drawing.add(
                &format!("pele-commit pele-{}", commit.kind),
                x,
                y,
                Geometry::Circle { radius: 7. },
                Some(ink),
                Some(BG),
            );
            element.id = commit.id.clone();
            match commit.kind.as_str() {
                "reverse" => {
                    for sign in [-1., 1.] {
                        drawing.line(
                            "pele-reverse",
                            [[x - 4., y - 4. * sign], [x + 4., y + 4. * sign]],
                            BG,
                        )
                    }
                }
                "highlight" => {
                    drawing.add(
                        "pele-highlight",
                        x,
                        y,
                        Geometry::Circle { radius: 10. },
                        None,
                        Some(ink),
                    );
                }
                _ if commit.parents.len() > 1 => {
                    drawing.add(
                        "pele-merge",
                        x,
                        y,
                        Geometry::Circle { radius: 3. },
                        Some(BG),
                        None,
                    );
                }
                _ => {}
            }
            if self.show_labels {
                drawing.text("pele-commit-label", x, y + 22., &commit.id, 12., FG);
            }
            if !commit.tags.is_empty() {
                drawing.text("pele-tag", x, y - 14., commit.tags.join(", "), 12., ink);
            }
        }
        let breadth = spacing * self.branches.len() as f64;
        if vertical {
            drawing.bounds(breadth, length + 32.)
        } else {
            drawing.bounds(lane_label + length, breadth)
        }
        drawing
    }
}
