// Copyright 2021 Jonas Kruckenberg
// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

#[cfg(feature = "tray-icon")]
use crate::Tray;
use serde_repr::Deserialize_repr;
#[cfg(feature = "tray-icon")]
use tauri::Manager;
use tauri::{Monitor, PhysicalPosition, PhysicalSize, Result, Runtime, WebviewWindow, Window};

/// Well known window positions.
///
/// The `Tray*` variants require the `tray-icon` feature and only resolve once the tray icon has
/// reported its position (see `on_tray_event`); using one before that happens returns an error.
#[derive(Debug, Deserialize_repr)]
#[repr(u16)]
pub enum Position {
    /// Top left corner of the current screen.
    TopLeft = 0,
    /// Top right corner of the current screen.
    TopRight,
    /// Bottom left corner of the current screen.
    BottomLeft,
    /// Bottom right corner of the current screen.
    BottomRight,
    /// Top center of the current screen.
    TopCenter,
    /// Bottom center of the current screen.
    BottomCenter,
    /// Vertically centered on the left edge of the current screen.
    LeftCenter,
    /// Vertically centered on the right edge of the current screen.
    RightCenter,
    /// Center of the current screen.
    Center,
    /// Above the tray icon, aligning the window's left edge with the tray icon's left edge. On
    /// Windows and macOS the window moves below the icon instead when there is not enough room
    /// above.
    #[cfg(feature = "tray-icon")]
    TrayLeft,
    /// Directly below the tray icon, aligning the window's left edge with the tray icon's left
    /// edge.
    #[cfg(feature = "tray-icon")]
    TrayBottomLeft,
    /// Above the tray icon, aligning the window's left edge with the tray icon's right edge. On
    /// Windows and macOS the window moves below the icon instead when there is not enough room
    /// above.
    #[cfg(feature = "tray-icon")]
    TrayRight,
    /// Directly below the tray icon, aligning the window's left edge with the tray icon's right
    /// edge.
    #[cfg(feature = "tray-icon")]
    TrayBottomRight,
    /// Above the tray icon, horizontally centered on it. On Windows and macOS the window moves
    /// below the icon instead when there is not enough room above.
    #[cfg(feature = "tray-icon")]
    TrayCenter,
    /// Directly below the tray icon, horizontally centered on it.
    #[cfg(feature = "tray-icon")]
    TrayBottomCenter,
}

/// A [`Window`] extension that provides extra methods related to positioning.
pub trait WindowExt {
    /// Moves the [`Window`] to the given [`Position`]
    ///
    /// All (non-tray) positions are relative to the **current** screen.
    fn move_window(&self, position: Position) -> Result<()>;
    #[cfg(feature = "tray-icon")]
    /// Moves the [`Window`] to the given [`Position`] while constraining Tray Positions to the dimensions of the screen.
    ///
    /// All non-tray positions will not be constrained by this method.
    ///
    /// This method allows you to position your Tray Windows without having them
    /// cut off on the screen borders.
    fn move_window_constrained(&self, position: Position) -> Result<()>;
}

impl<R: Runtime> WindowExt for WebviewWindow<R> {
    fn move_window(&self, pos: Position) -> Result<()> {
        self.as_ref().window().move_window(pos)
    }

    #[cfg(feature = "tray-icon")]
    fn move_window_constrained(&self, position: Position) -> Result<()> {
        self.as_ref().window().move_window_constrained(position)
    }
}

