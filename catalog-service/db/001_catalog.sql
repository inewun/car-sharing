BEGIN;
CREATE TABLE car_classes (
    id          bigserial   PRIMARY KEY,
    car_class   varchar(20) NOT NULL
);

CREATE UNIQUE INDEX uq_car_classes_name ON car_classes (lower(car_class));


CREATE TABLE tariffs (
    id                  bigserial       PRIMARY KEY,
    car_class_id        bigint          NOT NULL REFERENCES car_classes (id),
    deposit_amount      numeric(10, 2)  NOT NULL,
    price_per_minute    numeric(10, 2)  NOT NULL,

    CONSTRAINT chk_tariffs_deposit CHECK (deposit_amount >= 0),
    CONSTRAINT chk_tariffs_price CHECK (price_per_minute > 0)
);

CREATE UNIQUE INDEX uq_tariffs_car_class_id ON tariffs (car_class_id);


CREATE TABLE users (
    id              bigserial       PRIMARY KEY,
    email           varchar(255)    NOT NULL,
    password_hash   varchar(255)    NOT NULL,
    full_name       varchar(150)    NOT NULL,
    birth_date      date            NOT NULL,
    phone           varchar(20)     NOT NULL,
    driver_license  varchar(20)     NOT NULL,
    role            varchar(20)     NOT NULL DEFAULT 'client',
    status          varchar(20)     NOT NULL DEFAULT 'active',

    CONSTRAINT chk_users_role CHECK (role IN ('client', 'support', 'admin')),
    CONSTRAINT chk_users_status CHECK (status IN ('active', 'blocked')),
    CONSTRAINT chk_users_birth_date CHECK (birth_date <= current_date - interval '18 years')
);

CREATE UNIQUE INDEX uq_users_email ON users (lower(email));
CREATE UNIQUE INDEX uq_users_phone ON users (phone);
CREATE UNIQUE INDEX uq_users_driver_license ON users (driver_license);


-- Занятость вычисляет booking-service.
CREATE TABLE cars (
    id                  bigserial       PRIMARY KEY,
    registration_number varchar(9)      NOT NULL,
    brand_model         varchar(100)    NOT NULL,
    car_class_id        bigint          NOT NULL REFERENCES car_classes (id),
    tech_status         varchar(20)     NOT NULL DEFAULT 'ok',
    pending_maintenance boolean         NOT NULL DEFAULT false,
    mileage             integer         NOT NULL DEFAULT 0,
    latitude            numeric(9, 6)   NOT NULL,
    longitude           numeric(9, 6)   NOT NULL,
    location_updated_at timestamptz     NOT NULL DEFAULT now(),
    deleted_at          timestamptz,

    CONSTRAINT chk_cars_tech_status CHECK (tech_status IN ('ok', 'maintenance')),
    CONSTRAINT chk_cars_mileage CHECK (mileage >= 0),
    CONSTRAINT chk_cars_latitude CHECK (latitude BETWEEN -90 AND 90),
    CONSTRAINT chk_cars_longitude CHECK (longitude BETWEEN -180 AND 180)
);

CREATE UNIQUE INDEX uq_cars_registration_number
    ON cars (registration_number) WHERE deleted_at IS NULL;


-- Интервалы техстатусов для отчёта о загруженности автопарка:
-- cars.tech_status хранит только текущее значение
CREATE TABLE car_tech_status_history (
    id           bigserial   PRIMARY KEY,
    car_id       bigint      NOT NULL REFERENCES cars (id),
    tech_status  varchar(20) NOT NULL,
    started_at   timestamptz NOT NULL DEFAULT now(),
    ended_at     timestamptz,

    CONSTRAINT chk_cts_history_status CHECK (tech_status IN ('ok', 'maintenance')),
    CONSTRAINT chk_cts_history_interval CHECK (ended_at IS NULL OR ended_at >= started_at)
);

CREATE UNIQUE INDEX uq_cts_history_open
    ON car_tech_status_history (car_id) WHERE ended_at IS NULL;
CREATE INDEX idx_cts_history_car_period ON car_tech_status_history (car_id, started_at);
INSERT INTO car_classes (car_class) VALUES
    ('эконом'),
    ('комфорт'),
    ('бизнес'),
    ('спорт'),
    ('автоваз');

INSERT INTO tariffs (car_class_id, deposit_amount, price_per_minute)
SELECT cc.id, v.deposit, v.price
FROM (VALUES
    ('эконом',   500.00,  8.50),
    ('комфорт',  800.00, 12.00),
    ('бизнес',  1500.00, 20.00),
    ('спорт',   2500.00, 35.00),
    ('автоваз',  300.00,  6.00)
) AS v(class_name, deposit, price)
JOIN car_classes cc ON cc.car_class = v.class_name;

INSERT INTO cars (registration_number, brand_model, car_class_id, latitude, longitude, mileage)
SELECT v.reg, v.model, cc.id, v.lat, v.lon, v.mileage
FROM (VALUES
    ('А123АА159', 'Kia Rio',            'эконом',  58.010374, 56.229398, 45200),
    ('А456АА159', 'Hyundai Solaris',    'эконом',  58.004512, 56.237841, 38900),
    ('В789ВВ159', 'Lada Granta',        'автоваз', 58.019233, 56.215674, 72300),
    ('В012ВВ159', 'Lada Vesta',         'автоваз', 57.996845, 56.251203, 61100),
    ('С345СС159', 'Volkswagen Polo',    'комфорт', 58.013927, 56.244019, 29800),
    ('С678СС159', 'Skoda Octavia',      'комфорт', 58.025610, 56.208335, 33400),
    ('Е901ЕЕ159', 'BMW 3 series',       'бизнес',  58.007188, 56.262947, 18200),
    ('Е234ЕЕ159', 'Mercedes-Benz C200', 'бизнес',  58.016455, 56.233712, 21700),
    ('К567КК159', 'Subaru BRZ',         'спорт',   58.002901, 56.221586, 12400),
    ('К890КК159', 'Audi TT',            'спорт',   58.021374, 56.249108,  9800)
) AS v(reg, model, class_name, lat, lon, mileage)
JOIN car_classes cc ON cc.car_class = v.class_name;

UPDATE cars SET tech_status = 'maintenance' WHERE registration_number = 'В789ВВ159';

INSERT INTO car_tech_status_history (car_id, tech_status)
SELECT id, tech_status FROM cars;
COMMIT;
