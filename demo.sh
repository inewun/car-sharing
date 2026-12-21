#!/usr/bin/env bash
set -euo pipefail

catalog=http://127.0.0.1:8080/api
booking=http://127.0.0.1:8081/api
passed=0
failed=0
skipped=0
active_trip=""

summary() {
    local rc=$?
    # При прерывании освобождаем только машину из текущей демонстрации.
    if [[ -n $active_trip ]]; then
        curl -fsS --max-time 5 -X PATCH -H "Authorization: Bearer $active_token" \
            "$active_trip/finish" >/dev/null || echo "Не удалось завершить $active_trip"
    fi
    printf '\nПройдено: %d  Провалено: %d' "$passed" "$failed"
    if (( skipped )); then printf '  Пропущено: %d' "$skipped"; fi
    printf '\n'
    if (( rc == 0 && failed > 0 )); then exit 1; fi
}
trap summary EXIT

stage() {
    printf '\n%s\n' "$1"
}

# Ответ последнего запроса доступен в body и code. Пароли и JWT не печатаем.
request() {
    local method=$1 url=$2 token=${3:-} data=${4:-} raw
    local args=(-sS --max-time 10 -X "$method" -w $'\n%{http_code}')
    if [[ -n $token ]]; then args+=(-H "Authorization: Bearer $token"); fi
    if [[ -n $data ]]; then args+=(-H 'Content-Type: application/json' -d "$data"); fi
    if raw=$(curl "${args[@]}" "$url"); then
        code=${raw##*$'\n'}
        body=${raw%$'\n'*}
    else
        code="нет ответа"
        body=""
    fi
}

# Один запрос — одна проверка HTTP-кода и, при необходимости, полей JSON.
# Если для следующего шага нужны данные ответа, вызываем check с «|| exit 1».
check() {
    local title=$1 expected=$2 result=$3 filter=${4:-} actual
    if [[ $code == "$expected" ]] && { [[ -z $filter ]] || jq -e "$filter" <<<"$body" >/dev/null 2>&1; }; then
        printf '%s  HTTP %s  OK\n' "$title" "$code"
        passed=$((passed + 1))
        return 0
    fi
    failed=$((failed + 1))
    # Не выводим пароли и JWT даже при ошибке проверки.
    actual=$(jq -cr '
        if type=="array" then {count:length,first:(.[0] | {id,user_id,status,total_amount})}
        elif type=="object" then
            {error,id,user_id,car_id,status,occupied,price_per_minute,duration_minutes,total_amount}
            | with_entries(select(.value!=null))
        else type end' <<<"$body" 2>/dev/null || true)
    printf '%s  FAIL  ожидалось: HTTP %s (%s), получено: HTTP %s %s\n' \
        "$title" "$expected" "$result" "$code" "$actual"
    return 1
}

for tool in jq curl openssl; do
    command -v "$tool" >/dev/null || { echo "Для демонстрации нужен $tool" >&2; exit 1; }
done

stage "1. Регистрация и вход"
suffix=$(printf '%09d' "$((RANDOM * 30000 + RANDOM))")
password=$(openssl rand -hex 12)
for n in 1 2; do
    email="demo-$suffix-$n@example.com"
    data=$(jq -nc --arg email "$email" --arg password "$password" --arg id "$n$suffix" \
        '{email:$email,password:$password,full_name:"Демо Клиент",birth_date:"1995-01-01",phone:("+7"+$id),driver_license:$id}')

    if [[ $n == 1 ]]; then
        request POST "$catalog/users" "" "$(jq '.birth_date="2020-01-01"' <<<"$data")"
        check "Регистрация несовершеннолетнего" 400 "регистрация до 18 лет запрещена" || true
    fi

    request POST "$catalog/users" "" "$data"
    check "Регистрация клиента $n" 201 "профиль создан, пароль и хеш скрыты" \
        '(.id > 0) and (has("password")|not) and (has("password_hash")|not)' || exit 1
    users[$n]=$(jq -r .id <<<"$body")

    if [[ $n == 1 ]]; then
        request POST "$catalog/users" "" "$data"
        check "Повторная регистрация" 409 "дубликат отклонён" || true
        request POST "$catalog/users/login" "" "$(jq '{email,password:"incorrect"}' <<<"$data")"
        check "Вход с неверным паролем" 401 "доступ закрыт" || true
    fi

    request POST "$catalog/users/login" "" "$(jq '{email,password}' <<<"$data")"
    check "Вход клиента $n" 200 "выдан JWT для доступа к поездкам" \
        '.access_token | type=="string" and length>0' || exit 1
    tokens[$n]=$(jq -r .access_token <<<"$body")
done
owner=${users[1]}
first=${tokens[1]}
second=${tokens[2]}

stage "2. Каталог и выбор машины"
request GET "$catalog/classes"
check "Классы автомобилей" 200 "справочник содержит классы" 'length>0' || true
request GET "$catalog/cars"
check "Автопарк" 200 "получен список автомобилей" 'type=="array" and length>0' || exit 1
cars=$body

car=""
while read -r candidate; do
    request GET "$booking/cars/$candidate/status"
    check "Занятость машины $candidate" 200 "получен признак занятости" \
        '(.occupied | type)=="boolean"' || exit 1
    if jq -e '.occupied == false' <<<"$body" >/dev/null; then
        car=$candidate
        break
    fi
done < <(jq -r 'sort_by(.id)[] | select(.tech_status=="ok" and (.pending_maintenance|not) and .price_per_minute>0 and .deposit_amount!=null) | .id' <<<"$cars")
[[ -n $car ]] || { echo "Свободных машин с тарифом нет" >&2; exit 1; }
selected=$(jq ".[] | select(.id==$car)" <<<"$cars")
rate=$(jq -er .price_per_minute <<<"$selected")
class_id=$(jq -er .car_class_id <<<"$selected")
request GET "$catalog/cars?class_id=$class_id"
check "Фильтр по классу $class_id" 200 "в выдаче только нужный класс, выбранная машина найдена" \
    "any(.[]; .id==$car) and all(.[]; .car_class_id==$class_id)" || true

stage "3. Бронирование и ограничения"
maintenance=$(jq -r '[.[] | select(.tech_status=="maintenance")][0].id // empty' <<<"$cars")
if [[ -n $maintenance ]]; then
    request POST "$booking/bookings" "$first" "{\"car_id\":$maintenance}"
    check "Машина $maintenance на обслуживании" 409 "бронь отклонена по техническому статусу" \
        '.error=="car_not_available"' || true
else
    echo "Пропуск: в каталоге нет машин на обслуживании."
    skipped=$((skipped + 1))
fi

payload="{\"car_id\":$car}"
request POST "$booking/bookings" "" "$payload"
check "Бронь без JWT" 401 "нужна авторизация" || true
request POST "$booking/bookings" "$first" "$payload"
if [[ $code == 201 ]] && id=$(jq -er '.id | select(type=="number")' <<<"$body"); then
    trip="$booking/bookings/$id"
    active_trip=$trip
    active_token=$first
fi
check "Создание брони" 201 "поездка активна, тариф зафиксирован" \
    "(.id|type)==\"number\" and .status==\"active\" and .user_id==$owner and .car_id==$car and (.price_per_minute|tonumber)==$rate" || exit 1
jq -r '"  Бронь \(.id), клиент \(.user_id), машина \(.car_id): \(.car_brand_model) \(.car_registration_number), тариф \(.price_per_minute) руб/мин, взнос \(.deposit_amount) руб"' <<<"$body"

request GET "$booking/cars/$car/status"
check "Занятость после бронирования" 200 "машина занята" '.occupied==true' || true
request POST "$booking/bookings" "$second" "$payload"
check "Бронь занятой машины" 409 "машина уже занята" '.error=="car_already_booked"' || true
other=$(jq -r "[.[] | select(.id!=$car and .tech_status==\"ok\" and (.pending_maintenance|not) and .price_per_minute>0)][0].id // empty" <<<"$cars")
if [[ -n $other ]]; then
    request POST "$booking/bookings" "$first" "{\"car_id\":$other}"
    check "Вторая бронь клиента" 409 "вторая бронь отклонена" \
        '.error=="active_booking_exists" or .error=="car_already_booked"' || true
else
    echo "Пропуск: нет второй исправной машины с тарифом."
    skipped=$((skipped + 1))
fi

stage "4. Права доступа"
request GET "$trip" "$second"
check "Чтение чужой карточки" 404 "чужая поездка скрыта" || true
request PATCH "$trip/finish" "$second"
check "Завершение чужой поездки" 404 "второй клиент не может завершить поездку" || true
request GET "$booking/bookings?user_id=$owner" "$second"
check "Подмена ID в запросе истории" 200 "второй клиент видит только свою пустую историю" 'length==0' || true

stage "5. Завершение и расчёт стоимости"
request PATCH "$trip/finish" "$first"
if [[ $code == 200 ]]; then active_trip=""; fi
check "Завершение поездки" 200 "сумма равна тарифу за каждую начатую минуту" \
    ".id==$id and .duration_minutes>=1 and ((.total_amount|tonumber)*100|round)==(.duration_minutes*$rate*100|round)" || exit 1
amount=$(jq -er '.total_amount|tonumber' <<<"$body")
minutes=$(jq -er .duration_minutes <<<"$body")
echo "  Оплата (демо): $minutes мин * $rate руб/мин = $amount руб"
request PATCH "$trip/finish" "$first"
check "Повторное завершение" 409 "повторное начисление отклонено" '.error=="booking_not_active"' || true
request GET "$booking/cars/$car/status"
check "Освобождение машины $car" 200 "машина снова свободна" '.occupied==false' || true

stage "6. Карточка и история клиента $owner"
request GET "$trip" "$first"
check "Карточка поездки $id" 200 "поездка завершена, сумма $amount ₽" \
    ".status==\"finished\" and (.total_amount|tonumber)==$amount" || true
request GET "$booking/bookings" "$first"
check "История поездок" 200 "одна поездка владельца с верной суммой" \
    "length==1 and .[0].id==$id and .[0].user_id==$owner and (.[0].total_amount|tonumber)==$amount" || true

if [[ ${1:-} == race ]]; then
    stage "7. Параллельные запросы"
    attempt() {
        request POST "$booking/bookings" "$1" "$payload"
        printf '%s\n%s\n' "$code" "$body"
    }
    # Запускаем оба запроса до чтения ответов. У каждого клиента свой канал.
    exec 3< <(attempt "$first")
    exec 4< <(attempt "$second")
    mapfile -t reply1 <&3
    mapfile -t reply2 <&4
    exec 3<&- 4<&-

    # Для проверки всегда ставим успешный ответ первым.
    if [[ ${reply2[0]} == 201 ]]; then
        winner=2
        response=${reply2[1]}
        body=${reply1[1]}
        code="${reply2[0]} и ${reply1[0]}"
    else
        winner=1
        response=${reply1[1]}
        body=${reply2[1]}
        code="${reply1[0]} и ${reply2[0]}"
    fi
    check "Конкурентное бронирование" "201 и 409" "одна бронь создана, вторая отклонена из-за занятости" \
        '.error=="car_already_booked"' || true

    if [[ $code == "201 и "* ]]; then
        winner_id=$(jq -er .id <<<"$response")
        active_trip="$booking/bookings/$winner_id"
        active_token=${tokens[$winner]}
        echo "  Бронь $winner_id, клиент ${users[$winner]}"
        request PATCH "$active_trip/finish" "$active_token"
        if [[ $code == 200 ]]; then active_trip=""; fi
        check "Завершение поездки победителя" 200 "закрыта бронь $winner_id" ".id==$winner_id" || true
    fi
fi