impl<R: Runtime> WindowExt for Window<R> {
    #[cfg(feature = "tray-icon")]
    fn move_window_constrained(&self, position: Position) -> Result<()> {
        // Diverge to basic move_window, if the position is not a tray position
        if !is_tray_position(&position) {
            return self.move_window(position);
        }

        let tray = tray_rect(self);
        let target = tray_target_monitor(self, tray)?;
        let window_position = calculate_position(self, position, target.as_ref(), tray)?;
        let monitor = match &target {
            Some(target) => Some(target.clone()),
            None => get_monitor_for_tray_icon(self, tray)?,
        };
        if let Some(monitor) = monitor {
            let monitor_size = monitor.size();
            let monitor_position = monitor.position();
            let window_size = window_size_on(self, target.as_ref())?;

            let right_border_monitor = monitor_position.x as f64 + monitor_size.width as f64;
            let left_border_monitor = monitor_position.x as f64;
            let right_border_window = window_position.x as f64 + window_size.width as f64;
            let left_border_window = window_position.x as f64;

            let constrained_x = if left_border_window < left_border_monitor {
                left_border_monitor
            } else if right_border_window > right_border_monitor {
                right_border_monitor - window_size.width as f64
            } else {
                window_position.x as f64
            };

            let bottom_border_monitor = monitor_position.y as f64 + monitor_size.height as f64;
            let top_border_monitor = monitor_position.y as f64;
            let bottom_border_window = window_position.y as f64 + window_size.height as f64;
            let top_border_window = window_position.y as f64;

            let constrained_y = if top_border_window < top_border_monitor {
                top_border_monitor
            } else if bottom_border_window > bottom_border_monitor {
                bottom_border_monitor - window_size.height as f64
            } else {
                window_position.y as f64
            };

            set_position_on(
                self,
                PhysicalPosition::new(constrained_x, constrained_y),
                target.as_ref(),
            )?;
        } else {
            // Fallback on non constrained positioning
            self.set_position(window_position)?;
        }

        Ok(())
    }

    fn move_window(&self, pos: Position) -> Result<()> {
        #[cfg(feature = "tray-icon")]
        let tray = tray_rect(self);
        #[cfg(not(feature = "tray-icon"))]
        let tray = None;

        #[cfg(feature = "tray-icon")]
        let target = if is_tray_position(&pos) {
            tray_target_monitor(self, tray)?
        } else {
            None
        };
        #[cfg(not(feature = "tray-icon"))]
        let target = None;

        let position = calculate_position(self, pos, target.as_ref(), tray)?;
        set_position_on(self, position.cast(), target.as_ref())
    }
}

/// The tray icon's last known position and size, read once per move so that all calculations
/// use the same rect.
type TrayRect = Option<(PhysicalPosition<f64>, PhysicalSize<f64>)>;

#[cfg(feature = "tray-icon")]
fn tray_rect<R: Runtime>(window: &Window<R>) -> TrayRect {
    *window.state::<Tray>().0.lock().unwrap()
}

#[cfg(feature = "tray-icon")]
fn is_tray_position(position: &Position) -> bool {
    matches!(
        position,
        Position::TrayLeft
            | Position::TrayBottomLeft
            | Position::TrayRight
            | Position::TrayBottomRight
            | Position::TrayCenter
            | Position::TrayBottomCenter
    )
}

#[cfg(feature = "tray-icon")]
/// Retrieve the monitor, where the tray icon is located on.
fn get_monitor_for_tray_icon<R: Runtime>(
    window: &Window<R>,
    tray: TrayRect,
) -> Result<Option<Monitor>> {
    let tray_position = tray.map(|(pos, _)| pos).unwrap_or_default();

    window.monitor_from_point(tray_position.x, tray_position.y)
}

/// The monitor a tray-relative position targets, when the window has to be sized and moved in
/// that monitor's units. Only needed on macOS; `None` elsewhere.
#[cfg(feature = "tray-icon")]
fn tray_target_monitor<R: Runtime>(
    _window: &Window<R>,
    _tray: TrayRect,
) -> Result<Option<Monitor>> {
    #[cfg(target_os = "macos")]
    {
        let Some((tray_position, tray_size)) = _tray else {
            return Ok(None);
        };
        let monitors = _window.available_monitors()?;
        let current = _window.current_monitor()?;
        let geometries: Vec<_> = monitors
            .iter()
            .map(|m| MonitorGeometry {
                position: *m.position(),
                size: *m.size(),
                work_area_top: m.work_area().position.y,
            })
            .collect();
        let current = current.and_then(|current| {
            monitors.iter().position(|m| {
                m.position() == current.position()
                    && m.size() == current.size()
                    && m.scale_factor() == current.scale_factor()
            })
        });
        let index = macos_tray_monitor(&geometries, tray_position, tray_size, current);
        Ok(index.and_then(|index| monitors.into_iter().nth(index)))
    }
    #[cfg(not(target_os = "macos"))]
    Ok(None)
}

