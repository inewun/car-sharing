package ru.fadeev.carsharing.service;

import org.springframework.transaction.annotation.Transactional;
import lombok.RequiredArgsConstructor;
import org.springframework.security.crypto.password.PasswordEncoder;
import org.springframework.stereotype.Service;
import ru.fadeev.carsharing.DTO.User.UserCreateRequest;
import ru.fadeev.carsharing.DTO.User.UserIdResponse;
import ru.fadeev.carsharing.DTO.User.UserResponse;
import ru.fadeev.carsharing.exception.InvalidIdException;
import ru.fadeev.carsharing.exception.TooYoungException;
import ru.fadeev.carsharing.exception.UserNotFoundException;
import ru.fadeev.carsharing.model.User;
import ru.fadeev.carsharing.repository.UserRepository;

import java.time.LocalDate;
import java.time.Period;
import java.nio.charset.StandardCharsets;
import java.util.Optional;
import ru.fadeev.carsharing.DTO.User.LoginRequest;

@Service
@RequiredArgsConstructor
public class UserService {

    private final UserRepository userRepository;
    private final PasswordEncoder passwordEncoder;

    private final TokenService tokens;

    @Transactional(readOnly = true)
    public Optional<String> login(LoginRequest request) {
        if (request.password().getBytes(StandardCharsets.UTF_8).length > 72) {
            return Optional.empty();
        }
        return userRepository.findByEmailIgnoreCase(request.email())
                .filter(User::isActiveClient)
                .filter(user -> passwordEncoder.matches(request.password(), user.getPasswordHash()))
                .map(user -> tokens.issue(user.getUserId()));
    }

    @Transactional
    public UserResponse createUser(UserCreateRequest request) {
        int age = Period.between(request.getBirthDate(), LocalDate.now()).getYears();
        if(age < 18){
            throw new TooYoungException("Age must be at least 18 years.");
        }

        User user = request.toNewUser();

        user.setPasswordHash(passwordEncoder.encode(request.getPassword()));

        user.setRole("client");
        user.setStatus("active");

        User savedUser = userRepository.save(user);

        return UserResponse.fromUser(savedUser);
    }

    @Transactional(readOnly = true)
    public UserIdResponse getUserById(Long id) {
        if (id == null || id <= 0) {
            throw new InvalidIdException("ID must be positive");
        }

        User user = userRepository.findById(id).filter(User::isActiveClient)
                .orElseThrow(() -> new UserNotFoundException("User not found"));

        return UserIdResponse.fromUser(user);
    }
}
