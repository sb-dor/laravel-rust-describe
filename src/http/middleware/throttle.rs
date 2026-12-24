use laravel::config::Section;
use laravel::http::middleware::Throttle;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::services::describer::DescribeConfig;

/// Keep one person from taking up the whole line.
#[middleware]
pub async fn throttle_descriptions(
    config: Section<DescribeConfig>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    Throttle::per_minute(config.per_minute)
        .bucket("describe")
        .handle(request, next)
        .await
}
