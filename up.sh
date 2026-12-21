#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

for tool in java mvn cargo docker curl openssl; do
    command -v "$tool" >/dev/null || { echo "Не найден $tool" >&2; exit 1; }
done
for port in 8080 8081; do
    if (echo >/dev/tcp/127.0.0.1/"$port") 2>/dev/null; then
        echo "Порт $port уже используется" >&2
        exit 1
    fi
done

echo "[1/3] PostgreSQL для каталога и бронирований"
docker compose up -d --wait --wait-timeout 90

echo "[2/3] Сборка Java и Rust"
maven_args=()
cargo_args=()
if [[ ${OFFLINE:-0} == 1 ]]; then
    maven_args=(-o)
    cargo_args=(--offline)
fi
(cd catalog-service && mvn -q "${maven_args[@]}" -DskipTests package)
(cd booking-service && cargo build --locked "${cargo_args[@]}")

pids=()
cleanup() {
    trap - EXIT INT TERM
    for pid in "${pids[@]}"; do
        kill "$pid" 2>/dev/null || true
    done
    wait || true
    echo "Сервисы остановлены. Для остановки БД используйте docker compose stop"
}
trap cleanup EXIT
trap 'exit 130' INT TERM
wait_for() {
    local pid=$1 url=$2 log=$3
    for ((i=0; i<90; i++)); do
        if ! kill -0 "$pid" 2>/dev/null; then break; fi
        if curl -fs --max-time 2 "$url" >/dev/null; then return; fi
        sleep 1
    done
    echo "Сбой запуска, см. $log" >&2
    tail -n 25 "$log" >&2
    exit 1
}

echo "[3/3] Запуск сервисов"
JWT_SECRET=${JWT_SECRET:-$(openssl rand -hex 32)}
export JWT_SECRET
java -jar catalog-service/target/carsharing-0.0.1-SNAPSHOT.jar >>catalog.log 2>&1 &
pids+=("$!")
wait_for "$!" http://127.0.0.1:8080/api/cars catalog.log
booking-service/target/debug/booking-service >>booking.log 2>&1 &
pids+=("$!")
wait_for "$!" http://127.0.0.1:8081/health booking.log
unset JWT_SECRET

echo "Готово. Каталог на 8080, бронирования на 8081. Остановка — Ctrl+C."
if [[ ${1:-} == demo ]]; then ./demo.sh; else echo "В другом терминале запустите ./demo.sh"; fi
wait -n || true
echo "Один из сервисов завершился. Проверьте catalog.log и booking.log" >&2
exit 1
