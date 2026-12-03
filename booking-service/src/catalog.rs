use std::time::Duration;

use reqwest::Client;
use rust_decimal::Decimal;
use serde::Deserialize;

use crate::error::AppError;

#[derive(Clone)]
pub(crate) struct CatalogClient {
    http: Client,
    base_url: String,
}

#[derive(Deserialize)]
pub(crate) struct CatalogCar {
    pub id: i64,
    pub brand_model: String,
    pub registration_number: String,
    tech_status: String,
    #[serde(default, with = "rust_decimal::serde::arbitrary_precision_option")]
    price_per_minute: Option<Decimal>,
    #[serde(default, with = "rust_decimal::serde::arbitrary_precision_option")]
    deposit_amount: Option<Decimal>,
}

impl CatalogCar {
    pub fn booking_tariff(&self) -> Result<(Decimal, Decimal), AppError> {
        let price_per_minute = self.price_per_minute.ok_or(AppError::CarNotFound)?;
        let deposit_amount = self.deposit_amount.ok_or(AppError::CarNotFound)?;

        if self.tech_status != "ok" {
            return Err(AppError::CarNotAvailable);
        }

        Ok((price_per_minute, deposit_amount))
    }
}

impl CatalogClient {
    pub fn new(base_url: &str) -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(3))
            .build()
            .expect("Failed to build catalog HTTP client");

        Self {
            http,
            base_url: base_url.trim_end_matches('/').to_owned(),
        }
    }

    pub async fn get_car(&self, car_id: i64) -> Result<CatalogCar, AppError> {
        let cars = self.fetch_cars().await.map_err(|err| {
            tracing::error!("Catalog request failed: {err}");
            AppError::CatalogUnavailable
        })?;

        cars.into_iter()
            .find(|car| car.id == car_id)
            .ok_or(AppError::CarNotFound)
    }

    pub async fn check_user(&self, user_id: i64) -> Result<(), AppError> {
        if user_id <= 0 {
            return Err(AppError::MissingUserId);
        }

        let response = self
            .http
            .get(format!("{}/api/users/{user_id}", self.base_url))
            .send()
            .await
            .map_err(|err| {
                tracing::error!("User lookup failed: {err}");
                AppError::CatalogUnavailable
            })?;

        match response.status() {
            reqwest::StatusCode::OK => Ok(()),
            reqwest::StatusCode::NOT_FOUND => Err(AppError::UserNotFound),
            status => {
                tracing::error!("User lookup returned HTTP {status}");
                Err(AppError::CatalogUnavailable)
            }
        }
    }

    async fn fetch_cars(&self) -> Result<Vec<CatalogCar>, reqwest::Error> {
        self.http
            .get(format!("{}/api/cars", self.base_url))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
    }
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;
    use axum::routing::get;
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;

    use super::*;

    async fn mock_catalog(
        status: StatusCode,
        body: &'static str,
    ) -> (CatalogClient, JoinHandle<()>) {
        let reply =
            get(
                move || async move { (status, [(header::CONTENT_TYPE, "application/json")], body) },
            );
        let app = Router::new()
            .route("/api/cars", reply.clone())
            .route("/api/users/2", reply);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = CatalogClient::new(&format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (client, server)
    }

    // Клиент находит машину по ID и читает числовой тариф из ответа Java.
    #[tokio::test]
    async fn finds_car_and_reads_its_tariff() {
        let (client, server) = mock_catalog(
            StatusCode::OK,
            r#"[{"id":2,"brand_model":"Kia Rio","registration_number":"A002AA","tech_status":"ok","price_per_minute":12.34,"deposit_amount":500}]"#,
        )
        .await;

        let car = client.get_car(2).await.ok().unwrap();
        assert_eq!(car.registration_number, "A002AA");
        assert_eq!(
            car.booking_tariff().ok(),
            Some((Decimal::new(1234, 2), Decimal::new(500, 0)))
        );
        assert!(matches!(
            client.get_car(1).await,
            Err(AppError::CarNotFound)
        ));
        server.abort();
    }

    // Пустой список машин даёт ту же ошибку, что и отсутствующий ID.
    #[tokio::test]
    async fn empty_catalog_returns_car_not_found() {
        let (client, server) = mock_catalog(StatusCode::OK, "[]").await;

        assert!(matches!(
            client.get_car(2).await,
            Err(AppError::CarNotFound)
        ));
        server.abort();
    }

    // Машину на обслуживании нельзя забронировать.
    #[tokio::test]
    async fn rejects_car_under_maintenance() {
        let (client, server) = mock_catalog(
            StatusCode::OK,
            r#"[{"id":2,"brand_model":"Kia Rio","registration_number":"A002AA","tech_status":"maintenance","price_per_minute":12.34,"deposit_amount":500}]"#,
        )
        .await;

        let car = client.get_car(2).await.ok().unwrap();
        assert!(matches!(
            car.booking_tariff(),
            Err(AppError::CarNotAvailable)
        ));
        server.abort();
    }

    // Машина без тарифа видна в каталоге, но создать бронь для неё нельзя.
    #[tokio::test]
    async fn rejects_booking_without_a_tariff() {
        let (client, server) = mock_catalog(
            StatusCode::OK,
            r#"[{"id":2,"brand_model":"Kia Rio","registration_number":"A002AA","tech_status":"ok","price_per_minute":null}]"#,
        )
        .await;

        let car = client.get_car(2).await.ok().unwrap();
        assert!(matches!(car.booking_tariff(), Err(AppError::CarNotFound)));
        server.abort();
    }

    // Сбой каталога и некорректный JSON возвращаются клиенту как HTTP 503.
    #[tokio::test]
    async fn returns_service_unavailable_for_catalog_errors() {
        for (status, body) in [
            (StatusCode::INTERNAL_SERVER_ERROR, "{}"),
            (StatusCode::OK, "invalid JSON"),
        ] {
            let (client, server) = mock_catalog(status, body).await;

            let Err(error) = client.get_car(2).await else {
                panic!("expected a catalog error");
            };
            let response = error.into_response();
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
            let body = axum::body::to_bytes(response.into_body(), 1024)
                .await
                .unwrap();
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
                serde_json::json!({
                    "error": "catalog_unavailable",
                    "message": "Каталог машин недоступен",
                })
            );
            server.abort();
        }
    }

    // Проверка пользователя учитывает статусы ответа Java.
    #[tokio::test]
    async fn checks_user_using_catalog_api() {
        let (client, server) = mock_catalog(StatusCode::OK, r#"{"id":2}"#).await;

        assert!(client.check_user(2).await.is_ok());
        assert!(matches!(
            client.check_user(3).await,
            Err(AppError::UserNotFound)
        ));
        server.abort();

        let (client, server) = mock_catalog(StatusCode::INTERNAL_SERVER_ERROR, "{}").await;
        assert!(matches!(
            client.check_user(2).await,
            Err(AppError::CatalogUnavailable)
        ));
        server.abort();
    }
}
