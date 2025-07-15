use crate::common::HashMap;
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

pub type Idx = usize;

/// The index of the synthetic root node in the arena.
/// This node is used as a container for the top-level nodes and is not part of the actual file tree.
pub const ROOT_IDX: Idx = 0;

#[derive(Debug, Clone)]
pub struct FileData {
    pub extension: Option<String>,
    pub size: u64,
    pub mtime: Option<SystemTime>,
    pub token_count: Option<usize>,
    pub code: Option<Arc<str>>,
}

#[derive(Debug, Clone, Default)]
pub struct DirData {}

#[derive(Debug, Clone)]
pub enum NodeData {
    Dir(DirData),
    File(FileData),
}

impl NodeData {
    pub fn is_dir(&self) -> bool {
        matches!(self, NodeData::Dir(_))
    }

    pub fn as_file(&self) -> Option<&FileData> {
        match self {
            NodeData::File(f) => Some(f),
            _ => None,
        }
    }

    pub fn as_dir_mut(&mut self) -> Option<&mut DirData> {
        match self {
            NodeData::Dir(d) => Some(d),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub name: Arc<str>,
    pub parent: Option<Idx>,
    pub first_child: Option<Idx>,
    pub last_child: Option<Idx>,
    pub next_sibling: Option<Idx>,
    pub depth: u16,
    pub data: NodeData,
    /// Cached total tokens for this node (inclusive of children)
    pub total_tokens: usize,
}

impl Node {
    pub fn is_dir(&self) -> bool {
        self.data.is_dir()
    }

    pub fn token_count(&self) -> usize {
        self.total_tokens
    }
}

#[derive(Debug, Clone)]
pub struct Arena {
    pub nodes: Vec<Node>,
    pub root_path: PathBuf,
    // Transient lookup map for child directories, used during construction to
    // turn `ensure_dir_child` into O(1). Keyed by parent index and exact name
    // (not a hash of them) so collisions cannot return the wrong directory.
    // Cleared after build.
    child_lookup: HashMap<Idx, HashMap<Arc<str>, Idx>>,
}

impl Arena {
    pub fn new(root_path: PathBuf) -> Self {
        let mut nodes = Vec::with_capacity(1024);
        // Create synthetic root node at ROOT_IDX
        nodes.push(Node {
            name: "(root)".into(),
            parent: None,
            first_child: None,
            last_child: None,
            next_sibling: None,
            depth: 0,
            data: NodeData::Dir(DirData::default()),
            total_tokens: 0,
        });

        Self {
            nodes,
            root_path,
            // Pre-allocate for typical project structure (512 directories)
            child_lookup: HashMap::with_capacity_and_hasher(512, Default::default()),
        }
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.len() <= 1
    }

    pub fn get(&self, idx: Idx) -> Option<&Node> {
        self.nodes.get(idx)
    }

    pub fn get_mut(&mut self, idx: Idx) -> Option<&mut Node> {
        self.nodes.get_mut(idx)
    }

    /// Adds a file to the arena, creating intermediate directories as needed.
    /// Returns the index of the file node.
    pub fn add_file(&mut self, rel_path: &Path, file_data: FileData) -> Idx {
        let mut parent_idx = ROOT_IDX;
        let mut current_depth = 0;

        // Use peekable iterator to avoid collecting into Vec
        let mut components = rel_path
            .iter()
            .filter_map(|c| c.to_str())
            .filter(|s| !s.is_empty())
            .peekable();

        while let Some(comp) = components.next() {
            let is_last = components.peek().is_none();
            current_depth += 1;

            if is_last {
                return self.insert_child(
                    parent_idx,
                    comp,
                    current_depth,
                    NodeData::File(file_data),
                );
            } else {
                // Find or create directory
                parent_idx = self.ensure_dir_child(parent_idx, comp, current_depth);
            }
        }
        ROOT_IDX
    }

    fn ensure_dir_child(&mut self, parent_idx: Idx, name: &str, depth: u16) -> Idx {
        // Fast O(1) lookup by exact (parent, name); the hash map compares keys,
        // so a hash collision can never resolve to the wrong directory.
        if let Some(&idx) = self
            .child_lookup
            .get(&parent_idx)
            .and_then(|children| children.get(name))
        {
            return idx;
        }

        // Fallback: linear scan (shouldn't happen if lookup is consistent)
        let mut child_idx = self.nodes[parent_idx].first_child;
        while let Some(idx) = child_idx {
            if self.nodes[idx].name.as_ref() == name {
                let cached_name = Arc::clone(&self.nodes[idx].name);
                self.child_lookup
                    .entry(parent_idx)
                    .or_default()
                    .insert(cached_name, idx);
                return idx;
            }
            child_idx = self.nodes[idx].next_sibling;
        }

        // Create new directory
        let new_idx = self.insert_child(parent_idx, name, depth, NodeData::Dir(DirData::default()));

        // Store in lookup
        self.child_lookup
            .entry(parent_idx)
            .or_default()
            .insert(Arc::from(name), new_idx);
        new_idx
    }

    fn insert_child(&mut self, parent_idx: Idx, name: &str, depth: u16, data: NodeData) -> Idx {
        let new_idx = self.nodes.len();
        let node = Node {
            name: name.into(),
            parent: Some(parent_idx),
            first_child: None,
            last_child: None,
            next_sibling: None,
            depth,
            data,
            total_tokens: 0,
        };
        self.nodes.push(node);

        // Link to parent
        if let Some(last_child) = self.nodes[parent_idx].last_child {
            self.nodes[last_child].next_sibling = Some(new_idx);
        } else {
            self.nodes[parent_idx].first_child = Some(new_idx);
        }
        self.nodes[parent_idx].last_child = Some(new_idx);

        new_idx
    }

    /// Clears the transient child lookup map after arena construction is complete.
    /// This should be called after all files have been added.
    pub fn clear_construction_cache(&mut self) {
        self.child_lookup.clear();
        self.child_lookup.shrink_to_fit();
    }

    /// Re-calculates `total_tokens` for every directory by bubbling up values from leaves.
    /// This should be called after adding all files.
    /// Uses saturating addition to prevent overflow in extreme cases.
    pub fn aggregate_stats(&mut self) {
        // Iterate backwards from the last node to 1 (skipping root for now)
        // This ensures children are processed before parents.
        for i in (1..self.nodes.len()).rev() {
            let tokens = match &self.nodes[i].data {
                NodeData::File(f) => f.token_count.unwrap_or(0),
                NodeData::Dir(_) => self.nodes[i].total_tokens,
            };
            self.nodes[i].total_tokens = tokens;

            if let Some(parent) = self.nodes[i].parent {
                self.nodes[parent].total_tokens =
                    self.nodes[parent].total_tokens.saturating_add(tokens);
            }
        }
    }

    /// Iterator that traverses files in depth-first order, respecting sorted sibling links.
    /// This ensures that when sort_all_children() is called, the iteration follows the sorted order.
    pub fn iter_files(&self) -> impl Iterator<Item = (Idx, &Node)> + '_ {
        DepthFirstIter::new(self, ROOT_IDX).filter(|(_, n)| !n.is_dir())
    }

    /// Reconstructs the full path string.
    /// Optimized to calculate size first, then write.
    pub fn path_to_string(&self, idx: Idx) -> String {
        let mut path = String::new();
        self.write_path_to_buf(idx, &mut path);
        path
    }

    /// Writes the path to a reusable buffer to avoid repeated allocations in loops.
    /// Uses iterative approach for better performance and stack safety.
    pub fn write_path_to_buf(&self, idx: Idx, buf: &mut String) {
        if idx == ROOT_IDX {
            buf.clear();
            return; // Empty for root
        }

        // 1. Calculate length and collect node indices (reversed)
        let mut len = 0;
        let mut components = Vec::with_capacity(8); // Small stack allocation for typical depth
        let mut cur = idx;

        while cur != ROOT_IDX {
            let node = &self.nodes[cur];
            len += node.name.len();
            components.push(cur);
            cur = node.parent.unwrap_or(ROOT_IDX);
        }

        // Add space for separators
        len += components.len().saturating_sub(1);

        // Ensure buffer has enough capacity
        buf.clear();
        buf.reserve(len);

        // 2. Write components in correct order (reverse of traversal)
        for (i, &idx) in components.iter().rev().enumerate() {
            if i > 0 {
                buf.push('/');
            }
            buf.push_str(&self.nodes[idx].name);
        }
    }

    pub fn path_to_absolute(&self, idx: Idx) -> PathBuf {
        let rel = self.path_to_string(idx);
        self.root_path.join(rel)
    }

    pub fn children(&self, idx: Idx) -> ChildrenIter<'_> {
        ChildrenIter {
            arena: self,
            next: self.nodes.get(idx).and_then(|n| n.first_child),
        }
    }

