//! Which processes make up an app: the process that owns a window, its descendants, and other
//! processes of the same image. Pure.

use std::collections::HashMap;

/// A process as the grouping needs it.
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub pid: u32,
    pub parent: u32,
    pub created: u64,
    /// Lower-cased image path; empty when Windows does not let it be read.
    pub path: String,
    /// The app this process shows a window of.
    pub window: Option<String>,
    /// The installed app this image is, window or not.
    pub installed: Option<String>,
    /// Shell and service hosts: what they start is not part of them.
    pub barrier: bool,
}

/// The app key of every process that belongs to one, by index into `nodes`.
pub fn assign(nodes: &[Node]) -> Vec<Option<String>> {
    let by_pid: HashMap<u32, usize> = nodes.iter().enumerate().map(|(i, n)| (n.pid, i)).collect();
    let mut images: HashMap<&str, &str> = HashMap::new();
    for node in nodes {
        if let Some(key) = &node.window
            && !node.path.is_empty()
        {
            images.entry(&node.path).or_insert(key);
        }
    }
    nodes
        .iter()
        .map(|node| {
            if let Some(key) = &node.window {
                return Some(key.clone());
            }
            if let Some(key) = ancestor_app(node, nodes, &by_pid) {
                return Some(key);
            }
            // A process another program started is not swept up by its image name (every shell or
            // interpreter shares one).
            let parent = by_pid.get(&node.parent).map(|&i| &nodes[i]).filter(|p| p.created <= node.created);
            let unrelated = parent.is_some_and(|p| !p.barrier && p.path != node.path);
            images.get(node.path.as_str()).filter(|_| !unrelated).map(|key| (*key).to_string())
        })
        .collect()
}
fn ancestor_app(node: &Node, nodes: &[Node], by_pid: &HashMap<u32, usize>) -> Option<String> {
    let mut child = node;
    for _ in 0..32 {
        let parent = &nodes[*by_pid.get(&child.parent)?];
        // A reused PID is younger than the child that points at it.
        if parent.pid == child.pid || parent.created > child.created || parent.barrier {
            return None;
        }
        if let Some(key) = &parent.window {
            // An installed app of its own (a browser opened from a chat) stays on its own.
            let own = node.installed.as_ref().is_some_and(|installed| installed != key);
            return (!own).then(|| key.clone());
        }
        child = parent;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(pid: u32, parent: u32, path: &str) -> Node {
        Node { pid, parent, created: u64::from(pid), path: path.into(), ..Node::default() }
    }

    #[test]
    fn descendants_and_same_image_processes_join_the_app() {
        let mut nodes = vec![
            node(1, 0, "explorer.exe"),
            node(2, 1, "code.exe"),
            node(3, 2, "code.exe"),
            node(4, 3, "node.exe"),
            // Same image, parent already gone.
            node(5, 99, "code.exe"),
            node(6, 2, "spotify.exe"),
            node(7, 1, "updater.exe"),
        ];
        nodes[0].barrier = true;
        nodes[0].window = Some("files".into());
        nodes[1].window = Some("code".into());
        nodes[5].installed = Some("spotify".into());
        let apps = assign(&nodes);
        let apps: Vec<Option<&str>> = apps.iter().map(Option::as_deref).collect();
        assert_eq!(apps, [Some("files"), Some("code"), Some("code"), Some("code"), Some("code"), None, None]);
    }

    #[test]
    fn a_reused_parent_pid_is_not_a_parent() {
        let mut nodes = vec![node(10, 0, "app.exe"), node(2, 10, "old.exe")];
        nodes[0].window = Some("app".into());
        assert_eq!(assign(&nodes)[1], None);
    }
}