/// A monitor's physical rect and the top of its work area, as tao reports them.
#[cfg(all(feature = "tray-icon", target_os = "macos"))]
struct MonitorGeometry {
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    work_area_top: i32,
}

/// Finds the monitor the tray icon is on, as an index into `monitors`.
///
/// On macOS, tao gives each monitor a physical rect at that monitor's own scale (its origin in
/// points times its scale factor), and the tray icon's rect is in the same per-monitor units.
/// With monitors of different scales these rects can overlap, so one point can fall inside two
/// of them. `monitor_from_point` can't be used either: on macOS it compares the point against
/// the display bounds in points.
///
/// The icon's rect can be taller than the menu bar and start above the top of the screen, so
/// use its center, which sits in the menu bar. Pick the monitor whose menu bar (from the top of
/// the monitor to the top of its work area) holds the center, and if several do, the one whose
/// menu bar center is closest to it. Otherwise, for example with a hidden menu bar or a tie, pick
/// among the monitors that hold the center the one whose top edge is at the icon's top, then the
/// one whose top edge is closest above the center, then `current`, the monitor the window is on.
/// Returns `None` when nothing fits.
///
/// This is a heuristic: the tray rect does not say which monitor's scale it uses, so layouts
/// where two monitors' menu bars overlap in these units can still be told apart wrongly.
#[cfg(all(feature = "tray-icon", target_os = "macos"))]
fn macos_tray_monitor(
    monitors: &[MonitorGeometry],
    tray_position: PhysicalPosition<f64>,
    tray_size: PhysicalSize<f64>,
    current: Option<usize>,
) -> Option<usize> {
    let x = tray_position.x + tray_size.width / 2.0;
    let y = tray_position.y + tray_size.height / 2.0;
    let holds = |m: &MonitorGeometry, bottom: f64| {
        let (left, top) = (m.position.x as f64, m.position.y as f64);
        x >= left && x < left + m.size.width as f64 && y >= top && y < bottom
    };

    // The menu bars of overlapping monitors can overlap too. The icon is centered on its own
    // menu bar, so prefer the menu bar whose center is closest to the icon's.
    let distance = |m: &MonitorGeometry| (y - (m.position.y + m.work_area_top) as f64 / 2.0).abs();
    let in_menu_bar: Vec<usize> = monitors
        .iter()
        .enumerate()
        .filter(|(_, m)| holds(m, m.work_area_top as f64))
        .map(|(i, _)| i)
        .collect();
    let closest = in_menu_bar
        .iter()
        .map(|&i| distance(&monitors[i]))
        .fold(f64::INFINITY, f64::min);
    if let [index] = in_menu_bar
        .iter()
        .copied()
        .filter(|&i| distance(&monitors[i]) == closest)
        .collect::<Vec<_>>()[..]
    {
        return Some(index);
    }

    let candidates: Vec<usize> = monitors
        .iter()
        .enumerate()
        .filter(|(_, m)| holds(m, m.position.y as f64 + m.size.height as f64))
        .map(|(i, _)| i)
        .collect();
    // The icon usually starts at the top of its monitor.
    let mut at_top = candidates
        .iter()
        .copied()
        .filter(|&i| monitors[i].position.y as f64 == tray_position.y);
    if let (Some(index), None) = (at_top.next(), at_top.next()) {
        return Some(index);
    }
    let closest_top = candidates.iter().map(|&i| monitors[i].position.y).max()?;
    let closest: Vec<usize> = candidates
        .into_iter()
        .filter(|&i| monitors[i].position.y == closest_top)
        .collect();
    match closest[..] {
        [index] => Some(index),
        _ => current.filter(|current| closest.contains(current)),
    }
}

/// The window's outer size once it sits on `monitor`.
///
/// On macOS a window keeps its size in points when it moves to another monitor, so its physical
/// size changes with the scale factor. Positions on the tray's monitor must use the size the
/// window will have there, not the size it has where it is now.
fn window_size_on<R: Runtime>(
    window: &Window<R>,
    _monitor: Option<&Monitor>,
) -> Result<PhysicalSize<u32>> {
    let size = window.outer_size()?;
    #[cfg(target_os = "macos")]
    if let Some(monitor) = _monitor {
        let current_scale = window.scale_factor()?;
        let target_scale = monitor.scale_factor();
        if current_scale != target_scale {
            return Ok(size
                .to_logical::<f64>(current_scale)
                .to_physical(target_scale));
        }
    }
    Ok(size)
}

