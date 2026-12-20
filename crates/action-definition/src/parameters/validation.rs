use unicode_segmentation::UnicodeSegmentation;

use super::ParameterKind;

/// Shared by the runtime and the editor so both enforce the same constraints
/// and the editor can localize each failure.
#[derive(Debug, thiserror::Error)]
pub enum ValidationError {
    #[error("must be at least {min}")]
    IntegerBelowMin { min: i64 },
    #[error("must be at most {max}")]
    IntegerAboveMax { max: i64 },
    #[error("must be at least {min}")]
    DecimalBelowMin { min: f64 },
    #[error("must be at most {max}")]
    DecimalAboveMax { max: f64 },
    #[error("must be a finite number")]
    DecimalNotFinite,
    #[error("must be at least {min}")]
    UnsignedIntegerBelowMin { min: u32 },
    #[error("must be at most {max}")]
    UnsignedIntegerAboveMax { max: u32 },
    #[error("must be at most {max_length} characters")]
    TextTooLong { max_length: u64 },
}

impl ParameterKind {
    pub fn validate_text(&self, value: &str) -> Result<(), ValidationError> {
        let Self::Text(settings) = self else {
            return Ok(());
        };

        if let Some(max_length) = settings.max_length {
            let length = value.graphemes(true).count() as u64;
            if length > max_length {
                return Err(ValidationError::TextTooLong { max_length });
            }
        }

        Ok(())
    }
    pub const fn validate_integer(&self, value: i64) -> Result<(), ValidationError> {
        let Self::Integer(settings) = self else {
            return Ok(());
        };

        if let Some(min) = settings.min
            && value < min
        {
            return Err(ValidationError::IntegerBelowMin { min });
        }

        if let Some(max) = settings.max
            && value > max
        {
            return Err(ValidationError::IntegerAboveMax { max });
        }

        Ok(())
    }
    pub fn validate_decimal(&self, value: f64) -> Result<(), ValidationError> {
        if !value.is_finite() {
            return Err(ValidationError::DecimalNotFinite);
        }

        let Self::Decimal(settings) = self else {
            return Ok(());
        };

        if let Some(min) = settings.min
            && value < min
        {
            return Err(ValidationError::DecimalBelowMin { min });
        }

        if let Some(max) = settings.max
            && value > max
        {
            return Err(ValidationError::DecimalAboveMax { max });
        }

        Ok(())
    }
    pub const fn validate_unsigned_integer(&self, value: u32) -> Result<(), ValidationError> {
        let Self::UnsignedInteger(settings) = self else {
            return Ok(());
        };

        if let Some(min) = settings.min
            && value < min
        {
            return Err(ValidationError::UnsignedIntegerBelowMin { min });
        }

        if let Some(max) = settings.max
            && value > max
        {
            return Err(ValidationError::UnsignedIntegerAboveMax { max });
        }

        Ok(())
    }
}
