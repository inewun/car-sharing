package ru.fadeev.carsharing.DTO.Tariff;

import com.fasterxml.jackson.annotation.JsonProperty;
import jakarta.validation.constraints.NotNull;
import lombok.Getter;
import lombok.Setter;
import ru.fadeev.carsharing.model.Tariff;

import java.math.BigDecimal;

/// Форма для получения данных о новом тарифе
@Getter @Setter
public class TariffCreateRequest {

    @NotNull(message="Car class id is required.")
    @JsonProperty("car_class_id")
    private Long carClassId;

    @NotNull(message="Deposit amount is required.")
    @JsonProperty("deposit_amount")
    private BigDecimal depositAmount;

    @NotNull(message="Price is required.")
    @JsonProperty("price_per_minute")
    private BigDecimal pricePerMinute;

    public Tariff toNewTariff()
    {
        Tariff tariff = new Tariff();
        tariff.setDepositAmount(this.depositAmount);
        tariff.setPricePerMinute(this.pricePerMinute);

        return tariff;
    }
}
