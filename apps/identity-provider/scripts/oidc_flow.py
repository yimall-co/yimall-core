"""Recorre OpenID Connect y OAuth 2.0 contra el Identity Provider local.

Sin --client-id solo crea y verifica una cuenta, para seguir a mano en el
navegador. Con --client-id (el de la aplicación web que imprime
register_dev_clients.py) recorre todo: alta, código por correo, authorize con
PKCE, inicio de sesión, segundo factor por correo, consentimiento, token,
userinfo, refresh y revocación. Lee los correos en Mailpit.

    python scripts/oidc_flow.py
    python scripts/oidc_flow.py --client-id ID

Pide el secreto del cliente si IDP_CLIENT_SECRET no está en el entorno. Crea una
cuenta nueva en cada ejecución. El Identity Provider admite pocas altas por IP y
hora. Decodifica el ID token y revisa sus claims, pero no verifica su firma.
"""

import argparse
import base64
import getpass
import hashlib
import json
import os
import pathlib
import re
import secrets
import socket
import ssl
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from html.parser import HTMLParser
from http.cookiejar import CookieJar

PASSWORD = "Prueba-Local-" + secrets.token_hex(4) + "!"


def prefer_ipv4() -> None:
    """El servicio local escucha en 127.0.0.1: en Windows, probar antes ::1
    cuesta 2 segundos por conexión."""
    resolve = socket.getaddrinfo

    def ipv4_first(*args, **kwargs):
        return sorted(resolve(*args, **kwargs), key=lambda found: found[0] != socket.AF_INET)

    socket.getaddrinfo = ipv4_first


class Page(HTMLParser):
    """Formularios, enlaces y meta refresh de una pantalla."""

    def __init__(self, html: str) -> None:
        super().__init__()
        self.forms: list[dict] = []
        self.links: list[str] = []
        self.refresh: str | None = None
        self.feed(html)

    def handle_starttag(self, tag: str, attrs: list) -> None:
        values = {name: value or "" for name, value in attrs}
        if tag == "form":
            self.forms.append({"action": values["action"], "fields": {}})
        elif tag == "input" and self.forms and values.get("type") != "checkbox":
            self.forms[-1]["fields"][values["name"]] = values.get("value", "")
        elif tag == "a":
            self.links.append(values.get("href", ""))
        elif tag == "meta" and values.get("http-equiv") == "refresh":
            self.refresh = values["content"].split("url=", 1)[1]

    def form(self, suffix: str, **match: str) -> dict | None:
        for form in self.forms:
            same = all(form["fields"].get(name) == value for name, value in match.items())
            if form["action"].endswith(suffix) and same:
                return form
        return None


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_args) -> None:
        return None


class Browser:
    """Cliente con cookies que no sigue redirecciones por su cuenta."""

    def __init__(self, issuer: str, ca: str) -> None:
        self.issuer = issuer
        self.opener = urllib.request.build_opener(
            urllib.request.HTTPSHandler(context=ssl.create_default_context(cafile=ca)),
            urllib.request.HTTPCookieProcessor(CookieJar()),
            NoRedirect(),
        )

    def send(self, url: str, data: bytes | None = None, headers: dict | None = None):
        url = urllib.parse.urljoin(self.issuer + "/", url)
        request = urllib.request.Request(url, data=data, headers=headers or {})
        try:
            reply = self.opener.open(request, timeout=20)
        except urllib.error.HTTPError as error:
            reply = error
        except urllib.error.URLError as error:
            sys.exit(f"No se pudo conectar con {self.issuer}: {error.reason}")
        with reply:
            return reply.status, reply.headers, reply.read().decode()

    def submit(self, form: dict, **fields: str):
        body = urllib.parse.urlencode({**form["fields"], **fields}).encode()
        return self.send(
            form["action"],
            body,
            {"Content-Type": "application/x-www-form-urlencoded", "Origin": self.issuer},
        )

    def post_json(self, path: str, body: dict, expected: int) -> None:
        status, _, text = self.send(
            path, json.dumps(body).encode(), {"Content-Type": "application/json"}
        )
        if status != expected:
            sys.exit(f"{path}: {status} {text}")


