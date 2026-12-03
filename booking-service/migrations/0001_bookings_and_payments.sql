CREATE TABLE bookings (
    id                      bigserial       PRIMARY KEY,
    user_id                 bigint          NOT NULL,
    car_id                  bigint          NOT NULL,
    booking_time            timestamptz     NOT NULL DEFAULT now(),
    start_time              timestamptz,
    end_time                timestamptz,
    status                  varchar(20)     NOT NULL DEFAULT 'active',

    -- снапшоты на момент бронирования: изменение тарифа не меняет цену
    -- идущей поездки, завершение не требует обращения к cars и tariffs
    car_brand_model         varchar(100)    NOT NULL,
    car_registration_number varchar(9)      NOT NULL,
    price_per_minute        numeric(10, 2)  NOT NULL,
    deposit_amount          numeric(10, 2)  NOT NULL,

    cancelled_at            timestamptz,
    cancelled_by            bigint         ,
    cancel_reason           varchar(30),

    CONSTRAINT chk_bookings_status CHECK (status IN ('active', 'finished', 'cancelled', 'incident')),
    CONSTRAINT chk_bookings_cancel_reason CHECK (cancel_reason IS NULL OR cancel_reason IN ('timeout', 'by_client', 'by_admin', 'car_failure', 'payment_declined')),
    CONSTRAINT chk_bookings_time_order CHECK (end_time IS NULL OR start_time IS NULL OR end_time >= start_time)
);

-- incident тоже удерживает авто: поездка ещё не закрыта
CREATE UNIQUE INDEX uq_bookings_active_car ON bookings (car_id) WHERE status IN ('active', 'incident');
CREATE UNIQUE INDEX uq_bookings_active_user ON bookings (user_id) WHERE status IN ('active', 'incident');
CREATE INDEX idx_bookings_pending_start ON bookings (booking_time) WHERE status = 'active' AND start_time IS NULL;


CREATE TABLE payments (
    id                  bigserial       PRIMARY KEY,
    booking_id          bigint          NOT NULL REFERENCES bookings (id),
    deposit_amount      numeric(10, 2)  NOT NULL,
    total_amount        numeric(10, 2),
    status              varchar(20)     NOT NULL DEFAULT 'pending',
    external_payment_id varchar(64),
    last_error          varchar(255),
    created_at          timestamptz     NOT NULL DEFAULT now(),

    CONSTRAINT chk_payments_status CHECK (status IN ('pending', 'deposit_held', 'paid', 'refunded', 'cancelled', 'manual_review')),
    CONSTRAINT chk_payments_amount CHECK (deposit_amount >= 0 AND (total_amount IS NULL OR total_amount >= 0))
);

CREATE UNIQUE INDEX uq_payments_booking_id ON payments (booking_id);
-- отсекает повторную обработку при дубле колбэка от шины
CREATE UNIQUE INDEX uq_payments_external_id ON payments (external_payment_id);
CREATE INDEX idx_payments_pending ON payments (created_at) WHERE status = 'pending';

