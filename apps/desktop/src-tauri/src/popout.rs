//! Where the pop-out timer window opens: where it was last left, unless that spot is no longer on
//! any monitor (a second screen unplugged since), in which case it comes back to the first one.

use serde::{Deserialize, Serialize};

/// A window or monitor area in physical pixels, as Windows reports them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// `saved`, if enough of it shows on one of `monitors` to grab it; otherwise centred on the
/// first monitor (pass the primary first), shrunk to fit it.
pub fn place(saved: Rect, monitors: &[Rect]) -> Rect {
    /// Pixels of the window that must show, each way, for the mouse to get hold of it.
    const GRAB: i64 = 64;
    let overlap = |a: i32, a_len: u32, b: i32, b_len: u32| {
        let (a, b) = (i64::from(a), i64::from(b));
        (a + i64::from(a_len)).min(b + i64::from(b_len)) - a.max(b)
    };
    let grabbable = |m: &Rect| {
        overlap(saved.x, saved.width, m.x, m.width) >= GRAB.min(saved.width.into())
            && overlap(saved.y, saved.height, m.y, m.height) >= GRAB.min(saved.height.into())
    };
    let Some(first) = monitors.first() else {
        return saved;
    };
    if monitors.iter().any(grabbable) {
        return saved;
    }
    let (width, height) = (saved.width.min(first.width), saved.height.min(first.height));
    Rect {
        x: first.x + ((first.width - width) / 2) as i32,
        y: first.y + ((first.height - height) / 2) as i32,
        width,
        height,
    }
}

/// Where a window of `size` sits for a named spot, `margin` px inside the edges of `area`.
/// "free" or an unknown name gives None.
pub fn spot_at(spot: &str, size: (u32, u32), area: Rect, margin: i32) -> Option<(i32, i32)> {
    let (v, side) = spot.split_once('-')?;
    let ys = lines(area.y, area.height, size.1, margin);
    let xs = lines(area.x, area.width, size.0, margin);
    let y = match v {
        "top" => ys[0],
        "bottom" => ys[2],
        _ => return None,
    };
    let x = match side {
        "left" => xs[0],
        "center" => xs[1],
        "right" => xs[2],
        _ => return None,
    };
    Some((x, y))
}

/// Start, centre and end positions for a window of `len` along one axis of an area of `area_len`.
fn lines(start: i32, area_len: u32, len: u32, margin: i32) -> [i32; 3] {
    let free = area_len as i32 - len as i32;
    [start + margin, start + free / 2, start + free - margin]
}

/// Each axis snaps on its own to the nearest edge or centre line within `dist` px of `win`.
/// None when neither axis moved.
pub fn snap(win: Rect, area: Rect, margin: i32, dist: i32) -> Option<(i32, i32)> {
    let near = |cur: i32, cands: [i32; 3]| {
        cands
            .into_iter()
            .filter(|c| (c - cur).abs() <= dist)
            .min_by_key(|c| (c - cur).abs())
    };
    let x = near(win.x, lines(area.x, area.width, win.width, margin));
    let y = near(win.y, lines(area.y, area.height, win.height, margin));
    (x.is_some() || y.is_some()).then(|| (x.unwrap_or(win.x), y.unwrap_or(win.y)))
}