/// Moves the window to `position`, given in the physical units of `monitor`.
///
/// On macOS tao converts a physical position to points with the window's current scale factor.
/// When the target is on a monitor with another scale, the window lands in the wrong place, often
/// on the wrong monitor. Convert with the target monitor's scale instead and pass points.
fn set_position_on<R: Runtime>(
    window: &Window<R>,
    position: PhysicalPosition<f64>,
    _monitor: Option<&Monitor>,
) -> Result<()> {
    #[cfg(target_os = "macos")]
    if let Some(monitor) = _monitor {
        return window.set_position(position.to_logical::<f64>(monitor.scale_factor()));
    }
    window.set_position(position)
}

/// Calculate the top-left position of the window based on the given
/// [`Position`].
///
/// `tray_monitor` is the monitor the tray icon is on, used to size the window for the
/// tray-relative positions, and `_tray` is the tray icon's rect.
fn calculate_position<R: Runtime>(
    window: &Window<R>,
    pos: Position,
    tray_monitor: Option<&Monitor>,
    _tray: TrayRect,
) -> Result<PhysicalPosition<i32>> {
    use Position::*;

    let screen = window.current_monitor()?.ok_or_else(|| {
        tauri::Error::Io(std::io::Error::other("No monitor found for the window"))
    })?;
    // Only use the screen_position for the Tray independent positioning,
    // because a tray event may not be called on the currently active monitor.
    let screen_position = screen.position();
    let screen_size = PhysicalSize::<i32> {
        width: screen.size().width as i32,
        height: screen.size().height as i32,
    };
    let outer_size = window_size_on(window, tray_monitor)?;
    // The tray icon sits at the top of its monitor, which is not at y = 0 when that monitor is
    // below another one.
    #[cfg(all(feature = "tray-icon", target_os = "macos"))]
    let tray_monitor_top = tray_monitor.map_or(0, |m| m.position().y);
    let window_size = PhysicalSize::<i32> {
        width: outer_size.width as i32,
        height: outer_size.height as i32,
    };
    #[cfg(feature = "tray-icon")]
    let (tray_position, tray_size) = _tray
        .map(|(pos, size)| {
            (
                Some((pos.x as i32, pos.y as i32)),
                Some((size.width as i32, size.height as i32)),
            )
        })
        .unwrap_or_default();

    let physical_pos = match pos {
        TopLeft => *screen_position,
        TopRight => PhysicalPosition {
            x: screen_position.x + (screen_size.width - window_size.width),
            y: screen_position.y,
        },
        BottomLeft => PhysicalPosition {
            x: screen_position.x,
            y: screen_size.height - (window_size.height - screen_position.y),
        },
        BottomRight => PhysicalPosition {
            x: screen_position.x + (screen_size.width - window_size.width),
            y: screen_size.height - (window_size.height - screen_position.y),
        },
        TopCenter => PhysicalPosition {
            x: screen_position.x + ((screen_size.width / 2) - (window_size.width / 2)),
            y: screen_position.y,
        },
        BottomCenter => PhysicalPosition {
            x: screen_position.x + ((screen_size.width / 2) - (window_size.width / 2)),
            y: screen_size.height - (window_size.height - screen_position.y),
        },
        LeftCenter => PhysicalPosition {
            x: screen_position.x,
            y: screen_position.y + (screen_size.height / 2) - (window_size.height / 2),
        },
        RightCenter => PhysicalPosition {
            x: screen_position.x + (screen_size.width - window_size.width),
            y: screen_position.y + (screen_size.height / 2) - (window_size.height / 2),
        },
        Center => PhysicalPosition {
            x: screen_position.x + ((screen_size.width / 2) - (window_size.width / 2)),
            y: screen_position.y + (screen_size.height / 2) - (window_size.height / 2),
        },
        #[cfg(feature = "tray-icon")]
        TrayLeft => {
            if let (Some((tray_x, tray_y)), Some((_, _tray_height))) = (tray_position, tray_size) {
                let y = tray_y - window_size.height;
                // Choose y value based on the target OS
                #[cfg(target_os = "windows")]
                let y = if y < 0 { tray_y + _tray_height } else { y };

                #[cfg(target_os = "macos")]
                let y = if y < tray_monitor_top { tray_y } else { y };

                PhysicalPosition { x: tray_x, y }
            } else {
                return Err(tauri::Error::Io(std::io::Error::other(
                    "Tray position not set",
                )));
            }
        }
        #[cfg(feature = "tray-icon")]
        TrayBottomLeft => {
            if let Some((tray_x, tray_y)) = tray_position {
                PhysicalPosition {
                    x: tray_x,
                    y: tray_y,
                }
            } else {
                return Err(tauri::Error::Io(std::io::Error::other(
                    "Tray position not set",
                )));
            }
        }
        #[cfg(feature = "tray-icon")]
        TrayRight => {
            if let (Some((tray_x, tray_y)), Some((tray_width, _tray_height))) =
                (tray_position, tray_size)
            {
                let y = tray_y - window_size.height;
                // Choose y value based on the target OS
                #[cfg(target_os = "windows")]
                let y = if y < 0 { tray_y + _tray_height } else { y };

                #[cfg(target_os = "macos")]
                let y = if y < tray_monitor_top { tray_y } else { y };

                PhysicalPosition {
                    x: tray_x + tray_width,
                    y,
                }
            } else {
                return Err(tauri::Error::Io(std::io::Error::other(
                    "Tray position not set",
                )));
            }
        }
        #[cfg(feature = "tray-icon")]
        TrayBottomRight => {
            if let (Some((tray_x, tray_y)), Some((tray_width, _))) = (tray_position, tray_size) {
                PhysicalPosition {
                    x: tray_x + tray_width,
                    y: tray_y,
                }
            } else {
                return Err(tauri::Error::Io(std::io::Error::other(
                    "Tray position not set",
                )));
            }
        }
        #[cfg(feature = "tray-icon")]
        TrayCenter => {
            if let (Some((tray_x, tray_y)), Some((tray_width, _tray_height))) =
                (tray_position, tray_size)
            {
                let x = tray_x + tray_width / 2 - window_size.width / 2;
                let y = tray_y - window_size.height;
                // Choose y value based on the target OS
                #[cfg(target_os = "windows")]
                let y = if y < 0 { tray_y + _tray_height } else { y };

                #[cfg(target_os = "macos")]
                let y = if y < tray_monitor_top { tray_y } else { y };

                PhysicalPosition { x, y }
            } else {
                return Err(tauri::Error::Io(std::io::Error::other(
                    "Tray position not set",
                )));
            }
        }
        #[cfg(feature = "tray-icon")]
        TrayBottomCenter => {
            if let (Some((tray_x, tray_y)), Some((tray_width, _))) = (tray_position, tray_size) {
                PhysicalPosition {
                    x: tray_x + (tray_width / 2) - (window_size.width / 2),
                    y: tray_y,
                }
            } else {
                return Err(tauri::Error::Io(std::io::Error::other(
                    "Tray position not set",
                )));
            }
        }
    };

    Ok(physical_pos)
}

