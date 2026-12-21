use axum::extract::FromRequestParts;
use axum::http::{header, request::Parts};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use serde::Deserialize;

use crate::{AppState, error::AppError};

pub struct UserId(pub i64);

#[derive(Deserialize)]
struct Claims {
    sub: String,
}

fn verify(token: &str, key: &DecodingKey) -> Result<UserId, AppError> {
    let mut rules = Validation::new(Algorithm::HS256);
    rules.set_issuer(&["catalog-service"]);
    rules.set_audience(&["booking-service"]);
    rules.set_required_spec_claims(&["sub", "exp", "iss", "aud"]);
    rules.leeway = 0;
    decode::<Claims>(token, key, &rules)
        .ok()
        .and_then(|jwt| jwt.claims.sub.parse::<i64>().ok())
        .filter(|id| *id > 0)
        .map(UserId)
        .ok_or(AppError::Unauthorized)
}

impl FromRequestParts<AppState> for UserId {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let (_, token) = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("Bearer"))
            .ok_or(AppError::Unauthorized)?;
        verify(token, &state.jwt_key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{EncodingKey, Header, encode};
    use serde_json::json;

    #[test]
    fn checks_signature_expiry_audience_and_subject() {
        let secret = [42; 32];
        let key = DecodingKey::from_secret(&secret);
        let valid = json!({"sub":"7","iss":"catalog-service","aud":"booking-service",
            "exp":chrono::Utc::now().timestamp()+3600});
        let sign = |claims: &serde_json::Value| {
            encode(
                &Header::default(),
                claims,
                &EncodingKey::from_secret(&secret),
            )
            .unwrap()
        };
        let token = sign(&valid);
        assert_eq!(verify(&token, &key).ok().unwrap().0, 7);
        assert!(verify(&token, &DecodingKey::from_secret(&[1; 32])).is_err());
        for (field, value) in [
            ("exp", json!(1)),
            ("aud", json!("other")),
            ("iss", json!("other")),
            ("sub", json!("0")),
        ] {
            let mut invalid = valid.clone();
            invalid[field] = value;
            assert!(verify(&sign(&invalid), &key).is_err());
        }
    }
}
