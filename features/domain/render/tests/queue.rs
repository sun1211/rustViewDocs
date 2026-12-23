//! The order in which pages are asked for.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use vd_feature_render::queue::{BACKGROUND, NEIGHBOUR, Queue, QuietTimer, VISIBLE};

/// The keys that start now.
fn start(queue: &mut Queue<()>) -> Vec<String> {
    queue.start().0.into_iter().map(|(key, ())| key).collect()
}

fn size(queue: &Queue<()>) -> usize {
    queue.keys().count()
}

// Ported: $SRC packages/react/test/react.test.ts "[F-REACT-01] runs the most urgent task first and never exceeds its concurrency"
#[test]
fn the_most_urgent_goes_first_and_three_run_at_once() {
    let mut queue = Queue::default();
    // Three fill every slot; the others come while they run
    for key in ["a", "b", "c"] {
        queue.add(key, NEIGHBOUR, ());
    }
    assert_eq!(start(&mut queue), ["a", "b", "c"]);
    for (key, priority) in [("thumbnail", BACKGROUND), ("second", NEIGHBOUR), ("visible", VISIBLE), ("last", NEIGHBOUR)]
    {
        queue.add(key, priority, ());
    }
    assert_eq!((start(&mut queue).len(), size(&queue)), (0, 7));
    // Urgency decides, the order of arrival breaks ties
    let mut order = Vec::new();
    for key in ["a", "b", "c", "visible", "second", "last"] {
        assert!(queue.finish(key), "{key}");
        order.extend(start(&mut queue));
    }
    // The background work needs its quiet spell too
    queue.quiet();
    order.extend(start(&mut queue));
    assert_eq!(order, ["visible", "second", "last", "thumbnail"]);
}

// Ported: $SRC packages/react/test/react.test.ts "[F-REACT-01] a task cancelled while waiting never calls the host"
#[test]
fn what_is_cancelled_while_it_waits_never_starts() {
    let mut queue = Queue::default();
    for key in ["a", "b", "c", "passed"] {
        queue.add(key, VISIBLE, ());
    }
    start(&mut queue);
    // It waits, so there is nothing to stop
    assert!(!queue.cancel("passed"));
    queue.finish("a");
    assert_eq!(start(&mut queue), Vec::<String>::new());
    // One that runs has to be stopped, and its slot is free at once
    queue.add("next", VISIBLE, ());
    assert!(queue.cancel("b"));
    assert_eq!(start(&mut queue), ["next"]);
    // Its end comes later and frees nothing twice
    assert!(!queue.finish("b"));
}

// Ported: $SRC packages/react/test/react.test.ts "[F-PERF-01] background work waits for foreground work that arrives after it, and runs one at a time"
#[test]
fn thumbnails_wait_for_the_page_that_comes_after_them_and_go_one_by_one() {
    let mut queue = Queue::default();
    // The sidebar is there before the first page is measured
    for key in ["t0", "t1", "t2"] {
        queue.add(key, BACKGROUND, ());
    }
    let (started, timer) = queue.start();
    assert_eq!((started.len(), timer), (0, QuietTimer::Start));
    queue.add("page", VISIBLE, ());
    // The spell that had begun is over
    let (started, timer) = queue.start();
    assert_eq!((started[0].0.as_str(), started.len(), timer), ("page", 1, QuietTimer::Stop));
    queue.finish("page");
    // A new spell, and then one at a time without another
    assert_eq!(queue.start().1, QuietTimer::Start);
    queue.quiet();
    for key in ["t0", "t1", "t2"] {
        assert_eq!(start(&mut queue), [key]);
        assert!(start(&mut queue).is_empty());
        queue.finish(key);
    }
    assert_eq!(size(&queue), 0);
}

// Ported: $SRC packages/react/test/react.test.ts "[F-PERF-01] background work does not start while foreground work is running"
#[test]
fn a_thumbnail_does_not_start_beside_a_page() {
    let mut queue = Queue::default();
    queue.add("page", VISIBLE, ());
    queue.add("thumbnail", BACKGROUND, ());
    // No spell is measured while the page is drawn, however long that takes
    let (started, timer) = queue.start();
    assert_eq!((started.len(), timer), (1, QuietTimer::Keep));
    queue.quiet();
    assert!(start(&mut queue).is_empty());
    // The spell begins when the page is done
    queue.finish("page");
    let (started, timer) = queue.start();
    assert_eq!((started.len(), timer), (0, QuietTimer::Start));
    queue.quiet();
    assert_eq!(start(&mut queue), ["thumbnail"]);
}

// Ported: $SRC packages/react/test/react.test.ts "[F-PERF-01] a background task cancelled while it waits leaves the queue at once"
#[test]
fn a_thumbnail_that_scrolled_away_leaves_at_once() {
    let mut queue = Queue::default();
    queue.add("thumbnail", BACKGROUND, ());
    assert_eq!((queue.start().1, size(&queue)), (QuietTimer::Start, 1));
    // Nothing is left to wait for
    assert!(!queue.cancel("thumbnail"));
    assert_eq!((size(&queue), queue.start().1), (0, QuietTimer::Stop));
}

#[test]
fn a_neighbour_that_comes_into_view_moves_up() {
    let mut queue = Queue::default();
    for key in ["a", "b", "c", "far", "near"] {
        queue.add(key, NEIGHBOUR, ());
    }
    start(&mut queue);
    // Asked for again, more urgently: once in the queue, now in front
    queue.add("near", VISIBLE, ());
    assert_eq!(size(&queue), 5);
    queue.finish("a");
    assert_eq!(start(&mut queue), ["near"]);
    // One that runs is shared, not started twice
    queue.add("near", VISIBLE, ());
    queue.finish("b");
    assert_eq!(start(&mut queue), ["far"]);
}
