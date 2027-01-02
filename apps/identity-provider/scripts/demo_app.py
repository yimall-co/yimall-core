"""Aplicación de prueba para recorrer el inicio de sesión en un navegador.

Hace de aplicación de terceros: lleva a iniciar sesión en el Identity Provider
local, recibe la vuelta, canjea el código y muestra los datos que recibió. Usa el
cliente «Web de desarrollo» que imprime register_dev_clients.py.

    python scripts/demo_app.py --client-id ID

Pide el secreto del cliente si IDP_CLIENT_SECRET no está en el entorno. Solo
escucha en 127.0.0.1, guarda una única sesión en memoria y no verifica la firma
del ID token: no sirve como ejemplo para una aplicación real.
"""

import argparse
import base64
import getpass
import hashlib
import html
import json
import os
import pathlib
import secrets
import ssl
import sys
import urllib.error
import urllib.parse
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from oidc_flow import decode_claims, prefer_ipv4

LINKS = (
    ("/login", "Iniciar sesión"),
    ("/login?prompt=consent", "Pedir el consentimiento otra vez"),
    ("/login?prompt=select_account", "Elegir la cuenta"),
    ("/login?prompt=login", "Volver a autenticarse"),
    ("/login?acr_values=mfa", "Exigir el segundo factor"),
    ("/login?prompt=create", "Crear una cuenta"),
)


class App:
    def __init__(self, args: argparse.Namespace, secret: str) -> None:
        self.issuer, self.client_id, self.callback = args.issuer, args.client_id, args.callback
        self.home = urllib.parse.urljoin(args.callback, "/")
        self.context = ssl.create_default_context(cafile=args.ca)
        pair = f"{urllib.parse.quote(args.client_id)}:{urllib.parse.quote(secret)}"
        self.basic = "Basic " + base64.b64encode(pair.encode()).decode()
        self.attempts: dict[str, tuple[str, str]] = {}
        self.id_token = ""
        self.received: dict | None = None

    def call(self, path: str, authorization: str, form: dict | None = None) -> dict:
        data = urllib.parse.urlencode(form).encode() if form else None
        request = urllib.request.Request(
            self.issuer + path, data=data, headers={"Authorization": authorization}
        )
        with urllib.request.urlopen(request, context=self.context, timeout=15) as reply:
            return json.load(reply)

    def authorize(self, asked: dict) -> str:
        state, nonce, verifier = (secrets.token_urlsafe(32) for _ in range(3))
        self.attempts[state] = (nonce, verifier)
        challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest())
        query = {
            "response_type": "code",
            "client_id": self.client_id,
            "redirect_uri": self.callback,
            "scope": "openid profile email",
            "state": state,
            "nonce": nonce,
            "code_challenge": challenge.rstrip(b"=").decode(),
            "code_challenge_method": "S256",
            **{name: asked[name] for name in ("prompt", "acr_values") if name in asked},
        }
        return f"{self.issuer}/authorize?{urllib.parse.urlencode(query)}"

    def finish(self, answer: dict) -> str:
        """Canjea el código; devuelve el problema, si lo hubo."""
        attempt = self.attempts.pop(answer.get("state", ""), None)
        if attempt is None:
            return "La respuesta no corresponde a un inicio de sesión de esta aplicación."
        if "code" not in answer:
            return f"El Identity Provider respondió: {answer.get('error', 'sin código')}"
        nonce, verifier = attempt
        try:
            tokens = self.call(
                "/token",
                self.basic,
                {
                    "grant_type": "authorization_code",
                    "code": answer["code"],
                    "redirect_uri": self.callback,
                    "code_verifier": verifier,
                },
            )
            claims = decode_claims(tokens["id_token"])
            if claims.get("nonce") != nonce:
                return "El nonce del ID token no coincide."
            userinfo = self.call("/userinfo", f"Bearer {tokens['access_token']}")
        except urllib.error.HTTPError as error:
            return f"{error.code}: {error.read().decode(errors='replace')}"
        except urllib.error.URLError as error:
            return f"No se pudo conectar con {self.issuer}: {error.reason}"
        self.id_token = tokens["id_token"]
        self.received = {"id_token": claims, "userinfo": userinfo}
        return ""

    def logout(self) -> str:
        query = {"client_id": self.client_id, "post_logout_redirect_uri": self.home}
        if self.id_token:
            query["id_token_hint"] = self.id_token
        self.id_token, self.received = "", None
        return f"{self.issuer}/logout?{urllib.parse.urlencode(query)}"

    def page(self, problem: str = "") -> str:
        parts = ["<!doctype html><html lang=es><meta charset=utf-8><title>App de prueba</title>"]
        parts.append("<h1>App de prueba</h1>")
        if problem:
            parts.append(f"<p role=alert><strong>{html.escape(problem)}</strong></p>")
        if self.received:
            shown = json.dumps(self.received, indent=2, ensure_ascii=False)
            parts.append(f"<h2>Sesión iniciada</h2><pre>{html.escape(shown)}</pre>")
        links = [*LINKS, ("/logout", "Cerrar sesión"), (self.issuer + "/account", "Mi cuenta")]
        items = "".join(f'<li><a href="{html.escape(to)}">{text}</a></li>' for to, text in links)
        return "".join(parts) + f"<ul>{items}</ul></html>"


def handler(app: App) -> type[BaseHTTPRequestHandler]:
    class Handler(BaseHTTPRequestHandler):
        def do_GET(self) -> None:
            url = urllib.parse.urlsplit(self.path)
            query = dict(urllib.parse.parse_qsl(url.query))
            if url.path == "/login":
                self.redirect(app.authorize(query))
            elif url.path == "/logout":
                self.redirect(app.logout())
            elif url.path == urllib.parse.urlsplit(app.callback).path:
                problem = app.finish(query)
                # Sin problema, a una dirección sin el código.
                self.show(app.page(problem)) if problem else self.redirect("/")
            elif url.path == "/":
                self.show(app.page())
            else:
                self.send_error(404)

        def redirect(self, location: str) -> None:
            self.send_response(303)
            self.send_header("Location", location)
            self.end_headers()

        def show(self, page: str) -> None:
            body = page.encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *_args) -> None:
            """Sin registro: la URL de la vuelta lleva el código."""

    return Handler


class Server(ThreadingHTTPServer):
    def handle_error(self, *_args) -> None:
        """Un navegador que corta la conexión no es un error de la aplicación."""


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    prefer_ipv4()
    certs = pathlib.Path.home() / ".idp-dev-certs"
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--client-id", required=True)
    parser.add_argument("--issuer", default="https://localhost:8443")
    parser.add_argument("--callback", default="https://localhost:3000/callback")
    parser.add_argument("--ca", default=str(certs / "cert.pem"))
    parser.add_argument("--key", default=str(certs / "key.pem"))
    args = parser.parse_args()
    secret = os.environ.get("IDP_CLIENT_SECRET") or getpass.getpass("IDP_CLIENT_SECRET: ")
    app = App(args, secret.strip())
    tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    tls.load_cert_chain(args.ca, args.key)
    server = Server(("127.0.0.1", urllib.parse.urlsplit(args.callback).port or 443), handler(app))
    # Sin saludo TLS al aceptar: una conexión muda no detiene a las demás.
    server.socket = tls.wrap_socket(server.socket, server_side=True, do_handshake_on_connect=False)
    print(f"Abre {app.home} — Ctrl+C para terminar")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
