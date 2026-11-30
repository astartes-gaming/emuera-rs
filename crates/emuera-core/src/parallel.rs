//! Small order-preserving parallel helpers for loading (no thread pool dependency).

use std::sync::atomic::{AtomicUsize, Ordering};

/// Stack of worker threads: like the loading thread itself (CLI / GUI session, 256 MB), since a
/// `{ ... }` block of thousands of joined lines parses into a very deep expression tree.
/// Only reserved address space; pages are committed as the stack actually grows.
pub const WORKER_STACK_SIZE: usize = 256 * 1024 * 1024;

/// Number of worker threads to use for `items` units of work (at most `max`).
pub fn worker_count(items: usize, max: usize) -> usize {
    std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(max)
        .min(items)
}

/// Runs `produce` over `items` on worker threads and hands the results to `consume` on the
/// calling thread in item order, as soon as each next result is ready. Runs inline when there
/// is at most one item or one CPU.
pub fn for_each_ordered<T: Sync, R: Send>(
    items: &[T],
    produce: impl Fn(&T) -> R + Sync,
    mut consume: impl FnMut(usize, R),
) {
    let workers = worker_count(items.len(), usize::MAX);
    if workers <= 1 {
        for (i, item) in items.iter().enumerate() {
            consume(i, produce(item));
        }
        return;
    }
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let (tx, rx) = std::sync::mpsc::channel();
        for _ in 0..workers {
            let tx = tx.clone();
            let (next, produce) = (&next, &produce);
            std::thread::Builder::new()
                .stack_size(WORKER_STACK_SIZE)
                .spawn_scoped(scope, move || {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= items.len() || tx.send((i, produce(&items[i]))).is_err() {
                            break;
                        }
                    }
                })
                .expect("failed to spawn loader thread");
        }
        drop(tx);
        let mut pending = std::collections::HashMap::new();
        let mut want = 0;
        for (i, result) in rx {
            pending.insert(i, result);
            while let Some(result) = pending.remove(&want) {
                consume(want, result);
                want += 1;
            }
        }
    });
}

/// Like [`for_each_ordered`], collecting the results in item order.
pub fn map_ordered<T: Sync, R: Send>(items: &[T], produce: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let mut out = Vec::with_capacity(items.len());
    for_each_ordered(items, produce, |_, r| out.push(r));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_come_back_in_item_order() {
        let items: Vec<u64> = (0..500).collect();
        // Uneven work so workers finish out of order.
        let out = map_ordered(&items, |&n| {
            let mut x = n;
            for _ in 0..(n % 7) * 1000 {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
            }
            (n, x)
        });
        assert_eq!(out.len(), 500);
        assert!(out.iter().enumerate().all(|(i, (n, _))| *n == i as u64));
        let mut seen = Vec::new();
        for_each_ordered(&items, |&n| n * 2, |i, r| seen.push((i, r)));
        assert!(seen.iter().enumerate().all(|(i, &(j, r))| i == j && r == 2 * i as u64));
    }
}
