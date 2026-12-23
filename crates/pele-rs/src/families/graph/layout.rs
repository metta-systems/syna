use {super::*, std::collections::BTreeSet};

// Rank siblings using edges lifted to their nearest common container.
// Break a cycle at its lowest remaining indegree without reversing the
// stored edge. The router still needs the original ports and arrowheads.
fn ranks(count: usize, links: &[(usize, usize, usize)]) -> Vec<Vec<usize>> {
    let mut incoming = vec![Vec::new(); count];
    let mut outgoing = vec![Vec::new(); count];
    for &(source, target, length) in links {
        outgoing[source].push((target, length));
        incoming[target].push(source);
    }
    let mut degree: Vec<_> = incoming.iter().map(Vec::len).collect();
    let mut queue: BTreeSet<_> = degree
        .iter()
        .copied()
        .enumerate()
        .map(|(index, degree)| (degree, index))
        .collect();
    let mut rank = vec![0; count];
    while let Some((_, index)) = queue.pop_first() {
        for &(target, length) in &outgoing[index] {
            if queue.remove(&(degree[target], target)) {
                rank[target] = rank[target].max(rank[index] + length);
                degree[target] -= 1;
                queue.insert((degree[target], target));
            }
        }
    }
    let mut layers = vec![Vec::new(); rank.iter().max().copied().unwrap_or(0) + 1];
    let mut order = vec![0; count];
    for (index, &layer) in rank.iter().enumerate() {
        order[index] = layers[layer].len();
        layers[layer].push(index);
    }
    // Alternate predecessor and successor barycenters to reduce crossings.
    for pass in 0..6 {
        let forward = pass % 2 == 0;
        for offset in 0..layers.len() {
            let row = if forward {
                offset
            } else {
                layers.len() - 1 - offset
            };
            let layer = &mut layers[row];
            layer.sort_by_cached_key(|&index| {
                let mut sum = 0_usize;
                let mut count = 0;
                let mut add = |other: usize| {
                    sum += order[other];
                    count += 1;
                };
                if forward {
                    for &other in &incoming[index] {
                        add(other);
                    }
                } else {
                    for &(other, _) in &outgoing[index] {
                        add(other);
                    }
                }
                (sum * 1024)
                    .checked_div(count)
                    .unwrap_or(order[index] * 1024)
            });
            for (position, &index) in layer.iter().enumerate() {
                order[index] = position;
            }
        }
    }
    layers
}

fn oriented(horizontal: bool, main: f64, cross: f64) -> Point {
    if horizontal {
        [main, cross]
    } else {
        [cross, main]
    }
}

fn arrange(
    graph: &LayeredGraph,
    frames: &mut [FrameBox],
    items: &[usize],
    axis: &str,
    lanes: &[usize],
    links: &[(usize, usize, usize)],
) -> FrameBox {
    let horizontal = matches!(axis, "LR" | "RL");
    let reversed = matches!(axis, "BT" | "RL");
    let layers = ranks(items.len(), links);
    let mut band = vec![0; items.len()];
    let mut sizes = vec![0_f64; lanes.len().max(1)];
    let mut heading = 0_f64;
    let mut padding = 24.;
    if !lanes.is_empty() {
        for (index, &lane) in lanes.iter().enumerate() {
            let frame = frames[lane];
            heading = heading.max(if horizontal {
                frame.width
            } else {
                frame.height
            });
            sizes[index] = if horizontal {
                frame.height
            } else {
                frame.width
            };
        }
        for (slot, &item) in items.iter().enumerate() {
            if let Some(parent) = graph.nodes[item].parent {
                band[slot] = lanes.iter().position(|&lane| lane == parent).unwrap_or(0);
            }
        }
        padding = 32.;
    }
    let mut main = padding;
    let mut used = vec![0_f64; sizes.len()];
    let mut touched = Vec::new();
    for layer in &layers {
        let mut extent = 0_f64;
        for &slot in layer {
            let frame = frames[items[slot]];
            extent = extent.max(if horizontal {
                frame.width
            } else {
                frame.height
            });
            let lane = band[slot];
            if used[lane] == 0. {
                touched.push(lane);
            } else {
                used[lane] += 40.;
            }
            used[lane] += if horizontal {
                frame.height
            } else {
                frame.width
            };
            sizes[lane] = sizes[lane].max(used[lane]);
        }
        let mut offsets = BTreeMap::new();
        for &slot in layer {
            let lane = band[slot];
            let frame = &mut frames[items[slot]];
            let offset = offsets.entry(lane).or_insert(-used[lane] / 2.);
            let [length, breadth] = oriented(horizontal, frame.width, frame.height);
            [frame.left, frame.top] = oriented(horizontal, main + (extent - length) / 2., *offset);
            *offset += breadth + 40.;
        }
        for lane in touched.drain(..) {
            used[lane] = 0.;
        }
        main += extent + if horizontal { 154. } else { 96. };
    }
    main += padding - if horizontal { 154. } else { 96. };
    let mut cross = 0.;
    let mut centers = Vec::new();
    for (index, size) in sizes.iter().enumerate() {
        let breadth = size + padding * 2.;
        centers.push(cross + breadth / 2.);
        if let Some(&lane) = lanes.get(index) {
            let frame = &mut frames[lane];
            [frame.left, frame.top] = oriented(horizontal, 0., cross);
            [frame.width, frame.height] = oriented(horizontal, main + heading, breadth);
        }
        cross += breadth;
    }
    for (slot, &item) in items.iter().enumerate() {
        let frame = &mut frames[item];
        let [mut start, offset] = oriented(horizontal, frame.left, frame.top);
        if reversed {
            start = main
                - start
                - if horizontal {
                    frame.width
                } else {
                    frame.height
                };
        }
        [frame.left, frame.top] =
            oriented(horizontal, start + heading, offset + centers[band[slot]]);
    }
    let [width, height] = oriented(horizontal, main + heading, cross);
    FrameBox {
        width,
        height,
        ..Default::default()
    }
}

