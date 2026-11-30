//! Local wall-clock time struct definition.

/// Broken-down local calendar and wall-clock time obtained from Win32 `GetLocalTime`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTimeParts {
    /// Four-digit Gregorian calendar year.
    pub year: u16,
    /// Month of the year (`1..=12`).
    pub month: u16,
    /// Day of the month (`1..=31`).
    pub day: u16,
    /// Hour of the day (`0..=23`).
    pub hour: u16,
    /// Minute of the hour (`0..=59`).
    pub minute: u16,
    /// Second of the minute (`0..=59`).
    pub second: u16,
    /// Millisecond within the second (`0..=999`).
    pub millisecond: u16,
}
