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

    #[test]
    fn no_monitor_reported_leaves_it_alone() {
        let saved = rect(-1800, 300, 900, 500);
        assert_eq!(place(saved, &[]), saved);
    }
}
