use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::AppState;
use crate::auth::UserId;
use crate::error::{AppError, booking_conflict};

pub async fn health(State(pool): State<PgPool>) -> (StatusCode, Json<Value>) {
    match sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&pool)
        .await
    {
        Ok(_) => (StatusCode::OK, Json(json!({"status": "ok", "db": "ok"}))),
        Err(e) => {
            tracing::error!("Database unavailable: {e}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"status": "degraded", "db": "down"})),
            )
        }
    }
}

#[derive(Deserialize)]
pub struct CreateBookingRequest {
    car_id: i64,
}

#[derive(Serialize)]
pub struct BookingResponse {
    id: i64,
    user_id: i64,
    car_id: i64,
    status: String,
    start_time: Option<DateTime<Utc>>,
    car_brand_model: String,
    car_registration_number: String,
    price_per_minute: Decimal,
    deposit_amount: Decimal,
}

pub async fn create_booking(
    State(AppState { pool, catalog, .. }): State<AppState>,
    UserId(user_id): UserId,
    Json(body): Json<CreateBookingRequest>,
) -> Result<(StatusCode, Json<BookingResponse>), AppError> {
    catalog.check_user(user_id).await?;
    let car = catalog.get_car(body.car_id).await?;
    let (price_per_minute, deposit_amount) = car.booking_tariff()?;

    let (id, status, start_time) = sqlx::query_as::<_, (i64, String, Option<DateTime<Utc>>)>(
        r#"INSERT INTO bookings (
            user_id, car_id, start_time,
            car_brand_model, car_registration_number,
            price_per_minute, deposit_amount
        )
        VALUES ($1, $2, now(), $3, $4, $5, $6)
        RETURNING id, status, start_time
        "#,
    )
    .bind(user_id)
    .bind(car.id)
    .bind(&car.brand_model)
    .bind(&car.registration_number)
    .bind(price_per_minute)
    .bind(deposit_amount)
    .fetch_one(&pool)
    .await
    .map_err(booking_conflict)?;

    Ok((
        StatusCode::CREATED,
        Json(BookingResponse {
            id,
            user_id,
            car_id: car.id,
            status,
            start_time,
            car_brand_model: car.brand_model,
            car_registration_number: car.registration_number,
            price_per_minute,
            deposit_amount,
        }),
    ))
}

#[derive(Serialize)]
pub struct FinishResponse {
    id: i64,
    car_id: i64,
    start_time: DateTime<Utc>,
    end_time: DateTime<Utc>,
    duration_minutes: i64,
    total_amount: Decimal,
}

#[derive(sqlx::FromRow)]
struct BookingToFinish {
    id: i64,
    car_id: i64,
    booking_time: DateTime<Utc>,
    start_time: Option<DateTime<Utc>>,
    status: String,
    price_per_minute: Decimal,
    deposit_amount: Decimal,
}

pub async fn finish_booking(
    State(pool): State<PgPool>,
    UserId(user_id): UserId,
    Path(booking_id): Path<i64>,
) -> Result<Json<FinishResponse>, AppError> {
    let mut tx = pool.begin().await?;

    let booking = sqlx::query_as::<_, BookingToFinish>(
        r#"
        SELECT id, car_id, booking_time, start_time, status,
            price_per_minute, deposit_amount
        FROM bookings
        WHERE id = $1 AND user_id = $2
        FOR UPDATE
        "#,
    )
    .bind(booking_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::BookingNotFound)?;

    if booking.status != "active" {
        return Err(AppError::BookingNotActive);
    }

    let start_time = booking.start_time.unwrap_or(booking.booking_time);
    let end_time = sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(&mut *tx)
        .await?;
    let (duration_minutes, total_amount) =
        calculate_charge(start_time, end_time, booking.price_per_minute);

    sqlx::query(
        r#"
        UPDATE bookings
        SET end_time = $1, status = 'finished'
        WHERE id = $2
        "#,
    )
    .bind(end_time)
    .bind(booking_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO payments (booking_id, deposit_amount, total_amount, status)
        VALUES ($1, $2, $3, 'paid')
        "#,
    )
    .bind(booking_id)
    .bind(booking.deposit_amount)
    .bind(total_amount)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(FinishResponse {
        id: booking.id,
        car_id: booking.car_id,
        start_time,
        end_time,
        duration_minutes,
        total_amount,
    }))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct BookingCard {
    id: i64,
    user_id: i64,
    car_id: i64,
    status: String,
    booking_time: DateTime<Utc>,
    start_time: Option<DateTime<Utc>>,
    end_time: Option<DateTime<Utc>>,
    car_brand_model: String,
    car_registration_number: String,
    price_per_minute: Decimal,
    deposit_amount: Decimal,
    total_amount: Option<Decimal>,
}

