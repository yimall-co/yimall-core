"""Genera la lista local de contraseñas filtradas (FR-082, OQ-002).

Lee una lista pública de contraseñas comunes ya descargada (una por línea, de la
más común a la menos común), conserva solo las que cumplen la política de
contraseñas —las demás ya se rechazan— y reescribe la lista que va dentro del
binario. Después hay que compilar de nuevo.

    python scripts/build_leaked_passwords.py lista-publica.txt --source <URL>
"""

import argparse
import datetime
import pathlib
import sys

TARGET = (
    pathlib.Path(__file__).resolve().parent.parent
    / "src/identity_and_accounts/infrastructure/leaked_passwords.txt"
)


def complies(password: str) -> bool:
    """La política de BR-010 de `authentication`."""
    return (
        8 <= len(password) <= 64
        and any(c.isupper() for c in password)
        and any(c.islower() for c in password)
        and any(c.isdigit() for c in password)
        and any(not c.isalnum() and not c.isspace() for c in password)
        # Las líneas con `#` inicial son comentarios y los extremos se recortan.
        and not password.startswith("#")
        and password == password.strip()
        and password.isascii()
        and password.isprintable()
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("list", type=pathlib.Path)
    parser.add_argument("--source", required=True, help="de dónde salió la lista")
    parser.add_argument("--max", type=int, default=50_000)
    args = parser.parse_args()

    # Las entradas que ya estaban se conservan: la SPEC usa una como ejemplo.
    known = [
        line.strip()
        for line in TARGET.read_text(encoding="utf-8").splitlines()
        if line.strip() and not line.startswith("#")
    ]
    found = dict.fromkeys(known)
    read = 0
    with args.list.open(encoding="utf-8", errors="ignore") as lines:
        for line in lines:
            read += 1
            password = line.rstrip("\r\n")
            if complies(password):
                found[password] = None
            if len(found) >= args.max:
                break
    if len(found) == len(known):
        sys.exit("Ninguna contraseña nueva cumple la política: no se cambió nada.")
    header = (
        "# Contraseñas filtradas comunes que cumplen la política (FR-082, OQ-002).\n"
        f"# Origen: {args.source}\n"
        f"# Generada el {datetime.date.today()} con scripts/build_leaked_passwords.py.\n"
    )
    TARGET.write_text(header + "\n".join(found) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(found)} contraseñas, de {read} leídas, en {TARGET}")


if __name__ == "__main__":
    main()
