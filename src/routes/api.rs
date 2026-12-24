use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::descriptions;
use crate::http::middleware::throttle_descriptions;

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));

    route
        .post("/describe", descriptions::store)
        .middleware(throttle_descriptions);
}
