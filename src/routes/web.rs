use laravel::prelude::*;

use crate::http::handlers::{descriptions, welcome};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);
    route.get("/describe", descriptions::create);

    route.fallback(async || laravel::abort(404));
}
