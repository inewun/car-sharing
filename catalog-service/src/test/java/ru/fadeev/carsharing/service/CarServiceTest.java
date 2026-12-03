package ru.fadeev.carsharing.service;

import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.mockito.InjectMocks;
import org.mockito.Mock;
import org.mockito.junit.jupiter.MockitoExtension;
import ru.fadeev.carsharing.exception.TariffNotFoundException;
import ru.fadeev.carsharing.repository.CarClassRepository;
import ru.fadeev.carsharing.repository.CarRepository;
import ru.fadeev.carsharing.repository.TariffRepository;

import java.util.List;
import java.util.Optional;

import static org.junit.jupiter.api.Assertions.*;
import static org.mockito.Mockito.when;

@ExtendWith(MockitoExtension.class)
class CarServiceTest {

    @Mock
    private CarRepository carRepository;
    @Mock
    private TariffRepository tariffRepository;

    @Mock
    private CarClassRepository carClassRepository;

    @InjectMocks
    private CarService carservice;

    // Тест на пустоту - в базе нет машин
    @Test
    void getCars_ReturnEmptyList_WhenDBEmpty() {
        when(carRepository.findByDeletedAtIsNull()).thenReturn(List.of());

        var result = carservice.getCars(null);

        assertNotNull(result);
        assertTrue(result.isEmpty());
    }

    // Негативный сценарий - нет тарифа для класса
    @Test
    void getTariffs_TrhowExeption_WhenTariffNotFound() {
        when(tariffRepository.findByCarClassCarClassId(100L)).thenReturn(Optional.empty());

        assertThrows(TariffNotFoundException.class, () -> carservice.getTariffs(100L));
    }
}