//! The binary split tree behind the dwindle layout.

use crate::{Id, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axis {
    Columns,
    Rows,
}

impl Axis {
    /// Cuts the longer side, which is what makes the layout spiral.
    fn auto(r: Rect) -> Axis {
        if r.w >= r.h { Axis::Columns } else { Axis::Rows }
    }

    fn flipped(self) -> Axis {
        match self {
            Axis::Columns => Axis::Rows,
            Axis::Rows => Axis::Columns,
        }
    }

    pub fn split(self, r: Rect, ratio: f32, gap: f32) -> (Rect, Rect) {
        match self {
            Axis::Columns => {
                let w = ((r.w - gap) * ratio).max(0.0);
                let rest = (r.w - gap - w).max(0.0);
                (Rect { w, ..r }, Rect { x: r.x + w + gap, w: rest, ..r })
            }
            Axis::Rows => {
                let h = ((r.h - gap) * ratio).max(0.0);
                let rest = (r.h - gap - h).max(0.0);
                (Rect { h, ..r }, Rect { y: r.y + h + gap, h: rest, ..r })
            }
        }
    }
}

pub enum Node {
    Leaf(Id),
    Split {
        /// `None` follows the shape of the space being split. See `pin`.
        axis: Option<Axis>,
        ratio: f32,
        kids: Box<[Node; 2]>,
    },
}

impl Node {
    fn split(a: Node, b: Node) -> Node {
        Node::Split { axis: None, ratio: 0.5, kids: Box::new([a, b]) }
    }

    pub fn contains(&self, id: Id) -> bool {
        match self {
            Node::Leaf(i) => *i == id,
            Node::Split { kids, .. } => kids.iter().any(|k| k.contains(id)),
        }
    }

    pub fn leaves(&self) -> Vec<Id> {
        match self {
            Node::Leaf(i) => vec![*i],
            Node::Split { kids, .. } => kids.iter().flat_map(Node::leaves).collect(),
        }
    }

    /// Splits `target` (or the whole tree) to make room for `id`.
    pub fn insert(self, target: Option<Id>, id: Id) -> Node {
        match (self, target) {
            (Node::Split { axis, ratio, kids }, Some(t)) => {
                let [a, b] = *kids;
                let kids = if a.contains(t) {
                    [a.insert(target, id), b]
                } else {
                    [a, b.insert(target, id)]
                };
                Node::Split { axis, ratio, kids: Box::new(kids) }
            }
            (node, _) => Node::split(node, Node::Leaf(id)),
        }
    }

    /// Removes a leaf; its sibling takes over the space.
    pub fn remove(self, id: Id) -> Option<Node> {
        match self {
            Node::Leaf(i) => (i != id).then_some(Node::Leaf(i)),
            Node::Split { axis, ratio, kids } => {
                let [a, b] = *kids;
                match (a.remove(id), b.remove(id)) {
                    (Some(a), Some(b)) => {
                        Some(Node::Split { axis, ratio, kids: Box::new([a, b]) })
                    }
                    (a, b) => a.or(b),
                }
            }
        }
    }

    pub fn swap(&mut self, a: Id, b: Id) {
        match self {
            Node::Leaf(i) if *i == a => *i = b,
            Node::Leaf(i) if *i == b => *i = a,
            Node::Leaf(_) => {}
            Node::Split { kids, .. } => kids.iter_mut().for_each(|k| k.swap(a, b)),
        }
    }

    pub fn place(&self, area: Rect, gap: f32, out: &mut Vec<(Id, Rect)>) {
        match self {
            Node::Leaf(id) => out.push((*id, area)),
            Node::Split { axis, ratio, kids } => {
                let (a, b) = axis.unwrap_or(Axis::auto(area)).split(area, *ratio, gap);
                kids[0].place(a, gap, out);
                kids[1].place(b, gap, out);
            }
        }
    }

    /// Fixes every split to its current direction, so that resizing by hand
    /// cannot flip a nested one when its shape changes.
    pub fn pin(&mut self, area: Rect, gap: f32) {
        if let Node::Split { axis, ratio, kids } = self {
            let (a, b) = axis.get_or_insert(Axis::auto(area)).split(area, *ratio, gap);
            kids[0].pin(a, gap);
            kids[1].pin(b, gap);
        }
    }

    pub fn toggle_axis(&mut self, id: Id, area: Rect, gap: f32) {
        if let Node::Split { axis, ratio, kids } = self {
            let now = axis.unwrap_or(Axis::auto(area));
            if kids.iter().any(|k| matches!(k, Node::Leaf(i) if *i == id)) {
                *axis = Some(now.flipped());
                return;
            }
            let (a, b) = now.split(area, *ratio, gap);
            kids[0].toggle_axis(id, a, gap);
            kids[1].toggle_axis(id, b, gap);
        }
    }

    /// Path to the innermost split along `axis` that contains `id`. Paths list
    /// which child to enter at each step: `false` first, `true` second.
    pub fn divider_for(&self, id: Id, axis: Axis, area: Rect, gap: f32) -> Option<Vec<bool>> {
        let Node::Split { axis: own, ratio, kids } = self else { return None };
        let own = own.unwrap_or(Axis::auto(area));
        let (a, b) = own.split(area, *ratio, gap);
        let second = !kids[0].contains(id);
        if second && !kids[1].contains(id) {
            return None;
        }
        let deeper = kids[second as usize].divider_for(id, axis, if second { b } else { a }, gap);
        match deeper {
            Some(mut path) => {
                path.insert(0, second);
                Some(path)
            }
            None => (own == axis).then(Vec::new),
        }
    }

    /// Path to the split whose gap lies under a point.
    pub fn divider_at(&self, x: f32, y: f32, area: Rect, gap: f32) -> Option<Vec<bool>> {
        let Node::Split { axis, ratio, kids } = self else { return None };
        let axis = axis.unwrap_or(Axis::auto(area));
        let (a, b) = axis.split(area, *ratio, gap);
        let (at, from, to) = match axis {
            Axis::Columns => (x, a.x + a.w, b.x),
            Axis::Rows => (y, a.y + a.h, b.y),
        };
        // Two pixels of slack so thin gaps can still be grabbed.
        if at >= from - 2.0 && at <= to + 2.0 {
            return Some(Vec::new());
        }
        let second = at > to;
        let mut path =
            kids[second as usize].divider_at(x, y, if second { b } else { a }, gap)?;
        path.insert(0, second);
        Some(path)
    }

    /// The ratio, area and axis of the split at the end of `path`.
    pub fn split_at(
        &mut self,
        path: &[bool],
        area: Rect,
        gap: f32,
    ) -> Option<(&mut f32, Rect, Axis)> {
        let Node::Split { axis, ratio, kids } = self else { return None };
        let axis = axis.unwrap_or(Axis::auto(area));
        let Some((&second, rest)) = path.split_first() else {
            return Some((ratio, area, axis));
        };
        let (a, b) = axis.split(area, *ratio, gap);
        kids[second as usize].split_at(rest, if second { b } else { a }, gap)
    }
}
