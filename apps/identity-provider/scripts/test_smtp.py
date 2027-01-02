"""Envía un correo de prueba con las mismas variables del motor y muestra la
respuesta completa del servidor, que el motor no registra.

    python scripts/test_smtp.py

Pide IDP_SMTP_URL (no se ve al pegarla), IDP_SMTP_FROM y el destinatario. Con un
servidor de Google prueba la retransmisión y el envío normal de Gmail, para saber
si el fallo está en la regla de retransmisión. Nunca imprime la clave.
"""

import getpass
import smtplib
import ssl
import sys
import urllib.parse
from email.message import EmailMessage
from email.utils import parseaddr

GOOGLE = ("smtp-relay.gmail.com", "smtp.gmail.com")


def attempt(host: str, url: urllib.parse.SplitResult, sender: str, recipient: str) -> bool:
    name = url.path.strip("/") or None
    context = ssl.create_default_context()
    message = EmailMessage()
    message["From"], message["To"] = sender, recipient
    message["Subject"] = f"Prueba del IdP por {host}"
    message.set_content("Si lees esto, el envío funciona.")
    print(f"\n{host}")
    step = "conexión"
    try:
        if url.scheme == "smtps":
            server = smtplib.SMTP_SSL(host, url.port or 465, name, timeout=20, context=context)
        else:
            server = smtplib.SMTP(host, url.port or 587, name, timeout=20)
        with server:
            if url.scheme == "smtp":
                step = "TLS"
                server.starttls(context=context)
            if url.username:
                step = "inicio de sesión"
                server.login(urllib.parse.unquote(url.username), urllib.parse.unquote(url.password or ""))
            step = "envío"
            server.send_message(message)
    except smtplib.SMTPRecipientsRefused as error:
        for code, text in error.recipients.values():
            print(f"  FALLA en el destinatario: {code} {text.decode(errors='replace')}")
    except smtplib.SMTPResponseException as error:
        text = error.smtp_error
        text = text.decode(errors="replace") if isinstance(text, bytes) else text
        print(f"  FALLA en {step}: {error.smtp_code} {text}")
    except (smtplib.SMTPException, OSError) as error:
        print(f"  FALLA en {step}: {error}")
    else:
        print("  ENVIADO: el servidor aceptó el correo")
        return True
    return False


def main() -> None:
    url = urllib.parse.urlsplit(getpass.getpass("IDP_SMTP_URL (oculta): ").strip())
    if url.scheme not in ("smtp", "smtps") or not url.hostname:
        sys.exit("No es una URL smtp:// o smtps://. En Render va sin comillas.")
    if "@" in (url.username or "") or (url.username and not url.password):
        sys.exit("Usuario o clave mal escritos: la @ del usuario se escribe %40.")
    if any(character.isspace() for character in urllib.parse.unquote(url.password or "")):
        sys.exit("La clave tiene espacios: debe ir sin ellos.")
    sender = input("IDP_SMTP_FROM: ").strip()
    recipient = input("Destinatario: ").strip()
    print(f"\nUsuario:   {urllib.parse.unquote(url.username or '(ninguno)')}")
    print(f"Remitente: {parseaddr(sender)[1]}")

    hosts = GOOGLE if url.hostname in GOOGLE else (url.hostname,)
    results = {host: attempt(host, url, sender, recipient) for host in hosts}
    sys.exit(0 if all(results.values()) else 1)


if __name__ == "__main__":
    main()
