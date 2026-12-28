use {crate::Entity, alloc::vec::Vec};

#[derive(Default, Clone, Copy)]
struct List {
    first: Option<Entity>,
    last: Option<Entity>,
}

#[derive(Default, Clone, Copy)]
struct Node {
    parent: Option<Entity>,
    previous: Option<Entity>,
    next: Option<Entity>,
    children: List,
}

/// Only World supplies handles here, after checking their generations.
#[derive(Default)]
pub(crate) struct Forest {
    nodes: Vec<Node>,
    roots: List,
}

impl Forest {
    fn node(&self, entity: Entity) -> &Node {
        &self.nodes[entity.index as usize]
    }

    fn node_mut(&mut self, entity: Entity) -> &mut Node {
        &mut self.nodes[entity.index as usize]
    }

    fn list_mut(&mut self, parent: Option<Entity>) -> &mut List {
        match parent {
            Some(parent) => &mut self.node_mut(parent).children,
            None => &mut self.roots,
        }
    }

    pub(crate) fn add_root(&mut self, entity: Entity) {
        if entity.index as usize == self.nodes.len() {
            self.nodes.push(Node::default());
        }
        self.link(entity, None, None);
    }

    pub(crate) fn parent(&self, entity: Entity) -> Option<Entity> {
        self.node(entity).parent
    }

    pub(crate) fn first_child(&self, entity: Entity) -> Option<Entity> {
        self.node(entity).children.first
    }

    pub(super) fn next(&self, entity: Entity) -> Option<Entity> {
        self.node(entity).next
    }

    pub(super) fn siblings(
        &self,
        parent: Option<Entity>,
    ) -> impl DoubleEndedIterator<Item = Entity> {
        Siblings {
            forest: self,
            remaining: parent.map_or(self.roots, |parent| self.node(parent).children),
        }
    }

    pub(crate) fn unlink(&mut self, entity: Entity) {
        let node = *self.node(entity);
        if let Some(previous) = node.previous {
            self.node_mut(previous).next = node.next;
        } else {
            self.list_mut(node.parent).first = node.next;
        }
        if let Some(next) = node.next {
            self.node_mut(next).previous = node.previous;
        } else {
            self.list_mut(node.parent).last = node.previous;
        }
    }

    pub(super) fn link(&mut self, entity: Entity, parent: Option<Entity>, before: Option<Entity>) {
        let previous = match before {
            Some(next) => self.node(next).previous,
            None => self.list_mut(parent).last,
        };
        let node = self.node_mut(entity);
        node.parent = parent;
        node.previous = previous;
        node.next = before;
        if let Some(previous) = previous {
            self.node_mut(previous).next = Some(entity);
        } else {
            self.list_mut(parent).first = Some(entity);
        }
        if let Some(next) = before {
            self.node_mut(next).previous = Some(entity);
        } else {
            self.list_mut(parent).last = Some(entity);
        }
    }
}

struct Siblings<'a> {
    forest: &'a Forest,
    remaining: List,
}

impl Iterator for Siblings<'_> {
    type Item = Entity;

    fn next(&mut self) -> Option<Entity> {
        let first = self.remaining.first?;
        if self.remaining.last == Some(first) {
            self.remaining = List::default();
        } else {
            self.remaining.first = self.forest.next(first);
        }
        Some(first)
    }
}

impl DoubleEndedIterator for Siblings<'_> {
    fn next_back(&mut self) -> Option<Entity> {
        let last = self.remaining.last?;
        if self.remaining.first == Some(last) {
            self.remaining = List::default();
        } else {
            self.remaining.last = self.forest.node(last).previous;
        }
        Some(last)
    }
}
