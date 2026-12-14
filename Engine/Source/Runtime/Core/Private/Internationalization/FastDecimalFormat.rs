use super::FTextLocalizationManager;
use crate::archive::FArchive;

enum FNumber {
    Integer(i128),
    Decimal(f64),
}

pub(super) struct FNumberFormattingOptions {
    sign: bool,
    group: bool,
    rounding: u8,
    min_integer: usize,
    max_integer: usize,
    min_fraction: usize,
    max_fraction: usize,
}

impl Default for FNumberFormattingOptions {
    /// Use the native decimal formatting defaults.
    fn default() -> Self {
        Self {
            sign: false,
            group: true,
            rounding: 0,
            min_integer: 1,
            max_integer: 324,
            min_fraction: 0,
            max_fraction: 3,
        }
    }
}

impl FNumberFormattingOptions {
    /// Decode AsNumber and AsPercent histories with an optional target culture.
    pub(super) fn history(ar: &mut FArchive<'_>, percent: bool) -> Result<String, String> {
        let kind = ar.take(1).map_err(|e| format!("Number kind: {e}"))?[0];
        let bytes = ar
            .take(if kind == 2 { 4 } else { 8 })
            .map_err(|e| format!("Numeric payload: {e}"))?;
        let value = match kind {
            0 => FNumber::Integer(
                i64::from_le_bytes(
                    bytes
                        .try_into()
                        .map_err(|e| format!("Signed number: {e}"))?,
                )
                .into(),
            ),
            1 => FNumber::Integer(
                u64::from_le_bytes(
                    bytes
                        .try_into()
                        .map_err(|e| format!("Unsigned number: {e}"))?,
                )
                .into(),
            ),
            2 => FNumber::Decimal(
                f32::from_le_bytes(bytes.try_into().map_err(|e| format!("Float number: {e}"))?)
                    .into(),
            ),
            3 => FNumber::Decimal(f64::from_le_bytes(
                bytes
                    .try_into()
                    .map_err(|e| format!("Double number: {e}"))?,
            )),
            _ => return Err(format!("Unexpected number kind {kind}")),
        };
        let options = if ar.boolean().map_err(|e| format!("Number options: {e}"))? {
            Self::read(ar).map_err(|e| format!("Decimal options: {e}"))?
        } else {
            Self::default()
        };
        let culture = ar.string().map_err(|e| format!("Number culture: {e}"))?;
        let locale = if culture.is_empty() {
            FTextLocalizationManager::current().map_or("en", |m| m.culture.name.as_str())
        } else {
            &culture
        };
        options
            .format(value, percent, locale)
            .map_err(|e| format!("Format decimal: {e}"))
    }

    /// Read fixed-width digit limits before allocating any output.
    fn read(ar: &mut FArchive<'_>) -> Result<Self, String> {
        let options = Self {
            sign: ar.boolean().map_err(|e| format!("Always sign: {e}"))?,
            group: ar.boolean().map_err(|e| format!("Grouping: {e}"))?,
            rounding: ar.take(1).map_err(|e| format!("Rounding: {e}"))?[0],
            min_integer: ar
                .count("minimum integer")
                .map_err(|e| format!("Minimum digits: {e}"))?,
            max_integer: ar
                .count("maximum integer")
                .map_err(|e| format!("Maximum digits: {e}"))?,
            min_fraction: ar
                .count("minimum fraction")
                .map_err(|e| format!("Minimum decimals: {e}"))?,
            max_fraction: ar
                .count("maximum fraction")
                .map_err(|e| format!("Maximum decimals: {e}"))?,
        };
        if options.rounding > 6
            || options.min_integer > options.max_integer
            || options.min_fraction > options.max_fraction
            || options.max_fraction > 324
            || options.max_integer > 324
        {
            return Err("Invalid decimal precision or rounding mode".into());
        }
        Ok(options)
    }

    /// Round signed values at the requested precision before extracting digits.
    fn decimal(&self, value: f64) -> Result<String, String> {
        if !value.is_finite() {
            return Err("Nonfinite decimal".into());
        }
        let precision = self.max_fraction;
        let factor = 10_f64.powi(precision as i32);
        let scaled = value * factor;
        let rounded = if self.rounding == 0 || scaled.abs() >= 2_f64.powi(53) {
            value
        } else {
            let whole = match self.rounding {
                1 => scaled.round(),
                2 if scaled.fract().abs() == 0.5 => scaled.trunc(),
                2 => scaled.round(),
                3 => scaled.abs().ceil().copysign(scaled),
                4 => scaled.trunc(),
                5 => scaled.floor(),
                6 => scaled.ceil(),
                _ => return Err(format!("Unsupported rounding mode {}", self.rounding)),
            };
            whole / factor
        };
        Ok(format!("{rounded:.precision$}"))
    }

    /// Keep integer inputs exact while adding fractional padding and digit groups.
    fn format(&self, value: FNumber, percent: bool, locale: &str) -> Result<String, String> {
        let raw = match value {
            FNumber::Integer(n) => (if percent { n * 100 } else { n }).to_string(),
            FNumber::Decimal(n) => self
                .decimal(if percent { n * 100. } else { n })
                .map_err(|e| format!("Round number: {e}"))?,
        };
        let mut result = String::new();
        let unsigned = if let Some(digits) = raw.strip_prefix('-') {
            result.push('-');
            digits
        } else {
            if self.sign {
                result.push('+');
            }
            &raw
        };
        let (integer, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        let integer = &integer[integer.len().saturating_sub(self.max_integer)..];
        let integer = format!("{integer:0>width$}", width = self.min_integer);
        let language = locale.split(['-', '_']).next().unwrap_or(locale);
        let (separator, decimal) = match language {
            "fr" => ('\u{202f}', ','),
            "de" | "es" | "it" | "pt" => ('.', ','),
            _ => (',', '.'),
        };
        for (i, digit) in integer.chars().enumerate() {
            if self.group && i > 0 && (integer.len() - i).is_multiple_of(3) {
                result.push(separator);
            }
            result.push(digit);
        }
        let fraction = fraction.trim_end_matches('0');
        if !fraction.is_empty() || self.min_fraction > 0 {
            result.push(decimal);
            result.push_str(fraction);
            result.extend(std::iter::repeat_n(
                '0',
                self.min_fraction.saturating_sub(fraction.len()),
            ));
        }
        if percent {
            if matches!(language, "fr" | "de") {
                result.push('\u{a0}');
            }
            result.push('%');
        }
        Ok(result)
    }
}
