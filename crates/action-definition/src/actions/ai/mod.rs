use crate::{actions::SummaryFormatter, parameters::ParameterSummary};

pub mod generate_image;
pub mod generate_json;
pub mod generate_number;
pub mod generate_text;

pub use generate_image::GenerateImage;
pub use generate_json::GenerateJson;
pub use generate_number::GenerateNumber;
pub use generate_text::GenerateText;

fn summary(
    format: &SummaryFormatter<'_>,
    connection: &impl ParameterSummary,
    model: &impl ParameterSummary,
    result: &impl ParameterSummary,
) -> Option<String> {
    format.join([
        connection.parameter_summary(format),
        model.parameter_summary(format),
        format.label("summary-destination", result.parameter_summary(format)),
    ])
}
