use super::*;

fn wm(layout: Layout) -> Wm {
    let mut wm = Wm::new(Config {
        gap_in: 10.0,
        gap_out: 20.0,
        smart_gaps: true,
        max_tiles: 6,
        layout,
        master_ratio: 0.5,
    });
    wm.set_area(1050.0, 650.0);
    wm
}

/// Opens tiles the way the browser does: add, then focus.
fn open(wm: &mut Wm, ids: impl IntoIterator<Item = Id>) {
    for id in ids {
        wm.add(id, None);
        wm.focus(id);
    }
}

fn rect(wm: &Wm, id: Id) -> Rect {
    wm.tiles().into_iter().find(|t| t.0 == id).expect("tile not visible").1
}

fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

#[test]
fn dwindle_spirals_into_the_focused_tile() {
    let mut wm = wm(Layout::Dwindle);
    open(&mut wm, [1]);
    assert_eq!(rect(&wm, 1), r(0.0, 0.0, 1050.0, 650.0), "a lone tile has no gaps");
    open(&mut wm, [2, 3]);
    assert_eq!(rect(&wm, 1), r(20.0, 20.0, 500.0, 610.0));
    assert_eq!(rect(&wm, 2), r(530.0, 20.0, 500.0, 300.0));
    assert_eq!(rect(&wm, 3), r(530.0, 330.0, 500.0, 300.0));
}

#[test]
fn master_stacks_the_rest() {
    let mut wm = wm(Layout::Master);
    open(&mut wm, [1, 2, 3]);
    assert_eq!(rect(&wm, 1), r(20.0, 20.0, 500.0, 610.0));
    assert_eq!(rect(&wm, 3), r(530.0, 330.0, 500.0, 300.0));
    wm.promote();
    assert_eq!(rect(&wm, 3), r(20.0, 20.0, 500.0, 610.0), "promoted to master");
}

#[test]
fn tiles_never_overlap_and_stay_inside() {
    for layout in [Layout::Dwindle, Layout::Master] {
        let mut wm = wm(layout);
        for id in 1..=6 {
            open(&mut wm, [id]);
            wm.resize(Dir::Right, 0.07);
            wm.resize(Dir::Up, 0.05);
            let tiles = wm.tiles();
            assert_eq!(tiles.len(), id as usize);
            for (i, (_, a)) in tiles.iter().enumerate() {
                assert!(a.w > 0.0 && a.h > 0.0);
                assert!(a.x >= 0.0 && a.x + a.w <= 1050.01 && a.y + a.h <= 650.01);
                for (_, b) in &tiles[i + 1..] {
                    let apart = a.x + a.w <= b.x
                        || b.x + b.w <= a.x
                        || a.y + a.h <= b.y
                        || b.y + b.h <= a.y;
                    assert!(apart, "{layout:?}: {a:?} overlaps {b:?}");
                }
            }
        }
    }
}

#[test]
fn background_tiles_do_not_take_focus() {
    let mut wm = wm(Layout::Dwindle);
    open(&mut wm, [1]);
    wm.add(2, None);
    assert_eq!(wm.focused(), Some(1));
}

#[test]
fn directional_focus_prefers_the_most_recent_neighbour() {
    let mut wm = wm(Layout::Dwindle);
    open(&mut wm, [1, 2, 3]);
    assert_eq!(wm.neighbour(Dir::Up), Some(2));
    assert_eq!(wm.neighbour(Dir::Right), None);
    assert_eq!(wm.neighbour(Dir::Left), Some(1));
    wm.focus(2);
    wm.focus(1);
    assert_eq!(wm.neighbour(Dir::Right), Some(2));
    wm.focus(3);
    wm.focus(1);
    assert_eq!(wm.neighbour(Dir::Right), Some(3));
}

