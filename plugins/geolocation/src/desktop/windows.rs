// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

//! Reads the location from Windows' location service.

use tauri::plugin::PermissionState;
use windows::{
    Devices::Geolocation::{
        GeolocationAccessStatus, Geolocator, Geoposition, PositionAccuracy,
        PositionChangedEventArgs, PositionStatus, StatusChangedEventArgs,
    },
    Foundation::{DateTime, IReference, TimeSpan, TypedEventHandler},
    Security::Authorization::AppCapabilityAccess::{AppCapability, AppCapabilityAccessStatus},
    core::h,
};

use crate::models::*;

/// How many of the 100 ns ticks Windows counts time in make a millisecond.
const TICKS_PER_MS: i64 = 10_000;
/// The milliseconds from 1601, where Windows starts counting, to the Unix epoch.
const UNIX_EPOCH_MS: i64 = 11_644_473_600_000;

pub fn current_position(options: &PositionOptions) -> crate::Result<Position> {
    let geoposition = geolocator(options)?
        .GetGeopositionAsyncWithAgeAndTimeout(
            time_span(options.maximum_age),
            time_span(options.timeout),
        )?
        .join()?;
    Ok(position(&geoposition)?)
}

/// A geolocator that reports changes until its handlers are removed.
pub struct Watcher {
    geolocator: Geolocator,
    position_changed: i64,
    status_changed: i64,
}

impl Watcher {
    pub fn start(
        options: &PositionOptions,
        on_event: impl Fn(WatchEvent) + Clone + Send + 'static,
    ) -> crate::Result<Self> {
        let geolocator = geolocator(options)?;

        let on_error = on_event.clone();
        let status_changed = geolocator.StatusChanged(&TypedEventHandler::<
            Geolocator,
            StatusChangedEventArgs,
        >::new(move |_, args| {
            if let Some(error) = status_error(args.ok()?.Status()?) {
                on_error(WatchEvent::Error(error.to_string()));
            }
            Ok(())
        }))?;
        // Windows reports the first position as soon as this handler is added.
        let position_changed = geolocator.PositionChanged(&TypedEventHandler::<
            Geolocator,
            PositionChangedEventArgs,
        >::new(move |_, args| {
            on_event(match args.ok()?.Position().and_then(|p| position(&p)) {
                Ok(position) => WatchEvent::Position(position),
                Err(error) => WatchEvent::Error(error.to_string()),
            });
            Ok(())
        }))?;

        Ok(Self {
            geolocator,
            position_changed,
            status_changed,
        })
    }

    pub fn stop(self) -> crate::Result<()> {
        self.geolocator
            .RemovePositionChanged(self.position_changed)?;
        self.geolocator.RemoveStatusChanged(self.status_changed)?;
        Ok(())
    }
}

/// Denied if location services are turned off.
pub fn check_permission() -> crate::Result<PermissionState> {
    let access = AppCapability::Create(h!("location"))?.CheckAccess()?;
    Ok(match access {
        AppCapabilityAccessStatus::Allowed => PermissionState::Granted,
        AppCapabilityAccessStatus::UserPromptRequired => PermissionState::Prompt,
        _ => PermissionState::Denied,
    })
}

pub fn request_permission() -> crate::Result<PermissionState> {
    let access = Geolocator::RequestAccessAsync()?.join()?;
    Ok(match access {
        GeolocationAccessStatus::Allowed => PermissionState::Granted,
        GeolocationAccessStatus::Denied => PermissionState::Denied,
        _ => PermissionState::Prompt,
    })
}

fn geolocator(options: &PositionOptions) -> windows::core::Result<Geolocator> {
    let geolocator = Geolocator::new()?;
    if options.enable_high_accuracy {
        geolocator.SetDesiredAccuracy(PositionAccuracy::High)?;
    }
    Ok(geolocator)
}

fn position(geoposition: &Geoposition) -> windows::core::Result<Position> {
    let coordinate = geoposition.Coordinate()?;
    let point = coordinate.Point()?.Position()?;
    let altitude_accuracy = optional(coordinate.AltitudeAccuracy());
    Ok(Position {
        timestamp: unix_ms(coordinate.Timestamp()?),
        coords: Coordinates {
            latitude: point.Latitude,
            longitude: point.Longitude,
            accuracy: coordinate.Accuracy()?,
            altitude_accuracy,
            // Without a known altitude, the point has it at 0.
            altitude: altitude_accuracy.map(|_| point.Altitude),
            speed: optional(coordinate.Speed()),
            heading: optional(coordinate.Heading()),
        },
    })
}

/// The value of a property that is null, which is an error here, or NaN when it is not known.
fn optional(value: windows::core::Result<IReference<f64>>) -> Option<f64> {
    value
        .and_then(|value| value.Value())
        .ok()
        .filter(|value| value.is_finite())
}

fn unix_ms(time: DateTime) -> u64 {
    u64::try_from(time.UniversalTime / TICKS_PER_MS - UNIX_EPOCH_MS).unwrap_or_default()
}

fn time_span(ms: u32) -> TimeSpan {
    TimeSpan {
        Duration: i64::from(ms) * TICKS_PER_MS,
    }
}

/// Why no positions will come while the geolocator has this status, if so.
fn status_error(status: PositionStatus) -> Option<&'static str> {
    match status {
        PositionStatus::Disabled => Some("Access to the location is denied."),
        PositionStatus::NotAvailable => Some("Location is not available on this device."),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_windows_time_to_unix_time() {
        let at = |ms: i64| DateTime {
            UniversalTime: (UNIX_EPOCH_MS + ms) * TICKS_PER_MS,
        };
        assert_eq!(unix_ms(at(0)), 0);
        // 2024-01-01T00:00:00Z
        assert_eq!(
            unix_ms(DateTime {
                UniversalTime: 133_485_408_000_000_000
            }),
            1_704_067_200_000
        );
        assert_eq!(unix_ms(at(-1)), 0);
    }

    #[test]
    fn converts_milliseconds_to_a_time_span() {
        assert_eq!(time_span(1).Duration, 10_000);
        assert_eq!(time_span(u32::MAX).Duration, 42_949_672_950_000);
    }

    #[test]
    fn reports_only_statuses_that_stop_positions() {
        for status in [
            PositionStatus::Ready,
            PositionStatus::Initializing,
            PositionStatus::NoData,
            PositionStatus::NotInitialized,
        ] {
            assert_eq!(status_error(status), None);
        }
        assert!(status_error(PositionStatus::Disabled).is_some());
        assert!(status_error(PositionStatus::NotAvailable).is_some());
    }
}
