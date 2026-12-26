//! The C interface used by `src/shell/shell.js`, which lists these signatures too.
//!
//! One `Wm` per browser window, passed around as an opaque pointer. Tile ids
//! are non-zero, so 0 stands for "none". Workspaces are 1-based here, and 0
//! means "wherever fits".

use crate::{Config, Dir, Id, Layout, Wm, WORKSPACES};

/// A window: its manager, plus the buffer `wm_tiles` leaves results in.
pub struct Window {
    wm: Wm,
    out: Vec<i32>,
}

/// Declares exports that all start by turning the pointer back into a window.
macro_rules! exports {
    ($(fn $name:ident($w:ident $(, $arg:ident: $ty:ty)*) $(-> $ret:ty)? $body:block)*) => {$(
        /// # Safety
        /// The pointer must come from `wm_new` and not have been freed.
        #[no_mangle]
        pub unsafe extern "C" fn $name(window: *mut Window $(, $arg: $ty)*) $(-> $ret)? {
            let $w = &mut *window;
            $body
        }
    )*};
}

fn dir(n: u32) -> Dir {
    [Dir::Left, Dir::Down, Dir::Up, Dir::Right][n as usize & 3]
}

#[no_mangle]
pub extern "C" fn wm_new(
    gap_in: f32,
    gap_out: f32,
    smart_gaps: bool,
    max_tiles: u32,
    master: bool,
    master_ratio: f32,
) -> *mut Window {
    let wm = Wm::new(Config {
        gap_in,
        gap_out,
        smart_gaps,
        max_tiles: max_tiles as usize,
        layout: if master { Layout::Master } else { Layout::Dwindle },
        master_ratio: crate::clamp_ratio(master_ratio),
    });
    Box::into_raw(Box::new(Window { wm, out: Vec::new() }))
}

/// # Safety
/// The pointer must come from `wm_new` and must not be used afterwards.
#[no_mangle]
pub unsafe extern "C" fn wm_free(window: *mut Window) {
    drop(Box::from_raw(window));
}

exports! {
    fn wm_area(w, width: f32, height: f32) { w.wm.set_area(width, height) }
    fn wm_gaps(w, gap_in: f32, gap_out: f32, smart: bool) { w.wm.set_gaps(gap_in, gap_out, smart) }
    fn wm_add(w, id: Id, space: u32) -> u32 {
        let space = (space as usize).checked_sub(1).map(|s| s.min(WORKSPACES - 1));
        w.wm.add(id, space) as u32 + 1
    }
    fn wm_remove(w, id: Id) { w.wm.remove(id) }
    fn wm_successor(w, id: Id) -> Id { w.wm.successor(id).unwrap_or(0) }
    fn wm_focus(w, id: Id) { w.wm.focus(id) }
    fn wm_focused(w) -> Id { w.wm.focused().unwrap_or(0) }
    fn wm_view(w, space: u32) -> Id { w.wm.view(space.max(1) as usize - 1).unwrap_or(0) }
    fn wm_send(w, space: u32) { w.wm.send(space.max(1) as usize - 1) }
    fn wm_space_of(w, id: Id) -> u32 { w.wm.space_of(id).map_or(0, |s| s as u32 + 1) }
    fn wm_neighbour(w, d: u32) -> Id { w.wm.neighbour(dir(d)).unwrap_or(0) }
    fn wm_cycle(w, step: i32) -> Id { w.wm.cycle(step).unwrap_or(0) }
    fn wm_swap(w, d: u32) { w.wm.swap(dir(d)) }
    fn wm_resize(w, d: u32, step: f32) { w.wm.resize(dir(d), step) }
    fn wm_promote(w) { w.wm.promote() }
    fn wm_toggle_layout(w) { w.wm.toggle_layout() }
    fn wm_toggle_split(w) { w.wm.toggle_split() }
    fn wm_toggle_fullscreen(w) { w.wm.toggle_fullscreen() }
    fn wm_grab(w, x: f32, y: f32) -> bool { w.wm.grab(x, y) }
    fn wm_drag(w, x: f32, y: f32) { w.wm.drag(x, y) }

    fn wm_current(w) -> u32 { w.wm.current() as u32 + 1 }
    fn wm_len(w, space: u32) -> u32 { w.wm.len((space.max(1) as usize - 1).min(WORKSPACES - 1)) as u32 }
    fn wm_position(w) -> u32 { w.wm.position() as u32 }
    fn wm_is_fullscreen(w) -> bool { w.wm.is_fullscreen() }
    fn wm_is_master(w) -> bool { w.wm.layout() == Layout::Master }

    // Writes [count, (id, x, y, w, h)...] as i32s and returns their address.
    fn wm_tiles(w) -> *const i32 {
        let tiles = w.wm.tiles();
        w.out.clear();
        w.out.push(tiles.len() as i32);
        for (id, r) in tiles {
            // Round edges, not sizes, so neighbours never overlap or drift.
            let (x, y) = (r.x.round(), r.y.round());
            let (right, bottom) = ((r.x + r.w).round(), (r.y + r.h).round());
            w.out.extend([id as i32, x as i32, y as i32, (right - x) as i32, (bottom - y) as i32]);
        }
        w.out.as_ptr()
    }
}