impl LayeredGraph {
    pub(super) fn layout(&self, frames: &mut [FrameBox], swimlane: bool) -> FrameBox {
        let root = self.nodes.len();
        let mut children = vec![Vec::new(); root + 1];
        let mut paths = Vec::new();
        let mut slots = vec![0; root];
        for (index, node) in self.nodes.iter().enumerate() {
            let parent = node.parent.unwrap_or(root);
            slots[index] = children[parent].len();
            children[parent].push(index);
            let mut path = vec![index];
            while let Some(parent) = self.nodes[*path.last().unwrap()].parent {
                path.push(parent);
            }
            path.reverse();
            paths.push(path);
        }
        let mut links = vec![Vec::new(); root + 1];
        let mut inherits = vec![false; root + 1];
        for edge in &self.edges {
            let source = &paths[edge.source];
            let target = &paths[edge.target];
            let common = source
                .iter()
                .zip(target)
                .take_while(|(left, right)| left == right)
                .count();
            if let (Some(&from), Some(&to)) = (source.get(common), target.get(common)) {
                let parent = self.nodes[from].parent.unwrap_or(root);
                links[parent].push((slots[from], slots[to], edge.length));
                for path in [source, target] {
                    for &ancestor in &path[common..path.len() - 1] {
                        inherits[ancestor] = true;
                    }
                }
            }
        }
        let mut groups: Vec<_> = (0..root)
            .filter(|&index| self.nodes[index].shape == "group")
            .collect();
        groups.sort_by_key(|&index| paths[index].len());
        let mut axes = vec![self.direction.as_str(); root + 1];
        for &group in &groups {
            let inherited = axes[self.nodes[group].parent.unwrap_or(root)];
            axes[group] = if inherits[group] || swimlane {
                inherited
            } else {
                self.nodes[group].direction.as_deref().unwrap_or(inherited)
            };
        }
        let lanes: Vec<_> = children[root]
            .iter()
            .copied()
            .filter(|&index| swimlane && self.nodes[index].shape == "group")
            .collect();
        for &group in groups.iter().rev() {
            if lanes.contains(&group) || self.nodes[group].collapsed() {
                continue;
            }
            let heading = frames[group];
            let content = arrange(
                self,
                frames,
                &children[group],
                axes[group],
                &[],
                &links[group],
            );
            for &child in &children[group] {
                frames[child].top += heading.height;
            }
            frames[group].width = content.width.max(heading.width);
            frames[group].height = content.height + heading.height;
        }
        let size = if lanes.is_empty() {
            arrange(self, frames, &children[root], axes[root], &[], &links[root])
        } else {
            let items: Vec<_> = lanes
                .iter()
                .flat_map(|&lane| children[lane].iter().copied())
                .collect();
            for (slot, &index) in items.iter().enumerate() {
                slots[index] = slot;
            }
            let mut lane_links = Vec::new();
            for edge in &self.edges {
                if let (Some(&from), Some(&to)) =
                    (paths[edge.source].get(1), paths[edge.target].get(1))
                    && from != to
                {
                    lane_links.push((slots[from], slots[to], edge.length));
                }
            }
            arrange(self, frames, &items, axes[root], &lanes, &lane_links)
        };
        for group in groups {
            if !lanes.contains(&group) {
                for &child in &children[group] {
                    frames[child].left += frames[group].left;
                    frames[child].top += frames[group].top;
                }
            }
        }
        size
    }
}
