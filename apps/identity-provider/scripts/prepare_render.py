"""Prepara la base y los secretos del despliegue en Render (ADR-007).

Crea los roles y esquemas en la base (`provision_database.sql`), el certificado
interno y las claves, y deja en una carpeta fuera del repositorio:

    idp.env   variables secretas, para «Import from .env» del servicio identity-provider
    idp.pem   certificado interno: Secret File de identity-provider e identity-gateway
    idp.key   su clave privada: Secret File solo de identity-provider

    python scripts/prepare_render.py

Pide las dos URL de la base, que están en el panel de Render, y la del servidor de
correo. Necesita Docker. No escribe nada si algo falla y nunca reemplaza una
carpeta existente ni prepara una base que el motor ya usó: sin sus claves, los datos
cifrados no se pueden recuperar.
"""

import argparse
import base64
import getpass
import os
import pathlib
import secrets
import subprocess
import sys
import urllib.parse

CONTEXTS = (
    "client_registry",
    "key_management",
    "audit_and_security",
    "identity_and_accounts",
    "authentication",
    "authorization",
    "consent_and_grants",
)
IMAGE = "postgres:19"  # Trae psql y openssl.
TLS_NAME = "idp.internal"  # El IDP_UPSTREAM_NAME de render.yaml.
SQL = pathlib.Path(__file__).with_name("provision_database.sql")
REPOSITORY = pathlib.Path(__file__).resolve().parents[3]


def docker(arguments: list[str], variables: dict[str, str], stdin: bytes = b"") -> bytes:
    """Los valores van por el entorno: en los argumentos los vería cualquier proceso."""
    names = [part for name in variables for part in ("-e", name)]
    try:
        result = subprocess.run(
            ["docker", "run", "--rm", "-i", *names, IMAGE, *arguments],
            input=stdin,
            stdout=subprocess.PIPE,
            env={**os.environ, **variables},
        )
    except FileNotFoundError:
        sys.exit("No se encontró Docker.")
    if result.returncode != 0:
        sys.exit("Falló el paso anterior: no se escribió ningún archivo.")
    return result.stdout


def ask_url(prompt: str, schemes: tuple[str, ...]) -> urllib.parse.SplitResult:
    url = urllib.parse.urlsplit(getpass.getpass(prompt).strip())
    if url.scheme not in schemes or not url.hostname:
        sys.exit(f"La URL debe empezar por {' o '.join(f'{scheme}://' for scheme in schemes)}")
    return url


def provision(admin: urllib.parse.SplitResult, passwords: dict[str, str]) -> None:
    connection = {
        "PGHOST": admin.hostname or "",
        "PGPORT": str(admin.port or 5432),
        "PGUSER": urllib.parse.unquote(admin.username or ""),
        "PGPASSWORD": urllib.parse.unquote(admin.password or ""),
        "PGDATABASE": admin.path.lstrip("/"),
        "PGSSLMODE": "require",
    }
    # Las tablas las crea el motor al arrancar: con ellas hay claves y roles en uso.
    used = "SELECT count(*) FROM pg_tables WHERE schemaname LIKE 'idp\\_%'"
    if docker(["psql", "-qtAX", "-c", used], connection).strip() != b"0":
        sys.exit("El motor ya usó esta base: se perderían sus claves. No se cambió nada.")
    variables = dict(connection)
    for context, password in passwords.items():
        variables[f"IDP_DB_PASSWORD_{context.upper()}"] = password
    docker(["psql", "-qX", "-f", "-"], variables, SQL.read_bytes())


def certificate(days: int) -> tuple[str, str]:
    command = (
        "openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes "
        f"-days {days} -subj /CN={TLS_NAME} -addext subjectAltName=DNS:{TLS_NAME} "
        "-keyout /tmp/key -out /tmp/cert 2>/dev/null && cat /tmp/key /tmp/cert"
    )
    pem = docker(["sh", "-c", command], {}).decode()
    start = pem.index("-----BEGIN CERTIFICATE-----")
    return pem[:start], pem[start:]


def main() -> None:
    parser = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    parser.add_argument("--out", type=pathlib.Path, default=pathlib.Path.home() / ".idp-render")
    parser.add_argument("--days", type=int, default=825, help="validez del certificado interno")
    args = parser.parse_args()
    out = args.out.expanduser().resolve()
    if out.exists():
        sys.exit(f"{out} ya existe y puede tener claves en uso. Indica otra carpeta con --out.")
    if out.is_relative_to(REPOSITORY):
        sys.exit("La carpeta debe estar fuera del repositorio: va a contener secretos.")

    postgres = ("postgres", "postgresql")
    external = ask_url("External Database URL: ", postgres)
    internal = ask_url("Internal Database URL: ", postgres)
    if external.path != internal.path or external.hostname == internal.hostname:
        sys.exit("Deben ser la URL externa y la interna de la misma base.")
    smtp = ask_url("URL del servidor de correo: ", ("smtp", "smtps"))
    if smtp.scheme == "smtp" and urllib.parse.parse_qs(smtp.query).get("tls") != ["required"]:
        sys.exit("Con smtp:// la URL debe terminar en ?tls=required.")
    if smtp.username and not smtp.password:
        sys.exit("A la URL del servidor de correo le falta la contraseña.")

    passwords = {context: secrets.token_hex(24) for context in CONTEXTS}
    key, cert = certificate(args.days)
    provision(external, passwords)

    variables = {
        "IDP_KEY_MASTER_KEY": base64.b64encode(secrets.token_bytes(32)).decode(),
        "IDP_ACCOUNTS_TOTP_KEY": base64.b64encode(secrets.token_bytes(32)).decode(),
        "IDP_ADMIN_TOKEN": secrets.token_hex(32),
        "IDP_SMTP_URL": smtp.geturl(),
    }
    server = f"{internal.hostname}:{internal.port or 5432}{internal.path}"
    for context, password in passwords.items():
        variables[f"IDP_DATABASE_URL_{context.upper()}"] = (
            f"postgres://idp_{context}_app:{password}@{server}?sslmode=require"
        )

    out.mkdir(mode=0o700, parents=True)
    files = {
        "idp.env": "".join(f'{name}="{value}"\n' for name, value in variables.items()),
        "idp.key": key,
        "idp.pem": cert,
    }
    for name, content in files.items():
        path = out / name
        path.touch(mode=0o600)
        path.write_text(content, encoding="utf-8", newline="\n")
    print(f"Base preparada. Archivos en {out}:")
    print("  idp.env          identity-provider > Environment > Import from .env")
    print("  idp.pem, idp.key identity-provider > Environment > Secret Files")
    print("  idp.pem          identity-gateway  > Environment > Secret Files")
    print("Guarda una copia de la carpeta en un gestor de secretos.")
    print(f"El certificado interno vence en {args.days} días.")


if __name__ == "__main__":
    main()
