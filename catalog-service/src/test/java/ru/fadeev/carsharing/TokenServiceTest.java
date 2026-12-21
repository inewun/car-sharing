package ru.fadeev.carsharing;

import com.nimbusds.jose.crypto.MACVerifier;
import com.nimbusds.jwt.SignedJWT;
import org.junit.jupiter.api.Test;
import ru.fadeev.carsharing.service.TokenService;

import static org.junit.jupiter.api.Assertions.*;

class TokenServiceTest {
    @Test
    void issuesSignedOneHourTokenForBooking() throws Exception {
        String key = "test".repeat(10);
        var token = SignedJWT.parse(new TokenService(key).issue(42));
        assertTrue(token.verify(new MACVerifier(key)));
        var claims = token.getJWTClaimsSet();
        assertEquals("42", claims.getSubject());
        assertEquals("catalog-service", claims.getIssuer());
        assertEquals(java.util.List.of("booking-service"), claims.getAudience());
        assertEquals(3600000L, claims.getExpirationTime().getTime() - claims.getIssueTime().getTime());
    }
}