pub async fn get_booking(
    State(pool): State<PgPool>,
    UserId(user_id): UserId,
    Path(booking_id): Path<i64>,
) -> Result<Json<BookingCard>, AppError> {
    let card = sqlx::query_as::<_, BookingCard>(
        r#"
        SELECT b.id, b.user_id, b.car_id, b.status, b.booking_time,
               b.start_time, b.end_time,
               b.car_brand_model, b.car_registration_number,
               b.price_per_minute, b.deposit_amount,
               p.total_amount
        FROM bookings b
        LEFT JOIN payments p ON p.booking_id = b.id
        WHERE b.id = $1 AND b.user_id = $2
        "#,
    )
    .bind(booking_id)
    .bind(user_id)
    .fetch_optional(&pool)
    .await?
    .ok_or(AppError::BookingNotFound)?;

    Ok(Json(card))
}

pub async fn list_bookings(
    State(pool): State<PgPool>,
    UserId(user_id): UserId,
) -> Result<Json<Vec<BookingCard>>, AppError> {
    let cards = sqlx::query_as::<_, BookingCard>(
        r#"
        SELECT b.id, b.user_id, b.car_id, b.status, b.booking_time,
               b.start_time, b.end_time,
               b.car_brand_model, b.car_registration_number,
               b.price_per_minute, b.deposit_amount,
               p.total_amount
        FROM bookings b
        LEFT JOIN payments p ON p.booking_id = b.id
        WHERE b.user_id = $1
        ORDER BY b.booking_time DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(cards))
}

#[derive(Serialize)]
pub struct CarStatusResponse {
    car_id: i64,
    occupied: bool,
}

pub async fn car_status(
    State(AppState { pool, catalog, .. }): State<AppState>,
    Path(car_id): Path<i64>,
) -> Result<Json<CarStatusResponse>, AppError> {
    catalog.get_car(car_id).await?;

    let booking_id = sqlx::query_scalar::<_, i64>(
        r#"
        SELECT id FROM bookings
        WHERE car_id = $1 AND status IN ('active', 'incident')
        "#,
    )
    .bind(car_id)
    .fetch_optional(&pool)
    .await?;

    Ok(Json(CarStatusResponse {
        car_id,
        occupied: booking_id.is_some(),
    }))
}

fn calculate_charge(
    start_time: DateTime<Utc>,
    end_time: DateTime<Utc>,
    price_per_minute: Decimal,
) -> (i64, Decimal) {
    let elapsed = end_time - start_time;
    let whole = elapsed.num_minutes();
    let duration_minutes = (whole + i64::from(elapsed > chrono::TimeDelta::minutes(whole))).max(1);
    let total_amount = (price_per_minute * Decimal::from(duration_minutes)).round_dp(2);
    (duration_minutes, total_amount)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;

    // Минимум одна минута начисляется даже при нулевой или отрицательной длительности.
    #[test]
    fn charge_has_a_one_minute_minimum() {
        let start = DateTime::UNIX_EPOCH;
        let rate = Decimal::new(125, 2);

        for elapsed_ms in [-60_000, 0, 1, 59_999] {
            let end = start + TimeDelta::milliseconds(elapsed_ms);
            assert_eq!(calculate_charge(start, end, rate), (1, rate));
        }
    }

    // Каждая начатая минута оплачивается, включая доли секунды.
    #[test]
    fn charge_rounds_partial_seconds_up_to_minutes() {
        let start = DateTime::UNIX_EPOCH;
        let rate = Decimal::new(125, 2);

        for (elapsed_ms, expected_minutes, expected_cents) in [
            (60_000, 1, 125),
            (60_001, 2, 250),
            (60_999, 2, 250),
            (61_000, 2, 250),
            (120_000, 2, 250),
        ] {
            let end = start + TimeDelta::milliseconds(elapsed_ms);
            assert_eq!(
                calculate_charge(start, end, rate),
                (expected_minutes, Decimal::new(expected_cents, 2)),
                "elapsed milliseconds: {elapsed_ms}"
            );
        }
    }

    // До копеек округляется итоговая сумма после умножения тарифа на число минут.
    #[test]
    fn charge_rounds_the_total_after_multiplying_by_minutes() {
        let start = DateTime::UNIX_EPOCH;
        let end = start + TimeDelta::minutes(3);
        let rate = Decimal::new(1234, 3);

        assert_eq!(
            calculate_charge(start, end, rate),
            (3, Decimal::new(370, 2))
        );
    }
}