class Mailbox:
    def __init__(self, url: str) -> None:
        self.url = url.rstrip("/")

    def get(self, path: str) -> dict:
        try:
            with urllib.request.urlopen(self.url + path, timeout=5) as reply:
                return json.load(reply)
        except urllib.error.URLError as error:
            sys.exit(f"No se pudo leer Mailpit en {self.url}: {error}")

    def messages(self, address: str) -> list[dict]:
        query = urllib.parse.urlencode({"query": f'to:"{address}"'})
        return self.get(f"/api/v1/search?{query}")["messages"]

    def code(self, address: str, subject: str) -> str:
        """El código del último correo cuyo asunto contiene `subject`."""
        for _ in range(40):
            for message in self.messages(address):
                if subject in message["Subject"]:
                    text = self.get(f"/api/v1/message/{message['ID']}")["Text"]
                    return re.search(r"\b\d{6}\b", text).group()
            time.sleep(0.25)
        sys.exit(f"No llegó el correo «{subject}» a {address}. ¿IDP_SMTP_URL apunta a Mailpit?")


def step(text: str) -> None:
    print(f"✓ {text}")


def create_account(browser: Browser, mailbox: Mailbox) -> str:
    alias = "prueba" + secrets.token_hex(4)
    email = f"{alias}@yimall.localhost"
    browser.post_json(
        "/accounts/register",
        {
            "email": email,
            "given_name": "Prueba",
            "family_name": "Local",
            "birth_date": "1990-01-01",
            "password": PASSWORD,
            "alias": alias,
            "accept_terms": True,
        },
        202,
    )
    code = mailbox.code(email, "Verifica tu correo")
    browser.post_json("/accounts/verify-email", {"code": code}, 200)
    step("Cuenta creada y correo verificado con el código recibido")
    return email


def sign_in(browser: Browser, mailbox: Mailbox, email: str, url: str, callback: str) -> dict:
    """Navega desde `url` hasta el callback del cliente y devuelve su consulta."""
    reply = browser.send(url)
    for _ in range(20):
        status, headers, text = reply
        page = Page(text)
        target = headers.get("Location") or page.refresh
        if target is None and "respaldo" in text and not page.forms:
            step("Segundo factor inscrito; se muestran los códigos de respaldo")
            target = page.links[-1]
        if target:
            if target.startswith(callback):
                query = urllib.parse.urlsplit(target).query
                return dict(urllib.parse.parse_qsl(query))
            reply = browser.send(target)
        elif form := page.form("/login"):
            if 'role="alert"' in text:
                sys.exit(f"El inicio de sesión fue rechazado: {status}")
            reply = browser.submit(form, identifier=email, password=PASSWORD)
            step("Contraseña enviada")
        elif form := page.form("/enrollment", factor="email"):
            code = mailbox.code(email, "activar la verificación")
            reply = browser.submit(form, code=code)
            step("Código por correo del segundo factor enviado")
        elif form := page.form("/enrollment/email-code"):
            reply = browser.submit(form)
        elif page.forms and "decision" in text:
            reply = browser.submit(page.forms[0], decision="accept")
            step("Consentimiento aceptado")
        else:
            title = re.search(r"<title>(.*?)</title>", text)
            sys.exit(f"Pantalla inesperada: {status} {title.group(1) if title else text[:300]}")
    sys.exit("Demasiadas pantallas sin llegar al callback")


def decode_claims(token: str) -> dict:
    payload = token.split(".")[1]
    return json.loads(base64.urlsafe_b64decode(payload + "=" * (-len(payload) % 4)))


def check(condition: bool, text: str) -> None:
    if not condition:
        sys.exit(f"✗ {text}")


