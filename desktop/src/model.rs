use serde::{Deserialize, Deserializer};
use std::path::Path;

#[derive(Clone, Debug, Deserialize)]
pub struct Node {
    pub name: String,
    #[serde(deserialize_with = "bytes_from_dust")]
    pub size: u64,
    #[serde(default)]
    pub children: Vec<Node>,
}

// The upstream JSON always uses a formatted string. `-o b` makes it exact bytes.
fn bytes_from_dust<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    let text = String::deserialize(d)?;
    text.strip_suffix('B')
        .ok_or_else(|| serde::de::Error::custom("Expected exact bytes from Dust (-o b)"))?
        .parse()
        .map_err(serde::de::Error::custom)
}

impl Node {
    pub fn at(&self, indices: &[usize]) -> Option<&Self> {
        indices
            .iter()
            .try_fold(self, |node, &i| node.children.get(i))
    }
    pub fn label(&self) -> &str {
        Path::new(&self.name)
            .file_name()
            .and_then(|p| p.to_str())
            .unwrap_or(&self.name)
    }
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(Self::count).sum::<usize>()
    }
}

pub fn bytes(n: u64) -> String {
    let mut value = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        if value < 1024.0 || unit == "EiB" {
            return if unit == "B" {
                format!("{n} B")
            } else {
                format!("{value:.2} {unit}")
            };
        }
        value /= 1024.0;
    }
    unreachable!()
}
pub fn fraction(n: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (n as f64 / total as f64).clamp(0.0, 1.0) as f32
    }
}

#[derive(Clone)]
pub struct Row {
    pub indices: Vec<usize>,
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub has_children: bool,
}

pub fn rows(root: &Node, focus: &[usize], search: &str) -> Vec<Row> {
    let mut result = Vec::new();
    fn visit(node: &Node, indices: &mut Vec<usize>, query: &str, result: &mut Vec<Row>) {
        for (i, child) in node.children.iter().enumerate() {
            indices.push(i);
            if query.is_empty() || child.name.to_lowercase().contains(query) {
                result.push(Row {
                    indices: indices.clone(),
                    name: child.label().to_owned(),
                    path: child.name.clone(),
                    bytes: child.size,
                    has_children: !child.children.is_empty(),
                });
            }
            if !query.is_empty() {
                visit(child, indices, query, result);
            }
            indices.pop();
        }
    }
    if let Some(node) = root.at(focus) {
        visit(
            node,
            &mut focus.to_vec(),
            &search.trim().to_lowercase(),
            &mut result,
        );
    }
    result.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Node {
        serde_json::from_str(r#"{"name":"/tmp/root","size":"100B","children":[{"name":"/tmp/root/a","size":"60B","children":[{"name":"/tmp/root/a/demo.txt","size":"42B","children":[]}]},{"name":"/tmp/root/b","size":"30B","children":[]}]}"#).unwrap()
    }
    #[test]
    fn exact_bytes() {
        let n = fixture();
        assert_eq!(n.size, 100);
        assert_eq!(n.count(), 4);
        assert_eq!(n.at(&[0, 0]).unwrap().size, 42);
    }
    #[test]
    fn invalid_units() {
        assert!(serde_json::from_str::<Node>(r#"{"name":"x","size":"1.2M"}"#).is_err());
        assert!(serde_json::from_str::<Node>(r#"{"name":"x","size":"-1B"}"#).is_err());
    }
    #[test]
    fn view_and_search() {
        let n = fixture();
        assert_eq!(rows(&n, &[], "").len(), 2);
        assert_eq!(rows(&n, &[0], "")[0].bytes, 42);
        assert_eq!(rows(&n, &[], "DEMO")[0].indices, vec![0, 0]);
        assert!(rows(&n, &[99], "").is_empty());
    }
    #[test]
    fn formatting() {
        assert_eq!(bytes(1024), "1.00 KiB");
        assert_eq!(fraction(10, 0), 0.0);
        assert_eq!(fraction(11, 10), 1.0);
        assert_eq!(fraction(50, 100), 0.5);
    }
}