#[cfg(all(test, feature = "tray-icon", target_os = "macos"))]
mod tests {
    use super::*;

    fn monitor(x: i32, y: i32, width: u32, height: u32, menu_bar: i32) -> MonitorGeometry {
        MonitorGeometry {
            position: PhysicalPosition::new(x, y),
            size: PhysicalSize::new(width, height),
            work_area_top: y + menu_bar,
        }
    }

    fn tray(
        monitors: &[MonitorGeometry],
        (x, y, width, height): (f64, f64, f64, f64),
        current: Option<usize>,
    ) -> Option<usize> {
        macos_tray_monitor(
            monitors,
            PhysicalPosition::new(x, y),
            PhysicalSize::new(width, height),
            current,
        )
    }

    // A Retina display (scale 2) at the origin with a 1x display to its right, as tao reports
    // them. In physical units their rects overlap from x = 1728 to x = 3456.
    fn side_by_side(retina_menu_bar: i32, external_menu_bar: i32) -> [MonitorGeometry; 2] {
        [
            monitor(0, 0, 3456, 2234, retina_menu_bar),
            monitor(1728, 0, 1920, 1080, external_menu_bar),
        ]
    }

    #[test]
    fn tray_inside_one_monitor() {
        let monitors = side_by_side(66, 30);
        assert_eq!(tray(&monitors, (500.0, 0.0, 76.0, 66.0), Some(1)), Some(0));
        assert_eq!(tray(&monitors, (3610.0, 0.0, 38.0, 30.0), Some(0)), Some(1));
    }