def run_flow(browser: Browser, mailbox: Mailbox, email: str, args, secret: str) -> None:
    metadata = json.loads(browser.send("/.well-known/openid-configuration")[2])
    check(metadata.get("issuer") == args.issuer, "El emisor no coincide con el descubrimiento")
    check("authorization_endpoint" in metadata, "authorization no está habilitado (IDP_AUTHZ_*)")
    pair = f"{urllib.parse.quote(args.client_id)}:{urllib.parse.quote(secret)}"
    basic = {
        "Authorization": "Basic " + base64.b64encode(pair.encode()).decode(),
        "Content-Type": "application/x-www-form-urlencoded",
    }

    def token_request(endpoint: str, **fields: str):
        status, _, text = browser.send(
            metadata[endpoint], urllib.parse.urlencode(fields).encode(), basic
        )
        return status, json.loads(text) if text else {}

    verifier, state, nonce = (secrets.token_urlsafe(48) for _ in range(3))
    challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest())
    query = urllib.parse.urlencode(
        {
            "response_type": "code",
            "client_id": args.client_id,
            "redirect_uri": args.callback,
            "scope": "openid profile email offline_access",
            "state": state,
            "nonce": nonce,
            "acr_values": "mfa",
            # Un cliente de terceros solo recibe offline_access con prompt=consent.
            "prompt": "consent",
            "code_challenge": challenge.rstrip(b"=").decode(),
            "code_challenge_method": "S256",
        }
    )
    url = f"{metadata['authorization_endpoint']}?{query}"
    result = sign_in(browser, mailbox, email, url, args.callback)
    check("code" in result, f"El callback no trae código: {result.get('error')}")
    check(result.get("state") == state, "El state no coincide")
    step("Código de autorización recibido en el callback, con el mismo state")

    status, tokens = token_request(
        "token_endpoint",
        grant_type="authorization_code",
        code=result["code"],
        redirect_uri=args.callback,
        code_verifier=verifier,
    )
    check(status == 200, f"El canje del código falló: {status} {tokens}")
    claims = decode_claims(tokens["id_token"])
    check(claims["iss"] == args.issuer and claims["nonce"] == nonce, "iss o nonce no coinciden")
    audience = claims["aud"] if isinstance(claims["aud"], list) else [claims["aud"]]
    check(args.client_id in audience, "aud no es el cliente")
    check(claims.get("acr") == "mfa", f"acr es {claims.get('acr')}, se esperaba mfa")
    step("Código canjeado: access token, ID token (iss, aud, nonce, acr=mfa) y refresh token")

    def userinfo(token: str):
        headers = {"Authorization": f"Bearer {token}"}
        return browser.send(metadata["userinfo_endpoint"], headers=headers)

    status, _, text = userinfo(tokens["access_token"])
    check(status == 200, f"userinfo: {status} {text}")
    info = json.loads(text)
    check(info["sub"] == claims["sub"] and info["email"] == email, "userinfo no coincide")
    step("userinfo devuelve el mismo sub y el correo de la cuenta")

    status, renewed = token_request(
        "token_endpoint", grant_type="refresh_token", refresh_token=tokens["refresh_token"]
    )
    check(status == 200, f"El refresh falló: {status} {renewed}")
    step("Tokens renovados con el refresh token")

    status, body = token_request("revocation_endpoint", token=renewed["refresh_token"])
    check(status == 200, f"La revocación falló: {status} {body}")
    status, body = token_request(
        "token_endpoint", grant_type="refresh_token", refresh_token=renewed["refresh_token"]
    )
    check(body.get("error") == "invalid_grant", f"El token revocado sigue vivo: {status}")
    step("Refresh token revocado: ya no sirve")


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    prefer_ipv4()
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--issuer", default="https://localhost:8443")
    parser.add_argument("--callback", default="https://localhost:3000/callback")
    parser.add_argument("--mailpit", default="http://localhost:8025")
    parser.add_argument("--client-id")
    parser.add_argument(
        "--ca", default=str(pathlib.Path.home() / ".idp-dev-certs" / "cert.pem")
    )
    args = parser.parse_args()
    secret = ""
    if args.client_id:
        secret = os.environ.get("IDP_CLIENT_SECRET") or getpass.getpass("IDP_CLIENT_SECRET: ")
    browser = Browser(args.issuer, args.ca)
    mailbox = Mailbox(args.mailpit)
    email = create_account(browser, mailbox)
    if args.client_id:
        run_flow(browser, mailbox, email, args, secret)
    print(f"\nCuenta de prueba: {email}  contraseña: {PASSWORD}")
    print("Correos recibidos:")
    for message in reversed(mailbox.messages(email)):
        print(f"  - {message['Subject']}")


if __name__ == "__main__":
    main()