    pub fn load_code(&mut self, idx: Idx, code: Arc<str>) {
        if let Some(node) = self.nodes.get_mut(idx)
            && let NodeData::File(ref mut f) = node.data
        {
            f.code = Some(code);
        }
    }

    pub fn file_count(&self) -> usize {
        self.iter_files().count()
    }

    /// Sorts children of every directory using the provided comparator.
    pub fn sort_all_children<F>(&mut self, compare: F)
    where
        F: Fn(&Node, &Node) -> Ordering + Copy,
    {
        for i in 0..self.nodes.len() {
            if self.nodes[i].first_child.is_some() {
                self.sort_children_of(i, compare);
            }
        }
    }

    fn sort_children_of<F>(&mut self, parent_idx: Idx, compare: F)
    where
        F: Fn(&Node, &Node) -> Ordering,
    {
        // 1. Collect indices
        let mut children = Vec::new();
        let mut curr = self.nodes[parent_idx].first_child;
        while let Some(c) = curr {
            children.push(c);
            curr = self.nodes[c].next_sibling;
        }

        // 2. Sort
        children.sort_by(|&a, &b| compare(&self.nodes[a], &self.nodes[b]));

        // 3. Relink
        self.nodes[parent_idx].first_child = children.first().copied();
        self.nodes[parent_idx].last_child = children.last().copied();

        for w in children.windows(2) {
            self.nodes[w[0]].next_sibling = Some(w[1]);
        }
        if let Some(&last) = children.last() {
            self.nodes[last].next_sibling = None;
        }
    }
}

