-- Registros completados por dirección IP, para el límite de BR-005.
--
-- Cuenta por igual los registros abiertos y los hechos con token (FR-054);
-- los intentos rechazados no se anotan.

CREATE TABLE registration_attempts (
	id bigserial PRIMARY KEY,
	ip inet NOT NULL,
	completed_at timestamptz NOT NULL
);

CREATE INDEX registration_attempts_ip_completed_at_idx
	ON registration_attempts (ip, completed_at);
