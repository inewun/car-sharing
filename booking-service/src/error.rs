use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

pub enum AppError {
    CarNotFound,
    CarNotAvailable,
    CarAlreadyBooked,
    ActiveBookingExists,
    BookingNotFound,
    BookingNotActive,
    Unauthorized,
    UserNotFound,
    CatalogUnavailable,
    Internal,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            AppError::CarNotFound => (StatusCode::NOT_FOUND, "car_not_found", "Машина не найдена"),
            AppError::CarNotAvailable => (
                StatusCode::CONFLICT,
                "car_not_available",
                "Машина недоступна для бронирования",
            ),
            AppError::CarAlreadyBooked => (
                StatusCode::CONFLICT,
                "car_already_booked",
                "Машина уже занята",
            ),
            AppError::ActiveBookingExists => (
                StatusCode::CONFLICT,
                "active_booking_exists",
                "У клиента есть активная поездка",
            ),
            AppError::BookingNotFound => (
                StatusCode::NOT_FOUND,
                "booking_not_found",
                "Поездка не найдена",
            ),
            AppError::BookingNotActive => (
                StatusCode::CONFLICT,
                "booking_not_active",
                "Поездка уже завершена",
            ),
            AppError::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "Требуется действительный Bearer-токен",
            ),
            AppError::UserNotFound => (
                StatusCode::NOT_FOUND,
                "user_not_found",
                "Пользователь не найден",
            ),
            AppError::CatalogUnavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "catalog_unavailable",
                "Каталог машин недоступен",
            ),
            AppError::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                "Внутренняя ошибка",
            ),
        };

        (status, Json(json!({"error": code, "message": message}))).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        tracing::error!("database error: {err}");
        AppError::Internal
    }
}

pub fn booking_conflict(err: sqlx::Error) -> AppError {
    err.as_database_error()
        .and_then(|db| conflict_for_constraint(db.constraint()))
        .unwrap_or_else(|| AppError::from(err))
}

fn conflict_for_constraint(constraint: Option<&str>) -> Option<AppError> {
    match constraint {
        Some("uq_bookings_active_car") => Some(AppError::CarAlreadyBooked),
        Some("uq_bookings_active_user") => Some(AppError::ActiveBookingExists),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ограничение на активную бронь машины означает, что машина уже занята.
    #[test]
    fn active_car_constraint_maps_to_car_conflict() {
        assert!(matches!(
            conflict_for_constraint(Some("uq_bookings_active_car")),
            Some(AppError::CarAlreadyBooked)
        ));
    }

    // Ограничение на активную бронь пользователя означает, что у него уже есть поездка.
    #[test]
    fn active_user_constraint_maps_to_user_conflict() {
        assert!(matches!(
            conflict_for_constraint(Some("uq_bookings_active_user")),
            Some(AppError::ActiveBookingExists)
        ));
    }

    // Конфликт распознаётся только по известному имени ограничения.
    #[test]
    fn unrelated_or_missing_constraint_is_not_a_booking_conflict() {
        assert!(conflict_for_constraint(Some("bookings_pkey")).is_none());
        assert!(conflict_for_constraint(None).is_none());
    }

    // Закрытый пул соединений обрабатывается как внутренняя ошибка сервиса.
    #[test]
    fn non_database_error_maps_to_internal_error() {
        assert!(matches!(
            booking_conflict(sqlx::Error::PoolClosed),
            AppError::Internal
        ));
    }
}
