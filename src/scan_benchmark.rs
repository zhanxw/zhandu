//! Ignored performance harness: measures the live consumer without terminal
//! rendering. Kept separate so the identical harness can run on a baseline tree.
use crate::scan::{LiveEvent, LiveState, Progress, ScanOptions, scan, scan_live};
use std::{
    path::PathBuf,
    sync::{Arc, mpsc::sync_channel},
    time::Instant,
};

#[test]
#[ignore = "requires ZHANDU_BENCH_PATH; run with --release --ignored --nocapture"]
fn live_scan_performance() {
    let options = ScanOptions {
        path: PathBuf::from(std::env::var_os("ZHANDU_BENCH_PATH").expect("fixture path")),
        threads: std::env::var("ZHANDU_BENCH_THREADS")
            .unwrap_or("8".into())
            .parse()
            .unwrap(),
        one_file_system: false,
        excludes: vec![],
    };
    let cached = std::env::var_os("ZHANDU_BENCH_CACHED").is_some();
    let expected = scan(options.clone(), Arc::default()).unwrap();
    let start = Instant::now();
    let mut state_tree = cached.then(|| {
        let state = LiveState::from_cached(&expected);
        (expected, state)
    });
    let progress = Arc::new(Progress::default());
    let (sender, receiver) = sync_channel(32);
    let worker = std::thread::spawn(move || scan_live(options, progress, sender));
    let mut first_entry = None;
    for event in receiver {
        if matches!(&event, LiveEvent::Entries { entries, .. } if !entries.is_empty())
            && first_entry.is_none()
        {
            first_entry = Some(start.elapsed().as_secs_f64());
        }
        match &mut state_tree {
            Some((tree, state)) => state.apply(tree, event),
            None => {
                let LiveEvent::Root(root, metadata) = event else {
                    panic!("root first")
                };
                state_tree = Some(LiveState::start(root, metadata));
            }
        }
    }
    let final_tree = worker.join().unwrap().unwrap();
    let elapsed = start.elapsed().as_secs_f64();
    let (live, _) = state_tree.unwrap();
    assert_eq!(live.nodes[0].total, final_tree.nodes[0].total);
    assert_eq!(live.nodes[0].owners, final_tree.nodes[0].owners);
    assert_eq!(live.nodes.len(), final_tree.nodes.len());
    assert_eq!(live.error_count, 0);
    println!(
        "BENCH {}",
        serde_json::json!({
            "seconds": elapsed, "first_entry_seconds": first_entry,
            "nodes": final_tree.nodes.len(), "node_bytes": std::mem::size_of::<crate::model::Node>(),
            "total": final_tree.nodes[0].total, "cached": cached
        })
    );
}
