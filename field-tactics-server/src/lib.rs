use axum::{Json, Router, routing::get};
use serde_json::{Value, json};
use tower_http::{
    compression::CompressionLayer,
    cors::{Any, CorsLayer},
};

#[derive(Debug, Clone, Default)]
pub struct Config {
    /// Empty = no CORS headers, "*" = any origin, otherwise one exact origin.
    pub cors_origin: String,
}

pub fn app(config: &Config) -> Router {
    let mut router = Router::new()
        .route("/api/health", get(health))
        .route("/api/meta", get(meta))
        .layer(CompressionLayer::new());

    match config.cors_origin.as_str() {
        "" => {}
        "*" => router = router.layer(CorsLayer::new().allow_origin(Any).allow_methods(Any)),
        origin => {
            if let Ok(value) = origin.parse() {
                router = router.layer(
                    CorsLayer::new()
                        .allow_origin(tower_http::cors::AllowOrigin::exact(value))
                        .allow_methods(Any),
                );
            }
        }
    }
    router
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

async fn meta() -> Json<field_tactics_core::BuildInfo> {
    Json(field_tactics_core::build_info())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    async fn get_json(router: Router, path: &str) -> (u16, Value) {
        let response = router
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status().as_u16();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[tokio::test]
    async fn health_is_ok() {
        let (status, body) = get_json(app(&Config::default()), "/api/health").await;
        assert_eq!(status, 200);
        assert_eq!(body["status"], "ok");
    }

    #[tokio::test]
    async fn meta_reports_unconfirmed_rules() {
        let (status, body) = get_json(app(&Config::default()), "/api/meta").await;
        assert_eq!(status, 200);
        assert_eq!(body["rules_status"], "unconfirmed");
    }

    #[tokio::test]
    async fn unknown_route_is_404() {
        let (status, _) = get_json(app(&Config::default()), "/api/nope").await;
        assert_eq!(status, 404);
    }
}
