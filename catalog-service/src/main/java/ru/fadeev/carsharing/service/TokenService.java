package ru.fadeev.carsharing.service;

import com.nimbusds.jose.*;
import com.nimbusds.jose.crypto.MACSigner;
import com.nimbusds.jwt.JWTClaimsSet;
import com.nimbusds.jwt.SignedJWT;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.stereotype.Service;

import java.time.Instant;
import java.util.Date;

@Service
public class TokenService {
    private final MACSigner signer;

    public TokenService(@Value("${JWT_SECRET}") String secret) throws JOSEException {
        signer = new MACSigner(secret);
    }

    public String issue(long userId) {
        Instant now = Instant.now();
        var claims = new JWTClaimsSet.Builder()
                .issuer("catalog-service")
                .audience("booking-service")
                .subject(Long.toString(userId))
                .issueTime(Date.from(now))
                .expirationTime(Date.from(now.plusSeconds(3600)))
                .build();
        var jwt = new SignedJWT(new JWSHeader(JWSAlgorithm.HS256), claims);
        try {
            jwt.sign(signer);
            return jwt.serialize();
        } catch (JOSEException ex) {
            throw new IllegalStateException("Cannot sign access token", ex);
        }
    }
}
