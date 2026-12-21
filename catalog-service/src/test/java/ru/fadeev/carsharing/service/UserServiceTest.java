package ru.fadeev.carsharing.service;

import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.mockito.InjectMocks;
import org.mockito.Mock;
import org.mockito.junit.jupiter.MockitoExtension;
import org.springframework.security.crypto.password.PasswordEncoder;
import ru.fadeev.carsharing.DTO.User.UserCreateRequest;
import ru.fadeev.carsharing.DTO.User.UserIdResponse;
import ru.fadeev.carsharing.exception.TooYoungException;
import ru.fadeev.carsharing.exception.UserNotFoundException;
import ru.fadeev.carsharing.model.User;
import ru.fadeev.carsharing.repository.UserRepository;

import java.time.LocalDate;
import java.util.Optional;

import static org.junit.jupiter.api.Assertions.*;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.Mockito.*;

@ExtendWith(MockitoExtension.class)
public class UserServiceTest {

    @Mock
    private UserRepository userRepository;

    @Mock
    private PasswordEncoder passwordEncoder;

    @Mock
    private TokenService tokenService;

    @InjectMocks
    private UserService userService;

    // Позитивный тест - успешная регистрация
    @Test
    void createUser_Success() {
        UserCreateRequest req =  new UserCreateRequest();
        req.setBirthDate(LocalDate.now().minusYears(20));
        req.setPassword("secret");

        User savedUser = new User();
        savedUser.setUserId(1L);

        when(passwordEncoder.encode("secret")).thenReturn("hashed_pass");
        when(userRepository.save(any(User.class))).thenReturn(savedUser);

        var response = userService.createUser(req);

        assertNotNull(response);
        assertEquals(1L, response.getId());
        verify(passwordEncoder).encode("secret");
    }

    // Негативный - пользователь младше 18
    @Test
    void craeteUser_ThrowsException_WhenUnder18() {
        UserCreateRequest req =  new UserCreateRequest();
        req.setBirthDate(LocalDate.now().minusYears(13));

        assertThrows(TooYoungException.class, ()->userService.createUser(req));
        verify(userRepository, never()).save(any());
    }

    // Успешный поиск
    @Test
    void getuserById_Success() {
        User user = new User();
        user.setUserId(2L);
        user.setRole("client");
        user.setStatus("active");
        when(userRepository.findById(2L)).thenReturn(Optional.of(user));

        UserIdResponse response = userService.getUserById(2L);
        assertEquals(2L, response.getId());
    }

    @Test
    void getUserById_RejectsBlockedClient() {
        User user = new User();
        user.setUserId(3L);
        user.setRole("client");
        user.setStatus("blocked");
        when(userRepository.findById(3L)).thenReturn(Optional.of(user));

        assertThrows(UserNotFoundException.class, () -> userService.getUserById(3L));
    }

    // Поиск не найден
    @Test
    void getuserById_ThrowsException_WhenNotFound() {
        when(userRepository.findById(443L)).thenReturn(Optional.empty());

        assertThrows(UserNotFoundException.class, ()->userService.getUserById(443L));
    }
}
