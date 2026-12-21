mod auth;
mod catalog;
mod error;
mod handlers;

use std::env;

use axum::Router;
use axum::routing::{get, patch, post};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

use crate::catalog::CatalogClient;
use crate::handlers::{
    car_status, create_booking, finish_booking, get_booking, health, list_bookings,
};

#[derive(Clone)]
pub(crate) struct AppState {
    pool: PgPool,
    catalog: CatalogClient,
    jwt_key: jsonwebtoken::DecodingKey,
}

impl axum::extract::FromRef<AppState> for PgPool {
    fn from_ref(state: &AppState) -> Self {
        state.pool.clone()
    }
}

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt::init();

    let secret = env::var("JWT_SECRET").expect("JWT_SECRET is required");
    assert!(secret.len() >= 32, "JWT_SECRET must be at least 32 bytes");
    let jwt_key = jsonwebtoken::DecodingKey::from_secret(secret.as_bytes());

    let database_url = env::var("BOOKING_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://booking:booking@127.0.0.1:5433/booking".to_owned());
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .expect("Failed to connect to the database");

    sqlx::migrate!()
        .run(&pool)
        .await
        .expect("Failed to migrate the booking database");

    let catalog_url =
        env::var("CATALOG_URL").unwrap_or_else(|_| "http://localhost:8080".to_owned());
    let catalog = CatalogClient::new(&catalog_url);

    let app = Router::new()
        .route("/health", get(health))
        .route("/api/bookings", post(create_booking).get(list_bookings))
        .route("/api/bookings/{id}", get(get_booking))
        .route("/api/bookings/{id}/finish", patch(finish_booking))
        .route("/api/cars/{id}/status", get(car_status))
        .with_state(AppState {
            pool,
            catalog,
            jwt_key,
        });

    let listener = tokio::net::TcpListener::bind("127.0.0.1:8081")
        .await
        .expect("Failed to occupy port 8081");

    tracing::info!("listening on {}", listener.local_addr().unwrap());

    axum::serve(listener, app).await.unwrap();
}
