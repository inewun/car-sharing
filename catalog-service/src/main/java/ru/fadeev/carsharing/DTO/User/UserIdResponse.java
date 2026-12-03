package ru.fadeev.carsharing.DTO.User;

import lombok.Getter;
import lombok.Setter;
import ru.fadeev.carsharing.model.User;

@Getter @Setter
public class UserIdResponse {
    private Long id;

    ///  Получаем сущность из БД и готовим JSON ответ.
    public static UserIdResponse fromUser(User user) {
        UserIdResponse response = new UserIdResponse();
        response.setId(user.getUserId());
        return response;
    }
}
