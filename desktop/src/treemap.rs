use crate::model::Node;
use eframe::egui::{self, Pos2, Rect};
#[derive(Debug, Clone)]
pub struct Cell {
    pub child: Option<usize>,
    pub bytes: u64,
    pub rect: Rect,
}
/// Largest direct children + remainder. Exact area shares; do not invent if totals conflict.
pub fn layout(root: &Node, rect: Rect) -> Option<Vec<Cell>> {
    if root.size == 0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Some(vec![]);
    }
    let sum = root
        .children
        .iter()
        .try_fold(0u64, |s, c| s.checked_add(c.size))?;
    if sum > root.size {
        return None;
    }
    let mut order: Vec<_> = root
        .children
        .iter()
        .enumerate()
        .filter(|(_, c)| c.size > 0)
        .map(|(i, c)| (Some(i), c.size))
        .collect();
    order.sort_by_key(|x| std::cmp::Reverse(x.1));
    order.truncate(10);
    let shown: u64 = order.iter().map(|x| x.1).sum();
    if root.size > shown {
        order.push((None, root.size - shown));
    }
    let mut out = vec![];
    fn split(entries: &[(Option<usize>, u64)], r: Rect, out: &mut Vec<Cell>) {
        if entries.is_empty() {
            return;
        }
        if entries.len() == 1 {
            out.push(Cell {
                child: entries[0].0,
                bytes: entries[0].1,
                rect: r,
            });
            return;
        }
        let total = entries.iter().map(|x| x.1 as f64).sum::<f64>();
        let mut sum = 0.0;
        let mut index = 1;
        for (i, (_, b)) in entries.iter().enumerate().take(entries.len() - 1) {
            sum += *b as f64;
            index = i + 1;
            if sum >= total * 0.5 {
                break;
            }
        }
        let ratio = (sum / total) as f32;
        if r.width() >= r.height() {
            let x = egui::lerp(r.x_range(), ratio);
            split(
                &entries[..index],
                Rect::from_min_max(r.min, Pos2::new(x, r.max.y)),
                out,
            );
            split(
                &entries[index..],
                Rect::from_min_max(Pos2::new(x, r.min.y), r.max),
                out,
            );
        } else {
            let y = egui::lerp(r.y_range(), ratio);
            split(
                &entries[..index],
                Rect::from_min_max(r.min, Pos2::new(r.max.x, y)),
                out,
            );
            split(
                &entries[index..],
                Rect::from_min_max(Pos2::new(r.min.x, y), r.max),
                out,
            );
        }
    }
    split(&order, rect, &mut out);
    Some(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;
    #[test]
    fn exact_coverage_and_nonoverlap() {
        let r = Node {
            name: "root".into(),
            size: 100,
            children: vec![
                Node {
                    name: "a".into(),
                    size: 63,
                    children: vec![],
                },
                Node {
                    name: "b".into(),
                    size: 27,
                    children: vec![],
                },
            ],
        };
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 260.0));
        let c = layout(&r, bounds).unwrap();
        assert_eq!(c.iter().map(|x| x.bytes).sum::<u64>(), 100);
        for x in &c {
            assert!(bounds.contains_rect(x.rect));
            assert!((x.rect.area() / bounds.area() - x.bytes as f32 / 100.0).abs() < 0.0001);
        }
        for i in 0..c.len() {
            for j in i + 1..c.len() {
                assert!(c[i].rect.intersect(c[j].rect).area() <= 0.001);
            }
        }
    }
    #[test]
    fn inconsistent_total_no_chart() {
        let r = Node {
            name: "r".into(),
            size: 1,
            children: vec![Node {
                name: "a".into(),
                size: 2,
                children: vec![],
            }],
        };
        assert!(layout(&r, Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0))).is_none());
    }
}
