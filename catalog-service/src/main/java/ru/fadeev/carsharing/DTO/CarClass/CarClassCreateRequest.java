package ru.fadeev.carsharing.DTO.CarClass;

import com.fasterxml.jackson.annotation.JsonProperty;
import jakarta.validation.constraints.NotBlank;
import lombok.Getter;
import lombok.Setter;
import ru.fadeev.carsharing.model.CarClass;

/// Форма для получения данных о новом классе авто
@Getter @Setter
public class CarClassCreateRequest {

    @NotBlank(message="Car class is required.")
    @JsonProperty("car_class")
    private String carClassName;

    public CarClass toNewCarClass() {
        CarClass carClass = new CarClass();
        carClass.setCarClassName(this.carClassName);
        return carClass;
    }
}
