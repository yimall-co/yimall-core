"""Registra los clientes de desarrollo que necesita `authorization`.

Crea un resource server y una aplicación web de prueba en el Identity Provider
local, e imprime las variables que hay que copiar en `.env.local`. No modifica
ningún archivo. Cada ejecución crea clientes nuevos: basta con una por base.

    python scripts/register_dev_clients.py

Con `--production` registra solo «Mi cuenta» y el resource server, sin la aplicación
de prueba, y comprueba el certificado público con las autoridades del sistema.

Pide el token de administración si no está en IDP_ADMIN_TOKEN: el estático antes de
habilitar `authorization`; después, el access token de un administrador con mfa.
"""

import argparse
import getpass
import json
import os
import pathlib
import ssl
import sys
import urllib.error
import urllib.parse
import urllib.request


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--issuer", default="https://localhost:8443")
    parser.add_argument("--resource", default="https://api.yimall.localhost")
    parser.add_argument("--callback", default="https://localhost:3000/callback")
    parser.add_argument(
        "--ca", default=str(pathlib.Path.home() / ".idp-dev-certs" / "cert.pem")
    )
    parser.add_argument("--api-name", default="API de desarrollo")
    parser.add_argument("--production", action="store_true")
    args = parser.parse_args()
    context = ssl.create_default_context(cafile=None if args.production else args.ca)
    admin = os.environ.get("IDP_ADMIN_TOKEN") or getpass.getpass("IDP_ADMIN_TOKEN: ")

    def post(path: str, token: str, body: dict | None = None) -> dict:
        request = urllib.request.Request(
            args.issuer + path,
            method="POST",
            data=b"" if body is None else json.dumps(body).encode(),
            headers={"Authorization": f"Bearer {token.strip()}"},
        )
        if body is not None:
            request.add_header("Content-Type", "application/json")
        try:
            with urllib.request.urlopen(request, context=context, timeout=15) as reply:
                return json.load(reply)
        except urllib.error.HTTPError as error:
            sys.exit(f"{path}: {error.code} {error.read().decode(errors='replace')}")
        except urllib.error.URLError as error:
            sys.exit(f"No se pudo conectar con {args.issuer}: {error.reason}")

    def register(metadata: dict) -> dict:
        initial = post("/admin/initial-access-tokens", admin)["initial_access_token"]
        return post("/register", initial, metadata)

    # «Mi cuenta»: un cliente público y propio del mismo Identity Provider.
    account = register(
        {
            "client_name": "Mi cuenta",
            "redirect_uris": [args.issuer + "/account/callback"],
            "token_endpoint_auth_method": "none",
            "scope": "openid",
        }
    )
    post(f"/admin/clients/{account['client_id']}/promote", admin)
    api = register(
        {
            "client_name": args.api_name,
            "redirect_uris": [args.resource + "/callback"],
            "token_endpoint_auth_method": "client_secret_basic",
        }
    )
    post(f"/admin/clients/{api['client_id']}/promote", admin)
    clients = [("Resource server", api)]
    if not args.production:
        # Sin promover: es un cliente de terceros y por eso pide consentimiento.
        web = register(
            {
                "client_name": "Web de desarrollo",
                "redirect_uris": [args.callback],
                "post_logout_redirect_uris": [urllib.parse.urljoin(args.callback, "/")],
                "grant_types": ["authorization_code", "refresh_token", "client_credentials"],
                "token_endpoint_auth_method": "client_secret_basic",
                "scope": "openid profile email offline_access ssf.manage",
            }
        )
        clients.append(("Aplicación web", web))

    print("# Copiar en la configuración y reiniciar el Identity Provider:")
    print(f"IDP_AUTHZ_RESOURCE_SERVERS={api['client_id']}={args.resource}")
    print(f"IDP_AUTHZ_DEFAULT_RESOURCE_SERVER={args.resource}")
    print(f"IDP_ACCOUNT_PAGES_CLIENT_ID={account['client_id']}")
    print("\n# Guardar para las pruebas (el secreto no se vuelve a mostrar):")
    for name, client in clients:
        print(f"{name}: client_id={client['client_id']} client_secret={client['client_secret']}")


if __name__ == "__main__":
    main()
