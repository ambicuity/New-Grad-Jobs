//! Keep a slow provider from occupying all the workers while it waits for its HTTP permits.
use super::registry::{Adapter, Target};
use crate::{boards::parallel, http::provider_limit, paging::Listing};
use indexmap::IndexMap;
use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
};

const MAX_WORKERS: usize = 25;

struct Provider {
    available: usize,
    batches: VecDeque<Vec<usize>>,
}

struct Queue<'a> {
    providers: IndexMap<&'a str, Provider>,
    next: usize,
}

impl<'a> Queue<'a> {
    fn new(targets: &[Target<'a>], workday_workers: usize) -> Self {
        let mut providers = IndexMap::new();
        let mut hosts = HashMap::new();
        for (i, target) in targets.iter().enumerate() {
            let provider = providers.entry(target.source).or_insert_with(|| Provider {
                available: if target.source == "workday" {
                    workday_workers.max(1)
                } else {
                    provider_limit(target.source)
                },
                batches: VecDeque::new(),
            });
            // Keep shared hosts and rate-limited Workday clusters serial.
            if let Adapter::Workday { group, .. } = target.adapter {
                let slot = hosts
                    .entry(group.key.to_ascii_lowercase())
                    .or_insert_with(|| {
                        provider.batches.push_back(Vec::new());
                        provider.batches.len() - 1
                    });
                provider.batches[*slot].push(i);
            } else {
                provider.batches.push_back(vec![i]);
            }
        }
        Self { providers, next: 0 }
    }

    fn claim(&mut self) -> Option<(&'a str, Vec<usize>)> {
        let n = self.providers.len();
        for _ in 0..n {
            let (source, provider) = self.providers.get_index_mut(self.next)?;
            self.next = (self.next + 1) % n;
            if provider.available > 0
                && let Some(batch) = provider.batches.pop_front()
            {
                provider.available -= 1;
                return Some((*source, batch));
            }
        }
        None
    }

    fn release(&mut self, source: &str) {
        self.providers[source].available += 1;
    }
}

pub(super) fn fetch(
    targets: &[Target<'_>],
    workday_workers: usize,
    run: impl Fn(&Target<'_>) -> Listing + Sync,
) -> Vec<(usize, Listing)> {
    let queue = Queue::new(targets, workday_workers);
    let workers = queue
        .providers
        .values()
        .map(|p| p.available.min(p.batches.len()))
        .sum::<usize>()
        .min(MAX_WORKERS);
    let queue = Mutex::new(queue);
    let claim = || queue.lock().unwrap().claim();
    let mut results: Vec<_> = parallel(&vec![(); workers], workers, |_| {
        let mut done = Vec::new();
        // Each active worker claims again after it releases its slot. When no
        // batch is ready, the remaining workers own every outstanding slot.
        while let Some((source, batch)) = claim() {
            for i in batch {
                done.push((i, run(&targets[i])));
            }
            queue.lock().unwrap().release(source);
        }
        done
    })
    .into_iter()
    .flatten()
    .collect();
    results.sort_unstable_by_key(|(i, _)| *i);
    results
}

#[cfg(test)]
mod tests {
    use super::Queue;
    use crate::scrape::registry::select;
    use serde_json::json;

    #[test]
    fn saturated_providers_yield_slots_and_shared_workday_hosts_stay_serial() {
        let config = json!({"apis":{
            "oracle_hcm":{"companies": (0..6).map(|n|json!({"name":n.to_string(),"url":"https://example.org"})).collect::<Vec<_>>()},
            "paylocity":{"companies":[{"name":"A","url":"https://example.org"},{"name":"B","url":"https://example.org"}]},
            "workday":{"serial_clusters":["wd3"],"companies":[
                {"name":"C","workday_url":"https://c.wd1.myworkdayjobs.com/One"},
                {"name":"D","workday_url":"https://c.wd1.myworkdayjobs.com/Two"},
                {"name":"E","workday_url":"https://e.wd3.myworkdayjobs.com/Jobs"},
                {"name":"F","workday_url":"https://f.wd3.myworkdayjobs.com/Jobs"},
                {"name":"G","workday_url":"https://g.wd1.myworkdayjobs.com/Jobs"}
            ]}
        }});
        let targets = select(&config, &["oracle_hcm:*", "paylocity:*", "workday:*"]).unwrap();
        let mut q = Queue::new(&targets, 8);
        assert_eq!(q.claim(), Some(("oracle_hcm", vec![0])));
        assert_eq!(q.claim(), Some(("paylocity", vec![6])));
        assert_eq!(q.claim(), Some(("workday", vec![8, 9])));
        assert_eq!(q.claim(), Some(("oracle_hcm", vec![1])));
        assert_eq!(q.claim(), Some(("workday", vec![10, 11])));
        assert_eq!(q.claim(), Some(("oracle_hcm", vec![2])));
        assert_eq!(q.claim(), Some(("workday", vec![12])));
        assert_eq!(q.claim(), Some(("oracle_hcm", vec![3])));
        assert!(q.claim().is_none());
        q.release("paylocity");
        assert_eq!(q.claim(), Some(("paylocity", vec![7])));
        for i in 4..6 {
            q.release("oracle_hcm");
            assert_eq!(q.claim(), Some(("oracle_hcm", vec![i])));
        }
        assert!(q.claim().is_none());
    }
}
