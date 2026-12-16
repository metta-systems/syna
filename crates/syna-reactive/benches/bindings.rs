use std::time::Instant;
use syna_reactive::Graph;

fn main() {
    println!("bindings,workload,iteration,nodes,edges,evaluations,downstream_visits,elapsed_us");
    for count in [1_000, 10_000, 100_000] {
        let mut graph = Graph::<usize>::default();
        let selector = graph.signal(false);
        let summary = graph.signal(0);
        let detail = graph.signal(-1);
        for target in 0..count {
            graph.bind(
                target,
                move |context| {
                    let branch = if context.read(selector)? {
                        detail
                    } else {
                        summary
                    };
                    context.read(branch)
                },
                PartialEq::eq,
            );
        }
        graph.commit(&()).unwrap();
        for iteration in 1..=5 {
            for workload in ["burst", "inactive", "switch", "restore"] {
                let start = Instant::now();
                match workload {
                    "burst" => {
                        for offset in 0..100 {
                            graph.set(summary, 100 * iteration + offset).unwrap()
                        }
                    }
                    "inactive" => graph.set(detail, -iteration - 1).unwrap(),
                    "switch" => graph.set(selector, true).unwrap(),
                    _ => graph.set(selector, false).unwrap(),
                }
                let outputs = graph.commit(&()).unwrap();
                let elapsed = start.elapsed().as_micros();
                let stats = graph.stats();
                let expected = if workload == "inactive" { 0 } else { count };
                assert_eq!(outputs.len(), expected);
                assert_eq!(stats.evaluations, expected);
                assert_eq!(stats.nodes, count + 3);
                assert_eq!(stats.edges, 2 * count);
                println!(
                    "{count},{workload},{iteration},{},{},{},{},{elapsed}",
                    stats.nodes, stats.edges, stats.evaluations, stats.downstream_visits
                );
            }
        }
    }
}
