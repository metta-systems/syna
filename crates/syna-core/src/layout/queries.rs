//! Cross-axis intrinsic requests have their own bounded cache. Speculative
//! text shaping must not replace the paragraph selected for presentation.
use {super::*, crate::IntrinsicQuery, alloc::vec::Vec};

#[derive(Default, Debug, Clone, Copy)]
pub struct QueryStats {
    pub misses: usize,
    pub hits: usize,
}

#[derive(Default)]
pub(super) struct Queries {
    pub(super) cache: HashMap<Entity, Vec<(IntrinsicQuery, Measurement)>>,
    stats: QueryStats,
}

impl Layout {
    /// Query a live subtree after committing its layout changes with update().
    pub fn intrinsic_extent(
        &mut self,
        world: &World,
        entity: Entity,
        request: IntrinsicQuery,
    ) -> Option<f32> {
        if !world.contains(entity) {
            return None;
        }
        let metric = self.state.query(
            world,
            entity,
            ChildQuery::Intrinsic(request),
            &mut FrameStats::default(),
        );
        Some(request.extent(metric.size))
    }

    pub fn query_stats(&self) -> QueryStats {
        self.state.queries.stats
    }
}

impl State {
    pub(super) fn query(
        &mut self,
        world: &World,
        entity: Entity,
        query: ChildQuery,
        stats: &mut FrameStats,
    ) -> Measurement {
        let request = match query {
            ChildQuery::Measure(bounds) => return self.preferred(world, entity, bounds, stats),
            ChildQuery::Intrinsic(request) => request,
        };
        let bounds = request.constraints();
        if let Some((_, metric)) = self
            .queries
            .cache
            .get(&entity)
            .and_then(|entries| entries.iter().find(|(key, _)| *key == request))
        {
            self.queries.stats.hits += 1;
            return *metric;
        }
        self.queries.stats.misses += 1;
        let metric = if let Some(viewport) = self.nodes.get(&entity).and_then(|node| node.viewport)
        {
            Measurement {
                size: viewport.size,
                baseline: None,
            }
        } else if let Some(container) = world.resolve(entity, LayoutStyle::CONTAINER) {
            let children = world
                .children(entity)
                .filter(|&child| world.resolve(child, LayoutStyle::OVERLAY).is_none())
                .collect::<Vec<_>>();
            container
                .value
                .0
                .intrinsic_measure(world, &children, request, &mut |index, child| {
                    self.query(world, children[index], child, stats)
                })
        } else if let Some(text) = world.resolve(entity, Label::TEXT) {
            let font = world.resolve(entity, TextStyle::SIZE).unwrap().value;
            let single = world.resolve(entity, TextStyle::SINGLE_LINE).unwrap().value;
            if let Some((engine, scale)) = &mut self.text {
                let styles = world
                    .resolve(entity, TextStyle::SPANS)
                    .map(|property| property.value)
                    .unwrap_or_default();
                let locale = world
                    .resolve(entity, Label::LOCALE)
                    .map(|property| property.value)
                    .unwrap_or_default();
                let width = if single {
                    f32::INFINITY
                } else {
                    bounds.max().width
                };
                let shaped = engine.styled_in(&text.value, font, *scale, width, &styles, locale);
                let mut size = shaped.paragraph.size;
                if !single && matches!(request, IntrinsicQuery::MinWidth(_)) {
                    size.width = shaped.content_widths().0;
                }
                Measurement {
                    size,
                    baseline: shaped.paragraph.lines.first().map(|line| line.baseline),
                }
            } else {
                let count = if !single && matches!(request, IntrinsicQuery::MinWidth(_)) {
                    text.value
                        .split_whitespace()
                        .map(|word| word.chars().count())
                        .max()
                        .unwrap_or(0)
                } else {
                    text.value.chars().count()
                };
                Measurement {
                    size: Size {
                        width: font * count as f32 / 2.,
                        height: font,
                    },
                    baseline: Some(font * 0.8),
                }
            }
        } else {
            super::image_metric(world, entity).unwrap_or_default()
        };
        let entries = self.queries.cache.entry(entity).or_default();
        if entries.len() == 8 {
            entries.remove(0);
        }
        entries.push((request, metric));
        metric
    }
}