pub struct ChildrenIter<'a> {
    arena: &'a Arena,
    next: Option<Idx>,
}

impl<'a> Iterator for ChildrenIter<'a> {
    type Item = Idx;
    fn next(&mut self) -> Option<Self::Item> {
        let curr = self.next?;
        self.next = self.arena.nodes[curr].next_sibling;
        Some(curr)
    }
}

/// Depth-first iterator that respects the sorted sibling links.
/// This is essential for maintaining the sorted order after sort_all_children().
pub struct DepthFirstIter<'a> {
    arena: &'a Arena,
    stack: Vec<Idx>,
}

impl<'a> DepthFirstIter<'a> {
    fn new(arena: &'a Arena, root_idx: Idx) -> Self {
        let mut stack = Vec::new();
        if let Some(node) = arena.nodes.get(root_idx)
            && let Some(first_child) = node.first_child
        {
            stack.push(first_child);
        }
        Self { arena, stack }
    }
}

impl<'a> Iterator for DepthFirstIter<'a> {
    type Item = (Idx, &'a Node);

    fn next(&mut self) -> Option<Self::Item> {
        let idx = self.stack.pop()?;
        let node = &self.arena.nodes[idx];

        // Push next sibling first (will be processed later)
        if let Some(sibling) = node.next_sibling {
            self.stack.push(sibling);
        }

        // Push first child (will be processed next - depth-first)
        if let Some(child) = node.first_child {
            self.stack.push(child);
        }

        Some((idx, node))
    }
}