#[test]
fn closing_returns_to_the_last_used_tile() {
    let mut wm = wm(Layout::Dwindle);
    open(&mut wm, [1, 2, 3]);
    wm.focus(1);
    wm.focus(3);
    assert_eq!(wm.successor(3), Some(1));
    wm.remove(3);
    assert_eq!(wm.focused(), Some(1));
    assert_eq!(rect(&wm, 2), r(530.0, 20.0, 500.0, 610.0), "the sibling takes the space");
}

#[test]
fn emptied_workspace_falls_back_to_an_occupied_one() {
    let mut wm = wm(Layout::Dwindle);
    open(&mut wm, [1]);
    assert_eq!(wm.view(4), None);
    open(&mut wm, [2]);
    assert_eq!(wm.space_of(2), Some(4));
    assert_eq!(wm.successor(2), Some(1));
    wm.remove(2);
    assert_eq!((wm.current(), wm.focused()), (0, Some(1)));
    wm.remove(1);
    assert_eq!(wm.focused(), None);
    assert!(wm.tiles().is_empty());
}

#[test]
fn send_moves_the_tile_and_follows() {
    let mut wm = wm(Layout::Dwindle);
    open(&mut wm, [1, 2]);
    wm.send(2);
    assert_eq!((wm.current(), wm.focused()), (2, Some(2)));
    assert_eq!((wm.len(0), wm.len(2)), (1, 1));
    wm.send(5);
    assert_eq!((wm.current(), wm.len(2), wm.len(5)), (5, 0, 1));
    wm.send(5);
    assert_eq!(wm.len(5), 1, "sending to the same workspace does nothing");
}

#[test]
fn a_full_workspace_overflows() {
    let mut wm = wm(Layout::Dwindle);
    open(&mut wm, 1..=6);
    assert_eq!(wm.add(7, None), 1);
    assert_eq!(wm.add(8, Some(0)), 0, "an explicit workspace ignores the limit");
}

#[test]
fn fullscreen_shows_one_tile_and_steps_through_the_rest() {
    let mut wm = wm(Layout::Dwindle);
    open(&mut wm, [1, 2, 3]);
    wm.toggle_fullscreen();
    assert_eq!(wm.tiles(), vec![(3, r(0.0, 0.0, 1050.0, 650.0))]);
    assert_eq!(wm.neighbour(Dir::Right), Some(1));
    assert_eq!(wm.neighbour(Dir::Left), Some(2));
    wm.toggle_fullscreen();
    assert_eq!(wm.tiles().len(), 3);
}

#[test]
fn swap_exchanges_places_and_keeps_focus() {
    let mut wm = wm(Layout::Dwindle);
    open(&mut wm, [1, 2]);
    let left = rect(&wm, 1);
    wm.swap(Dir::Left);
    assert_eq!(rect(&wm, 2), left);
    assert_eq!(wm.focused(), Some(2));
}

#[test]
fn toggle_split_turns_columns_into_rows() {
    let mut wm = wm(Layout::Dwindle);
    open(&mut wm, [1, 2]);
    wm.toggle_split();
    assert_eq!(rect(&wm, 1), r(20.0, 20.0, 1010.0, 300.0));
    wm.toggle_split();
    assert_eq!(rect(&wm, 1), r(20.0, 20.0, 500.0, 610.0));
}

#[test]
fn dragging_a_divider_follows_the_pointer() {
    let mut wm = wm(Layout::Dwindle);
    open(&mut wm, [1, 2, 3]);
    assert!(!wm.grab(100.0, 100.0), "inside a tile");
    assert!(wm.grab(525.0, 100.0));
    wm.drag(325.0, 100.0);
    assert_eq!(rect(&wm, 1).w, 300.0);
    assert!(wm.grab(700.0, 325.0), "the nested divider");
    wm.drag(700.0, 225.0);
    assert_eq!(rect(&wm, 2).h, 200.0);
    wm.drag(700.0, -5000.0);
    assert!(rect(&wm, 2).h > 0.0, "ratios are clamped");
}
