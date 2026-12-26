//! Tessera's window manager.
//!
//! Pure state and geometry: it knows tiles only as numeric ids and hands back
//! rectangles. `ffi` exposes it to the browser shell as a native library.

mod ffi;
mod tree;

use tree::{Axis, Node};

pub type Id = u32;
pub const WORKSPACES: usize = 9;
const MIN_RATIO: f32 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    fn inset(self, by: f32) -> Rect {
        Rect {
            x: self.x + by,
            y: self.y + by,
            w: (self.w - 2.0 * by).max(0.0),
            h: (self.h - 2.0 * by).max(0.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dir {
    Left,
    Down,
    Up,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    /// Hyprland's default: every new tile halves the focused one.
    Dwindle,
    /// dwm's default: one master, the rest stacked beside it.
    Master,
}

pub struct Config {
    pub gap_in: f32,
    pub gap_out: f32,
    /// Drop the outer gap when a single tile fills the workspace.
    pub smart_gaps: bool,
    /// New tiles overflow to another workspace beyond this many. 0 = no limit.
    pub max_tiles: usize,
    pub layout: Layout,
    pub master_ratio: f32,
}

struct Workspace {
    root: Option<Node>,
    /// Focus order, most recent last, so the last entry is the focused tile.
    history: Vec<Id>,
    layout: Layout,
    master_ratio: f32,
    fullscreen: bool,
}

impl Workspace {
    fn ids(&self) -> Vec<Id> {
        self.root.as_ref().map(Node::leaves).unwrap_or_default()
    }
    fn focused(&self) -> Option<Id> {
        self.history.last().copied()
    }
    fn len(&self) -> usize {
        self.history.len()
    }
}

enum Grab {
    Master,
    Split(Vec<bool>),
}

pub struct Wm {
    config: Config,
    area: Rect,
    spaces: Vec<Workspace>,
    current: usize,
    previous: usize,
    grab: Option<Grab>,
}

impl Wm {
    pub fn new(config: Config) -> Wm {
        let spaces = (0..WORKSPACES)
            .map(|_| Workspace {
                root: None,
                history: Vec::new(),
                layout: config.layout,
                master_ratio: config.master_ratio,
                fullscreen: false,
            })
            .collect();
        let area = Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
        Wm { config, area, spaces, current: 0, previous: 0, grab: None }
    }

    pub fn set_area(&mut self, w: f32, h: f32) {
        self.area = Rect { x: 0.0, y: 0.0, w, h };
    }

    pub fn set_gaps(&mut self, gap_in: f32, gap_out: f32, smart_gaps: bool) {
        self.config = Config { gap_in, gap_out, smart_gaps, ..self.config };
    }

    pub fn current(&self) -> usize {
        self.current
    }

    pub fn focused(&self) -> Option<Id> {
        self.spaces[self.current].focused()
    }

    pub fn space_of(&self, id: Id) -> Option<usize> {
        self.spaces.iter().position(|s| s.history.contains(&id))
    }

    pub fn len(&self, space: usize) -> usize {
        self.spaces[space].len()
    }

    pub fn is_fullscreen(&self) -> bool {
        self.spaces[self.current].fullscreen
    }

    pub fn layout(&self) -> Layout {
        self.spaces[self.current].layout
    }

    /// 1-based position of the focused tile in its workspace, 0 if empty.
    pub fn position(&self) -> usize {
        let space = &self.spaces[self.current];
        let focused = space.focused();
        space.ids().iter().position(|&i| Some(i) == focused).map_or(0, |i| i + 1)
    }

    /// Adds a tile without focusing it and returns the workspace it landed on.
    /// `space: None` means the current one, or the next with room if it is full.
    pub fn add(&mut self, id: Id, space: Option<usize>) -> usize {
        if let Some(existing) = self.space_of(id) {
            return existing;
        }
        let index = space.unwrap_or_else(|| {
            let max = self.config.max_tiles;
            (0..WORKSPACES)
                .map(|n| (self.current + n) % WORKSPACES)
                .find(|&n| max == 0 || self.spaces[n].len() < max)
                .unwrap_or(self.current)
        });
        let target = self.spaces[index].focused();
        let space = &mut self.spaces[index];
        space.root = Some(match space.root.take() {
            Some(root) => root.insert(target, id),
            None => Node::Leaf(id),
        });
        // Oldest in the history, so opening in the background never moves focus.
        space.history.insert(0, id);
        index
    }

    /// The tile that would be focused if `id` were closed.
    pub fn successor(&self, id: Id) -> Option<Id> {
        let index = self.space_of(id)?;
        let other = |s: &Workspace| s.history.iter().rev().copied().find(|&i| i != id);
        other(&self.spaces[index]).or_else(|| other(&self.spaces[self.fallback_space(index)]))
    }

    pub fn remove(&mut self, id: Id) {
        let Some(index) = self.space_of(id) else { return };
        let space = &mut self.spaces[index];
        space.history.retain(|&i| i != id);
        space.root = space.root.take().and_then(|r| r.remove(id));
        self.grab = None;
        if space.history.is_empty() {
            space.fullscreen = false;
            if index == self.current {
                self.go(self.fallback_space(index));
            }
        }
    }

    /// Where to go when `from` runs out of tiles: the previous workspace if it
    /// has any, otherwise the nearest occupied one.
    fn fallback_space(&self, from: usize) -> usize {
        let occupied = |n: &usize| *n != from && self.spaces[*n].len() > 0;
        Some(self.previous)
            .filter(occupied)
            .or_else(|| (0..WORKSPACES).filter(occupied).min_by_key(|n| n.abs_diff(from)))
            .unwrap_or(from)
    }

    fn go(&mut self, space: usize) {
        if space != self.current {
            self.previous = self.current;
            self.current = space;
            self.grab = None;
        }
    }

    /// Focuses a tile, switching workspace if it lives on another one.
    pub fn focus(&mut self, id: Id) {
        let Some(index) = self.space_of(id) else { return };
        let history = &mut self.spaces[index].history;
        history.retain(|&i| i != id);
        history.push(id);
        self.go(index);
    }

    /// Shows a workspace and returns its focused tile, or `None` if it is empty.
    pub fn view(&mut self, space: usize) -> Option<Id> {
        self.go(space.min(WORKSPACES - 1));
        self.focused()
    }

    /// Moves the focused tile to another workspace and follows it.
    pub fn send(&mut self, space: usize) {
        let space = space.min(WORKSPACES - 1);
        let Some(id) = self.focused().filter(|_| space != self.current) else { return };
        let from = self.current;
        self.remove(id);
        self.current = from;
        self.add(id, Some(space));
        self.focus(id);
    }

    pub fn toggle_layout(&mut self) {
        let space = &mut self.spaces[self.current];
        space.layout = match space.layout {
            Layout::Dwindle => Layout::Master,
            Layout::Master => Layout::Dwindle,
        };
    }

    pub fn toggle_fullscreen(&mut self) {
        let space = &mut self.spaces[self.current];
        space.fullscreen = !space.fullscreen;
    }

    /// Flips the split holding the focused tile between columns and rows.
    pub fn toggle_split(&mut self) {
        let area = self.tiled_area();
        let gap = self.config.gap_in;
        let space = &mut self.spaces[self.current];
        if let (Some(id), Some(root)) = (space.focused(), &mut space.root) {
            root.toggle_axis(id, area, gap);
        }
    }

    /// dwm's zoom: swaps the focused tile with the first one, or with the
    /// second if it already is the first.
    pub fn promote(&mut self) {
        let space = &mut self.spaces[self.current];
        let ids = space.ids();
        if let (Some(id), [first, second, ..]) = (space.focused(), &ids[..]) {
            let other = if id == *first { *second } else { *first };
            space.root.as_mut().unwrap().swap(id, other);
        }
    }

    /// The next or previous tile in layout order, wrapping around.
    pub fn cycle(&self, step: i32) -> Option<Id> {
        let space = &self.spaces[self.current];
        let ids = space.ids();
        let at = ids.iter().position(|&i| Some(i) == space.focused())?;
        Some(ids[(at as i32 + step).rem_euclid(ids.len() as i32) as usize])
    }

    /// The closest tile in a direction. With a fullscreen tile there is
    /// nothing beside it, so directions step through the workspace instead.
    pub fn neighbour(&self, dir: Dir) -> Option<Id> {
        if self.is_fullscreen() {
            return self.cycle(if matches!(dir, Dir::Left | Dir::Up) { -1 } else { 1 });
        }
        let tiles = self.tiles();
        let focused = self.focused()?;
        let from = tiles.iter().find(|t| t.0 == focused)?.1;
        let recency = |id: Id| self.spaces[self.current].history.iter().position(|&i| i == id);
        tiles
            .iter()
            .filter(|(id, r)| {
                *id != focused
                    && match dir {
                        Dir::Left => r.x + r.w <= from.x + 0.5,
                        Dir::Right => r.x >= from.x + from.w - 0.5,
                        Dir::Up => r.y + r.h <= from.y + 0.5,
                        Dir::Down => r.y >= from.y + from.h - 0.5,
                    }
                    && match dir {
                        Dir::Left | Dir::Right => r.y < from.y + from.h && from.y < r.y + r.h,
                        Dir::Up | Dir::Down => r.x < from.x + from.w && from.x < r.x + r.w,
                    }
            })
            .min_by(|a, b| {
                let distance = |r: &Rect| match dir {
                    Dir::Left => from.x - (r.x + r.w),
                    Dir::Right => r.x - (from.x + from.w),
                    Dir::Up => from.y - (r.y + r.h),
                    Dir::Down => r.y - (from.y + from.h),
                };
                // Among equally close tiles prefer the one used last.
                (distance(&a.1).round())
                    .total_cmp(&distance(&b.1).round())
                    .then_with(|| recency(b.0).cmp(&recency(a.0)))
            })
            .map(|t| t.0)
    }

    pub fn swap(&mut self, dir: Dir) {
        if let (Some(a), Some(b)) = (self.focused(), self.neighbour(dir)) {
            self.spaces[self.current].root.as_mut().unwrap().swap(a, b);
        }
    }

    /// Pushes the divider nearest the focused tile by `step` of its split.
    pub fn resize(&mut self, dir: Dir, step: f32) {
        let delta = if matches!(dir, Dir::Left | Dir::Up) { -step } else { step };
        let axis = match dir {
            Dir::Left | Dir::Right => Axis::Columns,
            Dir::Up | Dir::Down => Axis::Rows,
        };
        let area = self.tiled_area();
        let gap = self.config.gap_in;
        let space = &mut self.spaces[self.current];
        let Some(id) = space.focused().filter(|_| !space.fullscreen) else { return };
        match (space.layout, &mut space.root) {
            (Layout::Master, _) if axis == Axis::Columns => {
                space.master_ratio = clamp_ratio(space.master_ratio + delta)
            }
            (Layout::Dwindle, Some(root)) => {
                root.pin(area, gap);
                if let Some(path) = root.divider_for(id, axis, area, gap) {
                    let ratio = root.split_at(&path, area, gap).unwrap().0;
                    *ratio = clamp_ratio(*ratio + delta);
                }
            }
            _ => {}
        }
    }

    /// Starts dragging the divider under a point. False if there is none.
    pub fn grab(&mut self, x: f32, y: f32) -> bool {
        let area = self.tiled_area();
        let gap = self.config.gap_in;
        let space = &mut self.spaces[self.current];
        let solid = space.fullscreen || space.len() < 2;
        self.grab = match (space.layout, &mut space.root) {
            _ if solid => None,
            (Layout::Master, _) => {
                let edge = area.x + (area.w - gap) * space.master_ratio;
                (x >= edge - 2.0 && x <= edge + gap + 2.0).then_some(Grab::Master)
            }
            (Layout::Dwindle, Some(root)) => {
                let path = root.divider_at(x, y, area, gap);
                if path.is_some() {
                    root.pin(area, gap);
                }
                path.map(Grab::Split)
            }
            _ => None,
        };
        self.grab.is_some()
    }

    pub fn drag(&mut self, x: f32, y: f32) {
        let area = self.tiled_area();
        let gap = self.config.gap_in;
        let space = &mut self.spaces[self.current];
        let along = |from: f32, len: f32, at: f32| {
            clamp_ratio((at - from - gap / 2.0) / (len - gap).max(1.0))
        };
        match (&self.grab, &mut space.root) {
            (Some(Grab::Master), _) => space.master_ratio = along(area.x, area.w, x),
            (Some(Grab::Split(path)), Some(root)) => {
                if let Some((ratio, rect, axis)) = root.split_at(path, area, gap) {
                    *ratio = match axis {
                        Axis::Columns => along(rect.x, rect.w, x),
                        Axis::Rows => along(rect.y, rect.h, y),
                    };
                }
            }
            _ => {}
        }
    }

    fn tiled_area(&self) -> Rect {
        let alone = self.is_fullscreen() || self.spaces[self.current].len() == 1;
        if alone && self.config.smart_gaps {
            self.area
        } else {
            self.area.inset(self.config.gap_out)
        }
    }

    /// The visible tiles of the current workspace and where they go.
    pub fn tiles(&self) -> Vec<(Id, Rect)> {
        let space = &self.spaces[self.current];
        let area = self.tiled_area();
        let gap = self.config.gap_in;
        let (Some(root), Some(focused)) = (&space.root, space.focused()) else {
            return Vec::new();
        };
        if space.fullscreen {
            return vec![(focused, area)];
        }
        match space.layout {
            Layout::Dwindle => {
                let mut out = Vec::new();
                root.place(area, gap, &mut out);
                out
            }
            Layout::Master => {
                let ids = root.leaves();
                if ids.len() == 1 {
                    return vec![(ids[0], area)];
                }
                let (master, rest) = Axis::Columns.split(area, space.master_ratio, gap);
                let n = (ids.len() - 1) as f32;
                let h = (rest.h - gap * (n - 1.0)) / n;
                let stack = ids[1..].iter().enumerate().map(|(i, &id)| {
                    (id, Rect { y: rest.y + i as f32 * (h + gap), h, ..rest })
                });
                std::iter::once((ids[0], master)).chain(stack).collect()
            }
        }
    }
}

fn clamp_ratio(r: f32) -> f32 {
    r.clamp(MIN_RATIO, 1.0 - MIN_RATIO)
}

#[cfg(test)]
mod tests;
