use crate::scanner::ResultData;
use std::{
    collections::{HashSet, VecDeque},
    sync::Arc,
};

// A snapshot is immutable and shared between locations from the same scan. A
// history entry never copies the potentially large tree or re-runs Dust.
#[derive(Clone)]
pub struct Visit {
    pub result: Arc<ResultData>,
    pub focus: Vec<usize>,
    pub selected: Option<Vec<usize>>,
    pub search: String,
}
impl Visit {
    pub fn path(&self) -> String {
        if self.focus.is_empty() {
            self.result.path.to_string_lossy().into_owned()
        } else {
            self.result
                .root
                .at(&self.focus)
                .map(|n| n.name.clone())
                .unwrap_or_else(|| self.result.path.to_string_lossy().into_owned())
        }
    }
}
const MAX_LOCATIONS: usize = 48;
const MAX_OLD_SNAPSHOTS: usize = 4;
#[derive(Default)]
pub struct History {
    back: VecDeque<Visit>,
    forward: VecDeque<Visit>,
}
impl History {
    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }
    /// Record old view after a successful navigation only. A new branch clears forward history.
    pub fn record(&mut self, old: Visit) {
        self.forward.clear();
        self.back.push_back(old);
        while self.back.len() > MAX_LOCATIONS {
            self.back.pop_front();
        }
        // Avoid retaining too many distinct large scan trees. The current snapshot is separate.
        while self
            .back
            .iter()
            .map(|v| Arc::as_ptr(&v.result))
            .collect::<HashSet<_>>()
            .len()
            > MAX_OLD_SNAPSHOTS
        {
            self.back.pop_front();
        }
    }
    pub fn back(&mut self, current: Visit) -> Option<Visit> {
        let target = self.back.pop_back()?;
        self.forward.push_back(current);
        Some(target)
    }
    pub fn forward(&mut self, current: Visit) -> Option<Visit> {
        let target = self.forward.pop_back()?;
        self.back.push_back(current);
        Some(target)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::Node, scanner::Options};
    use std::{path::PathBuf, time::Duration};
    fn visit(n: usize) -> Visit {
        Visit {
            result: Arc::new(ResultData {
                root: Node {
                    name: format!("/sample/{n}"),
                    size: 1,
                    children: vec![],
                },
                path: PathBuf::from(format!("/sample/{n}")),
                warning: String::new(),
                elapsed: Duration::ZERO,
                options: Options::default(),
            }),
            focus: vec![],
            selected: None,
            search: String::new(),
        }
    }
    #[test]
    fn back_forward_branch() {
        let mut h = History::default();
        let a = visit(1);
        let b = visit(2);
        let c = visit(3);
        h.record(a.clone());
        h.record(b.clone());
        let prev = h.back(c).unwrap();
        assert!(Arc::ptr_eq(&prev.result, &b.result));
        let prev = h.back(prev).unwrap();
        assert!(Arc::ptr_eq(&prev.result, &a.result));
        let next = h.forward(prev).unwrap();
        assert_eq!(next.path(), b.path());
        h.record(next);
        assert!(!h.can_forward());
    }
    #[test]
    fn bounded_shared_history() {
        let mut h = History::default();
        let a = visit(0);
        for _ in 0..100 {
            h.record(a.clone());
        }
        assert_eq!(h.back.len(), MAX_LOCATIONS);
        for i in 1..12 {
            h.record(visit(i));
        }
        assert!(h.back.len() <= MAX_LOCATIONS);
        assert_eq!(
            h.back
                .iter()
                .map(|v| Arc::as_ptr(&v.result))
                .collect::<HashSet<_>>()
                .len(),
            MAX_OLD_SNAPSHOTS
        );
    }
}
