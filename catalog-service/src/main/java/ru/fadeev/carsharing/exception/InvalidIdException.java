package ru.fadeev.carsharing.exception;

public class InvalidIdException extends RuntimeException {
    public InvalidIdException(String message) { super(message); }
}