/// Where a window resized to `size` goes: its spot if it has one, else it keeps its centre and
/// top, snaps to a near spot, or is pulled fully inside `area`.
pub fn refit(
    cur: Rect,
    size: (u32, u32),
    area: Rect,
    spot: &str,
    margin: i32,
    dist: i32,
) -> (i32, i32) {
    if let Some(at) = spot_at(spot, size, area, margin) {
        return at;
    }
    let win = Rect {
        x: cur.x + (cur.width as i32 - size.0 as i32) / 2,
        y: cur.y,
        width: size.0,
        height: size.1,
    };
    let (x, y) = snap(win, area, margin, dist).unwrap_or((win.x, win.y));
    let fit =
        |p: i32, a: i32, alen: u32, len: u32| p.clamp(a, (a + alen as i32 - len as i32).max(a));
    (
        fit(x, area.x, area.width, size.0),
        fit(y, area.y, area.height, size.1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIMARY: Rect = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040,
    };
    /// A second screen to the left of the primary, so its coordinates are negative.
    const LEFT: Rect = Rect {
        x: -2560,
        y: 0,
        width: 2560,
        height: 1400,
    };

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_spot_on_a_second_monitor_is_kept() {
        let saved = rect(-1800, 300, 900, 500);
        assert_eq!(place(saved, &[PRIMARY, LEFT]), saved);
    }

    #[test]
    fn a_spot_half_off_the_edge_is_kept() {
        let saved = rect(1700, 900, 400, 300);
        assert_eq!(place(saved, &[PRIMARY]), saved);
    }

    #[test]
    fn a_spot_on_an_unplugged_monitor_comes_back_centred_on_the_first() {
        let saved = rect(-1800, 300, 900, 500);
        assert_eq!(place(saved, &[PRIMARY]), rect(510, 270, 900, 500));
    }

    #[test]
    fn a_sliver_too_small_to_grab_counts_as_off_screen() {
        let saved = rect(1910, 100, 400, 300);
        assert_eq!(place(saved, &[PRIMARY]), rect(760, 370, 400, 300));
    }

    #[test]
    fn a_window_larger_than_the_first_monitor_is_shrunk_to_fit() {
        let saved = rect(-2560, 0, 2560, 1400);
        assert_eq!(place(saved, &[PRIMARY]), PRIMARY);
    }

    #[test]
    fn settings_saved_before_the_pop_out_still_load() {
        let old: crate::Settings = serde_json::from_str(r#"{"idle_minutes": 7}"#).unwrap();
        assert_eq!((old.idle_minutes, old.timer_window), (7, None));
        let mut next = old;
        next.timer_window = Some(rect(-1800, 300, 900, 500));
        let json = serde_json::to_string(&next).unwrap();
        let back: crate::Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.timer_window, next.timer_window);
    }

    const SPOTS: [&str; 6] = [
        "top-left",
        "top-center",
        "top-right",
        "bottom-left",
        "bottom-center",
        "bottom-right",
    ];

    #[test]
    fn every_spot_lands_inside_its_area() {
        // A 200x40 window with a 10 px margin.
        for area in [PRIMARY, LEFT] {
            let (l, r) = (area.x + 10, area.x + area.width as i32 - 210);
            let c = area.x + (area.width as i32 - 200) / 2;
            let (t, b) = (area.y + 10, area.y + area.height as i32 - 50);
            let want = [(l, t), (c, t), (r, t), (l, b), (c, b), (r, b)];
            for (spot, at) in SPOTS.iter().zip(want) {
                assert_eq!(spot_at(spot, (200, 40), area, 10), Some(at), "{spot}");
            }
        }
    }

    #[test]
    fn free_and_unknown_spots_do_not_place() {
        assert_eq!(spot_at("free", (200, 40), PRIMARY, 10), None);
        assert_eq!(spot_at("middle", (200, 40), PRIMARY, 10), None);
    }

    #[test]
    fn dropping_near_a_corner_snaps_to_it() {
        // The bottom-right spot is (1710, 990); this window is 20 px off each way.
        let win = rect(1690, 970, 200, 40);
        assert_eq!(snap(win, PRIMARY, 10, 24), Some((1710, 990)));
    }

    #[test]
    fn near_the_vertical_centre_line_only_x_snaps() {
        // Centre x is 860; y 300 is far from top, middle (500) and bottom.
        let win = rect(850, 300, 200, 40);
        assert_eq!(snap(win, PRIMARY, 10, 24), Some((860, 300)));
    }

    #[test]
    fn near_the_screen_centre_both_axes_snap() {
        let win = rect(850, 490, 200, 40);
        assert_eq!(snap(win, PRIMARY, 10, 24), Some((860, 500)));
    }

    #[test]
    fn near_a_corner_snaps_to_the_named_spot() {
        let win = rect(20, 25, 200, 40);
        assert_eq!(
            snap(win, PRIMARY, 10, 24),
            spot_at("top-left", (200, 40), PRIMARY, 10)
        );
    }

    #[test]
    fn far_from_every_line_does_not_snap() {
        assert_eq!(snap(rect(300, 300, 200, 40), PRIMARY, 10, 24), None);
    }

    #[test]
    fn dropping_further_than_the_distance_does_not_snap() {
        let win = rect(1680, 960, 200, 40);
        assert_eq!(snap(win, PRIMARY, 10, 24), None);
    }

    #[test]
    fn a_fixed_spot_ignores_where_the_window_was() {
        let cur = rect(300, 300, 100, 30);
        assert_eq!(refit(cur, (200, 40), PRIMARY, "top-left", 10, 24), (10, 10));
    }

    #[test]
    fn a_growing_window_near_the_right_edge_is_pulled_inside() {
        // Centre x 1800, 400 wide: it would end at 2000, the area ends at 1920. y is far from every line.
        let cur = rect(1750, 300, 100, 30);
        assert_eq!(refit(cur, (400, 30), PRIMARY, "free", 10, 24), (1520, 300));
    }

    #[test]
    fn a_resized_window_near_a_corner_snaps_to_it() {
        let cur = rect(1700, 985, 200, 40);
        assert_eq!(refit(cur, (200, 40), PRIMARY, "free", 10, 24), (1710, 990));
    }

    #[test]
    fn no_monitor_reported_leaves_it_alone() {
        let saved = rect(-1800, 300, 900, 500);
        assert_eq!(place(saved, &[]), saved);
    }
}