    #[test]
    fn overlapping_monitors_are_told_apart_by_the_menu_bar() {
        let monitors = side_by_side(66, 30);
        for current in [Some(0), Some(1), None] {
            // Point 1061 on the Retina display.
            assert_eq!(tray(&monitors, (2122.0, 0.0, 76.0, 66.0), current), Some(0));
            // Point 2979 on the 1x display.
            assert_eq!(tray(&monitors, (2979.0, 0.0, 38.0, 30.0), current), Some(1));
        }
    }

    #[test]
    fn icon_taller_than_the_menu_bar() {
        // Retina main at 2056x1329 points with a 37 point menu bar, and a 4K display at 1x to
        // its right whose top is 669 points higher. The icon rects are taller than the menu bars
        // and start above the screens.
        let monitors = [
            monitor(0, 0, 4112, 2658, 74),
            monitor(2056, -669, 3840, 2160, 30),
        ];
        for current in [Some(0), Some(1), None] {
            assert_eq!(
                tray(&monitors, (2568.0, -26.0, 124.0, 130.0), current),
                Some(0)
            );
            assert_eq!(
                tray(&monitors, (5187.0, -687.0, 61.0, 65.0), current),
                Some(1)
            );
        }
    }

    #[test]
    fn hidden_menu_bar_falls_back_to_the_window_monitor() {
        let hidden = side_by_side(0, 0);
        assert_eq!(tray(&hidden, (2122.0, 0.0, 76.0, 66.0), Some(0)), Some(0));
        assert_eq!(tray(&hidden, (2122.0, 0.0, 76.0, 66.0), Some(1)), Some(1));
        assert_eq!(tray(&hidden, (2122.0, 0.0, 76.0, 66.0), None), None);
    }

    #[test]
    fn stacked_monitors_with_a_hidden_menu_bar() {
        // The 1x display below the Retina one, its top at 1117 points. Its menu bar area is
        // also inside the Retina rect.
        let stacked = [
            monitor(0, 0, 3456, 2234, 0),
            monitor(0, 1117, 1920, 1080, 0),
        ];
        assert_eq!(
            tray(&stacked, (1500.0, 1117.0, 38.0, 30.0), Some(0)),
            Some(1)
        );
        assert_eq!(tray(&stacked, (1500.0, 0.0, 76.0, 66.0), Some(1)), Some(0));
    }

    #[test]
    fn offset_tops_prefer_the_monitor_the_icon_starts_at() {
        // The 1x display 10 points lower than the Retina one.
        for (retina, external) in [(0, 0), (66, 30)] {
            let monitors = [
                monitor(0, 0, 3456, 2234, retina),
                monitor(1728, 10, 1920, 1080, external),
            ];
            for current in [Some(0), Some(1), None] {
                assert_eq!(tray(&monitors, (2122.0, 0.0, 76.0, 66.0), current), Some(0));
                assert_eq!(
                    tray(&monitors, (2979.0, 10.0, 38.0, 30.0), current),
                    Some(1)
                );
            }
        }
        // Menu bars whose centers are at the same height.
        let monitors = [
            monitor(0, 0, 3456, 2234, 66),
            monitor(1728, 18, 1920, 1080, 30),
        ];
        assert_eq!(tray(&monitors, (2122.0, 0.0, 76.0, 66.0), Some(1)), Some(0));
    }

    #[test]
    fn outside_every_monitor() {
        let monitors = side_by_side(66, 30);
        assert_eq!(tray(&monitors, (5000.0, 0.0, 38.0, 30.0), Some(0)), None);
    }
}
