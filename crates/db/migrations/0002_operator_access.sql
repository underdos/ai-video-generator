-- Operator access (ADR-0002, ADR-0005): one Operator, one password.

-- At most one row: the Operator's password and sign-in throttle.
CREATE TABLE operator (
    singleton BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (singleton),
    -- argon2id PHC string; the plaintext is never stored.
    password_hash TEXT NOT NULL,
    -- Wrong passwords since the last successful sign-in or lockout.
    failed_sign_ins INTEGER NOT NULL DEFAULT 0,
    -- Sign-in is refused until this time.
    locked_until TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL
);

-- Signed-in browser sessions. Only a SHA-256 of the cookie token is kept.
CREATE TABLE operator_sessions (
    token_hash BYTEA PRIMARY KEY,
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL
);
