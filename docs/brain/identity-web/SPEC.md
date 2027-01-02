# SPEC: identity-web (interfaz de la cuenta Yimall)

| Campo | Valor |
| --- | --- |
| Estado | aprobado |
| Versión | 1.4.0 |
| Responsable | `briancastro-bc` |
| Última actualización | 2027-01-01 |
| Relacionado | [README de identity-web](README.md), [ADR-006](../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md), [ADR de identity-web](../../adr/identity-web/README.md), [SPEC de authentication](../identity-provider/authentication/SPEC.md) v0.14.1, [SPEC de consent-and-grants](../identity-provider/consent-and-grants/SPEC.md) v0.5.1, [SPEC de identity-and-accounts](../identity-provider/identity-and-accounts/SPEC.md) v0.13.1, [SPEC de audit-and-security](../identity-provider/audit-and-security/SPEC.md) v0.5.1, [WCAG 2.2](https://www.w3.org/TR/WCAG22/) |

**Convenciones del documento.**

- Los requisitos usan la sintaxis EARS en español, siempre con "deberá".
- Un requisito marcado **(bloqueado por OQ-xxx)** no se puede implementar por completo hasta resolver esa pregunta (sección 17).
- "La interfaz" es `identity-web`, el sistema que describe este documento.
- "El motor" es el `identity-provider`, con su API.
- Las referencias a otros documentos se escriben como "FR-xxx de `<contexto>`". Ante una diferencia sobre una regla de identidad, manda la SPEC del contexto.

## 1. Resumen

`identity-web` muestra a las personas las pantallas de la cuenta Yimall: iniciar sesión, registrarse, recuperar la contraseña, autorizar aplicaciones y administrar su cuenta. Cada pantalla pregunta al motor qué paso sigue y le envía lo que la persona responde. No decide quién es el usuario ni maneja tokens.

## 2. Planteamiento del problema

Hoy las pantallas de identidad están dentro del motor. Por eso:

- mejorar un texto o un formulario obliga a publicar de nuevo el servicio que emite tokens;
- no comparten componentes ni temas con el portal de Yimall;
- el autorregistro tiene API, pero ninguna pantalla;
- las passkeys son imposibles mientras las pantallas no puedan usar JavaScript.

Objetivos de este trabajo:

1. Publicar la interfaz sin tocar el motor.
2. Ofrecer todos los flujos que hoy son HTML, más el autorregistro.
3. No perder ninguna protección de seguridad en el cambio.

## 3. Objetivos y métricas de éxito

| Objetivo | Métrica | Meta | Cómo se mide |
| --- | --- | --- | --- |
| Reemplazar las pantallas del motor | Pantallas HTML que quedan en el motor, sin contar la página de error | 0 | Inspección al cerrar US-016 |
| Separar las publicaciones | Cambios solo visuales que obligaron a publicar el motor | 0 | Historial de publicaciones |
| Conservar la seguridad | Contraseñas, códigos o tokens en el almacenamiento del navegador, las URL o los registros de la interfaz | 0 | Pruebas de US-015 |

## 4. No objetivos

- Verificar credenciales, crear sesiones o emitir tokens: es del motor.
- Definir reglas de identidad nuevas.
- Funcionar sin JavaScript (BR-004).
- Posicionarse en buscadores.

## 5. Alcance

### Dentro del alcance (MVP)

- Inicio de sesión, selección de cuenta y límite de cuentas.
- Segundo factor e inscripción de un factor durante el inicio de sesión.
- Recuperación de contraseña.
- Autorregistro y verificación del correo.
- Cierre de sesión.
- Consentimiento.
- «Mi cuenta»: perfil, correo, contraseña, aplicaciones con acceso, borrado y su cancelación.
- Tema claro y oscuro, según el sistema o elegido por la persona.
- Paso gradual desde las pantallas del motor y retiro de estas.

### Fuera del alcance

| Elemento | Propuesta |
| --- | --- |
| Inglés y otros idiomas | [PROP-001](proposals/PROP-001-additional-languages.md) |
| Passkeys | [PROP-002](proposals/PROP-002-passkeys.md) |
| Aceptar términos nuevos y completar un alta por invitación | [PROP-003](proposals/PROP-003-terms-and-invitation-screens.md) |
| Verificación de dispositivo | [PROP-004](proposals/PROP-004-device-verification.md) |
| Foto de perfil | [PROP-005](proposals/PROP-005-profile-picture.md) |
| Consola de administración | [PROP-006](proposals/PROP-006-admin-console.md) |

## 6. Usuarios y actores

| Actor | Descripción | Permisos / capacidades |
| --- | --- | --- |
| Visitante | Persona sin sesión. | Iniciar sesión, registrarse y recuperar su contraseña. |
| Usuario final | Persona con una cuenta y una sesión. | Autorizar aplicaciones, administrar su cuenta y cerrar sesión. |
| Operador | Quien publica la interfaz y el proxy. | Publicar. |
| Motor | `identity-provider`. | Decide cada paso y guarda todo. |

## 7. Glosario

| Término | Definición | Ejemplo |
| --- | --- | --- |
| Motor | El `identity-provider`: valida, guarda y emite tokens. | — |
| Solicitud pendiente | Petición de acceso de una aplicación, ya validada, que espera a que la persona termine. Vive 10 minutos (BR-026 de `authorization`). | `/signin/requests/{id}` |
| Paso | Lo que el motor pide mostrar a continuación. | `login`, `second_factor` |
| Dirección de retorno | URL que entrega el motor para seguir con la solicitud. | `/authorize/resume/{id}` |
| Origen | Esquema, host y puerto de una URL. | `https://idp.example` |
| Segundo factor | Comprobación adicional a la contraseña: código de una app (TOTP), código por correo o código de respaldo. | `492039` |
| Código de respaldo | Uno de los 10 códigos de un solo uso para entrar sin el segundo factor habitual. | — |
| Consentimiento | Decisión de la persona sobre lo que comparte con una aplicación. | «Permitir» |
| Operación sensible | Cambiar el correo o la contraseña, o borrar la cuenta. Exige haber iniciado sesión hace 5 minutos o menos (BR-011 de `identity-and-accounts`). | — |
| CSRF | Ataque en el que otro sitio envía una petición en nombre de la persona. El motor lo evita con un token que la interfaz repite en cada envío. | — |
| CSP | `Content-Security-Policy`: cabecera que limita qué puede cargar y ejecutar una página. | `script-src 'self'` |

## 8. Supuestos, restricciones y dependencias

- **Supuestos:**
	- La persona usa un navegador con JavaScript y cookies.
- **Restricciones:**
	- Mismo origen que el motor, detrás de Caddy ([ADR-006](../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md)).
	- React y Vite, como archivos estáticos ([IDW-ADR-001](../../adr/identity-web/IDW-ADR-001-use-react-with-vite-as-static-files.md)).
	- Solo español (BR-005).
- **Dependencias del motor** (sección 16):
	- `authentication`: API de los pasos de acceso (FR-111 y FR-112). Ya existe casi completa.
	- `consent-and-grants`: API de consentimiento (FR-058 a FR-060). Por construir.
	- `identity-and-accounts`: API de la cuenta propia (FR-136 a FR-142). Por construir; la del autorregistro ya existe.
	- `audit-and-security`: IP del cliente detrás del proxy (FR-088 a FR-090). Por construir y previa a producción.

## 9. Descripción de la solución

1. Una aplicación envía a la persona a `/authorize`. El motor valida la petición y redirige a `/signin/requests/{id}`, que ahora muestra la interfaz.
2. La interfaz pide al motor el paso vigente y lo muestra.
3. La persona responde. La interfaz envía la respuesta directamente al motor, que contesta con el paso siguiente.
4. Cuando el motor entrega una dirección de retorno, la interfaz lleva allí el navegador. Si falta el consentimiento, el motor redirige a `/consent/requests/{id}`.
5. «Mi cuenta» es un cliente OpenID Connect propio (BR-018 de `identity-and-accounts`). El motor hace el intercambio y guarda el token en una cookie que JavaScript no puede leer.

**Beneficios por actor.** La persona ve una sola marca en toda la cuenta y puede registrarse. El operador publica mejoras visuales sin arriesgar la emisión de tokens.

### Mapa de pantallas

| Ruta | Pantallas |
| --- | --- |
| `/signin/requests/{id}` | Inicio de sesión, selección de cuenta, límite de cuentas, segundo factor, inscripción, recuperación y autorregistro |
| `/signin/logout` | Cierre de sesión |
| `/signin/signed-out` | Sesión cerrada, sin aplicación a la que volver |
| `/consent/requests/{id}` | Consentimiento |
| `/account` | Datos, aplicaciones con acceso |
| `/account/email`, `/account/password`, `/account/deletion` | Operaciones sensibles |
| `/account/deletion/cancel` | Cancelar el borrado |
| `/account/sign-in-failed` | El inicio de sesión de «Mi cuenta» no terminó |

### UX/UI

- Un tema por paso, dentro de una tarjeta blanca sobre el fondo del portal ([IDW-ADR-003](../../adr/identity-web/IDW-ADR-003-use-the-portal-visual-language-with-stepped-flows.md)).
- El símbolo de Yimall se arma con cada paso y encaja al terminar.
- «Mi cuenta» es un *bento grid* con los datos de la persona en la celda principal.
- Tema claro y oscuro. Sin 3D, intro ni sonido (BR-006).
- La referencia visual aprobada es el [prototipo](../../assets/identity-web/mockups/README.md).

| Flujo | Pasos |
| --- | --- |
| Entrar | Correo → contraseña → segundo factor, si corresponde |
| Crear cuenta | 1 Correo → 2 Nombre y apellidos → 3 Fecha de nacimiento → 4 Contraseña → 5 Revisión, alias y teléfono opcionales, y términos. Después, el código del correo |

## 10. Requisitos funcionales

### 10.1 Pasos, retorno y errores

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-001 | Cuando el navegador abra una pantalla con una solicitud pendiente, la interfaz deberá pedir al motor el paso vigente y mostrar la pantalla de ese paso. | BR-001 | prueba |
| FR-002 | Cuando el motor entregue una dirección de retorno, la interfaz deberá llevar allí el navegador sin mostrar otra pantalla. | BR-019 de `authentication` | prueba |
| FR-003 | Si la dirección de retorno no es del mismo origen, entonces la interfaz deberá mostrar la pantalla de error sin navegar. | Evita redirecciones abiertas | prueba |
| FR-004 | Si el motor responde que la solicitud no existe o expiró, entonces la interfaz deberá mostrar una pantalla de error que invite a volver a la aplicación. | FR-002 de `authentication` | prueba |
| FR-005 | Si el motor no responde en 10 segundos o responde que no está disponible, entonces la interfaz deberá indicarlo y ofrecer reintentar. | La interfaz puede cargar aunque el motor falle | prueba |
| FR-006 | Mientras un envío esté en curso, la interfaz deberá impedir enviarlo otra vez. | Evita gastar dos intentos o dos códigos | prueba |
| FR-007 | Si el motor rechaza campos de un formulario, entonces la interfaz deberá mostrar cada error junto a su campo y llevar el foco al primero. | WCAG 2.2, criterio 3.3.1 | prueba |
| FR-008 | Si el motor responde con código 429, entonces la interfaz deberá mostrar cuánto falta según `Retry-After` e impedir el envío hasta entonces. | FR-071 y FR-107 de `authentication`; FR-012 de `identity-and-accounts` | prueba |
| FR-009 | Si el navegador no ejecuta JavaScript, entonces la página deberá mostrar un aviso que explique que es necesario. | BR-004 | prueba |
| FR-010 | Donde una respuesta de error traiga un identificador de correlación, la interfaz deberá mostrarlo en la pantalla de error. | Permite atender un reporte | prueba |

### 10.2 Inicio de sesión

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-011 | La interfaz deberá pedir el correo en un primer paso y la contraseña en el siguiente, y ofrecer «recordarme», recuperar la contraseña, crear cuenta y cancelar. | FR-022 de `authentication` | prueba |
| FR-012 | Cuando el paso traiga un correo sugerido, la interfaz deberá mostrarlo en el campo del correo. | FR-014 y FR-016 de `authentication` | prueba |
| FR-013 | Si el motor rechaza las credenciales, entonces la interfaz deberá mostrar «credenciales incorrectas», conservar el correo y vaciar la contraseña. | FR-024 de `authentication`; BR-007 | prueba |
| FR-014 | Si el motor responde que la cuenta está desactivada, entonces la interfaz deberá mostrar ese mensaje. | FR-025 de `authentication` | prueba |
| FR-015 | Cuando el paso sea elegir una cuenta, la interfaz deberá mostrar las cuentas recibidas y «usar otra cuenta». | FR-012 y FR-013 de `authentication` | prueba |
| FR-016 | Cuando el motor indique que el navegador alcanzó el límite de cuentas, la interfaz deberá pedir cuál sesión cerrar antes de continuar. | FR-050 de `authentication` | prueba |
| FR-017 | Cuando la persona cancele, la interfaz deberá pedir al motor que cancele la solicitud y seguir la dirección de retorno. | FR-004 de `authentication` | prueba |
| FR-018 | La interfaz deberá permitir pegar y autocompletar en los campos de contraseña y de código, y mostrar u ocultar la contraseña. | WCAG 2.2, criterio 3.3.8 | prueba |
| FR-066 | Cuando el navegador complete a la vez el correo y la contraseña en el primer paso, la interfaz deberá enviarlos sin mostrar el segundo. | Gestores de contraseñas; IDW-ADR-003 | prueba |
| FR-067 | El primer paso del inicio de sesión no deberá consultar ni indicar si el correo tiene cuenta. | BR-007 | prueba |

### 10.3 Segundo factor e inscripción

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-019 | La pantalla de segundo factor deberá ofrecer solo los factores que entregue el motor y, si los hay, los códigos de respaldo. | FR-029 de `authentication` | prueba |
| FR-020 | Cuando la persona pida un código por correo, la interfaz deberá solicitar el envío y mostrar hasta cuándo vale. | FR-030 de `authentication` | prueba |
| FR-021 | Si el motor rechaza un envío por límite, entonces la interfaz deberá indicar cuándo se puede pedir otro. | FR-032 de `authentication` | prueba |
| FR-022 | Cuando el paso sea inscribir un factor, la interfaz deberá ofrecer una app de códigos (TOTP) y el código por correo. | FR-040 de `authentication` | prueba |
| FR-023 | Cuando la persona elija la app de códigos, la interfaz deberá mostrar el secreto recibido como código QR y como texto. | FR-041 de `authentication` | prueba |
| FR-024 | La interfaz deberá dibujar el código QR en el navegador, sin enviar el secreto a ningún otro servicio. | BR-003 | prueba |
| FR-025 | Cuando el motor entregue los códigos de respaldo, la interfaz deberá mostrarlos una sola vez, permitir copiarlos y continuar solo cuando la persona confirme que los guardó. | FR-044 de `authentication` | prueba |

### 10.4 Recuperación de contraseña

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-026 | La interfaz deberá llevar la recuperación por los pasos que indique el motor: correo, código, segundo factor si corresponde y contraseña nueva. | FR-059 a FR-068 de `authentication` | prueba |
| FR-027 | Cuando la persona envíe el correo de recuperación, la interfaz deberá mostrar el mismo mensaje exista o no la cuenta. | BR-007 | prueba |
| FR-028 | La pantalla de contraseña nueva deberá mostrar las reglas y marcar las que el motor indique como incumplidas. | BR-010 de `authentication` | prueba |
| FR-029 | Si la solicitud pendiente expiró al terminar la recuperación, entonces la interfaz deberá confirmar el cambio e invitar a volver a la aplicación. | FR-069 de `authentication` | prueba |

### 10.5 Autorregistro

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-030 | Cuando el paso sea crear una cuenta, la interfaz deberá mostrar el registro con correo, nombre, apellidos, fecha de nacimiento, alias y teléfono opcionales, contraseña y aceptación de términos y política de datos. | FR-001 y FR-083 de `identity-and-accounts` | prueba |
| FR-031 | La pantalla de registro deberá enlazar los términos y la política de datos vigentes que entregue el motor. | FR-142 de `identity-and-accounts` | prueba |
| FR-032 | Cuando el motor acepte el registro, la interfaz deberá pedir el código enviado al correo y permitir reenviarlo. | FR-003 y FR-007 de `identity-and-accounts` | prueba |
| FR-033 | Cuando el correo quede verificado y la solicitud pendiente siga vigente, la interfaz deberá mostrar el inicio de sesión de esa solicitud. | FR-084 de `identity-and-accounts`; FR-095 de `authentication` | prueba |
| FR-034 | Cuando el correo quede verificado sin una solicitud vigente, la interfaz deberá confirmar el alta e invitar a volver a la aplicación. | FR-085 de `identity-and-accounts` | prueba |
| FR-035 | Cuando la persona elija «ya tengo cuenta», la interfaz deberá mostrar el inicio de sesión de la misma solicitud o, si no hay una vigente, abrir «Mi cuenta». | FR-100 y FR-106 de `identity-and-accounts` | prueba |
| FR-068 | La interfaz deberá pedir el registro en cinco pasos, con un tema cada uno, e indicar en cuál está la persona. | Usuario, 2027-01-01; W3C, formularios de varias páginas | prueba |
| FR-069 | Cuando la persona vuelva a un paso o lo edite desde la revisión, la interfaz deberá conservar lo que ya escribió. | W3C, formularios de varias páginas | prueba |
| FR-070 | La interfaz deberá pedir la fecha de nacimiento con listas de día, mes y año que solo ofrezcan fechas que existen. | Usuario, 2027-01-01: sin texto libre | prueba |
| FR-071 | Si el motor rechaza un dato del registro, entonces la interfaz deberá llevar a la persona al paso de ese dato y mostrar allí el error. | El motor valida todo al final; FR-007 | prueba |

### 10.6 Cierre de sesión

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-036 | Cuando se pida cerrar sesión, la interfaz deberá mostrar la cuenta y ofrecer cerrarla o no. | FR-054 y FR-057 de `authentication` | prueba |
| FR-037 | Cuando el motor entregue varias sesiones, la interfaz deberá pedir cuál cerrar. | FR-055 de `authentication` | prueba |
| FR-038 | Cuando el cierre termine sin dirección de retorno, la interfaz deberá mostrar que la sesión se cerró. | FR-056 de `authentication` | prueba |
| FR-074 | Cuando el motor termine un cierre de sesión sin una dirección de retorno registrada, la interfaz deberá mostrar que la sesión se cerró en `/signin/signed-out`. | FR-104 de `authorization`; ADR-006: el motor no tiene esa pantalla | prueba |

### 10.7 Consentimiento

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-039 | La pantalla de consentimiento deberá mostrar el nombre de la aplicación, sus enlaces registrados y la descripción de cada permiso y dato que entregue el motor. | FR-013 y FR-014 de `consent-and-grants` | prueba |
| FR-040 | La pantalla de consentimiento deberá mostrar el logo registrado de la aplicación, cargado por `https` desde su dirección. | FR-013 de `consent-and-grants`; OQ-003 | prueba |
| FR-041 | La pantalla de consentimiento deberá ofrecer solo «Permitir» y «Cancelar». | FR-017 de `consent-and-grants` | prueba |
| FR-042 | Cuando la persona decida, la interfaz deberá enviar la decisión al motor y seguir la dirección de retorno. | FR-019 y FR-020 de `consent-and-grants` | prueba |
| FR-043 | Si el motor no permite mostrar o guardar la decisión, entonces la interfaz deberá mostrar la pantalla de error sin revelar la causa. | FR-060 de `consent-and-grants` | prueba |

### 10.8 «Mi cuenta»

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-044 | Si el motor responde que no hay una sesión de «Mi cuenta» vigente, entonces la interfaz deberá iniciar sesión por el flujo del motor y volver a la misma pantalla. | FR-132 y FR-138 de `identity-and-accounts` | prueba |
| FR-045 | Cuando la persona abra «Mi cuenta», la interfaz deberá mostrar los datos de su perfil. | FR-021 de `identity-and-accounts` | prueba |
| FR-046 | Cuando la persona guarde cambios válidos del perfil, la interfaz deberá mostrar los datos guardados y confirmarlo. | FR-022 de `identity-and-accounts` | prueba |
| FR-047 | Si el motor exige una autenticación reciente para una operación sensible, entonces la interfaz deberá pedirla por el flujo del motor y volver a esa operación. | FR-023 y FR-140 de `identity-and-accounts` | prueba |
| FR-048 | Cuando la persona cambie su correo, la interfaz deberá pedir el código enviado al correo nuevo y mostrar el actual hasta que se confirme. | FR-024 y FR-025 de `identity-and-accounts` | prueba |
| FR-049 | Cuando la persona cambie su contraseña, la interfaz deberá confirmarlo e indicar que se cerraron todas sus sesiones. | FR-028 de `identity-and-accounts` | prueba |
| FR-050 | Cuando la persona abra «Mi cuenta», la interfaz deberá mostrar las aplicaciones con acceso, con su fecha y permisos. | FR-133 de `identity-and-accounts` | prueba |
| FR-051 | Cuando la persona pida retirar el acceso de una aplicación, la interfaz deberá pedir confirmación antes de enviarlo. | Evita retiros accidentales | prueba |
| FR-052 | Si el motor no puede consultar las aplicaciones, entonces la interfaz deberá mostrar el resto de la cuenta e indicarlo. | FR-135 de `identity-and-accounts` | prueba |
| FR-053 | Cuando la persona pida borrar su cuenta, la interfaz deberá mostrar las consecuencias y la fecha de eliminación, y pedir confirmación. | FR-030 de `identity-and-accounts` | prueba |
| FR-054 | Cuando la persona abra el enlace para cancelar el borrado, la interfaz deberá pedir confirmación antes de cancelarlo. | FR-032 de `identity-and-accounts` | prueba |
| FR-055 | Cuando la interfaz lea el código del enlace de cancelación, deberá retirarlo de la URL visible. | Evita que quede en el historial | prueba |
| FR-075 | Cuando el motor no pueda terminar el inicio de sesión de «Mi cuenta», la interfaz deberá indicarlo en `/account/sign-in-failed` y volver a intentarlo solo si la persona lo pide. | FR-131 de `identity-and-accounts`; reintentar solo sería un ciclo | prueba |

### 10.9 Apariencia y accesibilidad

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-056 | Mientras la persona no elija un tema, la interfaz deberá mostrarse en claro u oscuro según la preferencia del sistema. | BR-006 | prueba |
| FR-076 | Cuando la persona elija el tema Sistema, Claro u Oscuro, la interfaz deberá aplicarlo de inmediato y recordarlo en ese navegador. | Usuario, 2027-01-01; como en el portal (WEB-ADR-018) | prueba |
| FR-077 | La interfaz deberá pedir los códigos de 6 dígitos con una casilla por dígito, aceptar solo números y permitir pegar el código completo. | Usuario, 2027-01-01 | prueba |
| FR-078 | Mientras la pantalla mida menos de 640 px de ancho, la interfaz deberá mostrar los botones de acción a todo el ancho, con el principal primero. | Usuario, 2027-01-01 | prueba |
| FR-057 | Donde la persona haya pedido menos movimiento en su sistema, la interfaz deberá omitir las animaciones. | WCAG 2.2 | prueba |
| FR-058 | Cuando cambie el paso, la interfaz deberá actualizar el título de la página y llevar el foco al encabezado. | Un lector de pantalla no percibe un cambio sin recarga | prueba |
| FR-072 | Cuando la persona avance un paso, la interfaz deberá acercar las piezas del símbolo, y unirlas al terminar. | IDW-ADR-003 | demostración |
| FR-073 | Donde la persona haya pedido menos transparencia o más contraste, la interfaz deberá mostrar opacas las superficies de vidrio. | IDW-ADR-003; WCAG 2.2, criterio 1.4.3 | prueba |

### 10.10 Protección en el navegador

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-059 | La interfaz no deberá guardar contraseñas, códigos, secretos ni tokens en el almacenamiento del navegador, la URL o la consola. | BR-003 | prueba |
| FR-060 | La interfaz no deberá cargar recursos ni enviar datos a otros orígenes, salvo el logo de la aplicación en la pantalla de consentimiento (FR-040). | Nadie más ve lo que pasa en estas páginas | prueba |
| FR-061 | La interfaz deberá incluir el token CSRF del motor en toda petición que cambie estado, salvo en el registro, la verificación del correo, el reenvío de su código y la cancelación del borrado. | NFR-011 de `authentication`; esas cuatro rutas no usan una sesión iniciada y el motor las protege de otra forma (sección 15); Usuario, 2027-01-01 | prueba |
| FR-062 | Si el motor rechaza el token CSRF, entonces la interfaz deberá pedir uno nuevo y ofrecer repetir el envío. | El token puede haberse perdido con las cookies | prueba |
| FR-063 | Las respuestas que entregan la interfaz deberán incluir las cabeceras de seguridad comunes del Identity Provider. | BR-010 de `audit-and-security` | prueba |

### 10.11 Paso desde las pantallas del motor

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| ~~FR-064~~ | Cumplido y retirado el 2027-01-01: el operador podía pasar cada grupo de rutas a la interfaz o devolverlo al motor. | Sin pantallas en el motor (FR-065) no hay a dónde devolverlo | — |
| FR-065 | Cuando los tres grupos estén en la interfaz y el responsable apruebe el retiro, el motor deberá dejar de servir sus pantallas HTML, salvo la página de error. | ADR-006 | inspección |

## 11. Reglas de negocio y flujos

### Reglas de negocio

| ID | Regla | Aplica a | Fuente |
| --- | --- | --- | --- |
| BR-001 | La interfaz no decide quién es la persona, qué paso sigue ni si un dato es válido: lo decide el motor. Puede validar antes de enviar solo para ayudar. | FR-001, FR-007 | Usuario, 2027-01-01 (ADR-006) |
| BR-002 | La interfaz y el motor se publican en el mismo origen. | FR-003, FR-060 | Usuario, 2027-01-01 (opción A) |
| BR-003 | La interfaz no recibe ni guarda tokens. Lo secreto que muestra (secreto TOTP, códigos de respaldo) vive solo en la memoria de la página. | FR-024, FR-059 | Derivada de ADR-006; aprobada por el usuario, 2027-01-01 |
| BR-004 | Las pantallas requieren JavaScript. | FR-009 | Usuario, 2027-01-01 |
| BR-005 | Las pantallas se muestran solo en español. | NFR-002 | Usuario, 2027-01-01 |
| BR-006 | La apariencia es la del portal, en claro y oscuro, con los campos siempre sobre blanco y sin 3D, intro ni sonido. | FR-056, FR-072, FR-073 | Usuario, 2027-01-01; modificada el mismo día |
| BR-007 | Ningún mensaje revela si un correo tiene cuenta. | FR-013, FR-027, FR-032 | BR-012 de `authentication`; BR-006 de `identity-and-accounts` |
| BR-008 | El paso a la interfaz se hizo por grupos de rutas y terminó con el retiro de las pantallas del motor. Volver atrás es publicar la versión anterior de la interfaz. | FR-065 | Derivada de ADR-006; retiro aprobado por el usuario, 2027-01-01 |

### Flujo de acceso

```mermaid
sequenceDiagram
    participant A as Aplicación
    participant B as Navegador
    participant UI as identity-web
    participant M as identity-provider
    A->>B: Redirige a /authorize
    B->>M: GET /authorize
    M-->>B: Redirige a /signin/requests/{id}
    B->>UI: Carga los archivos estáticos
    B->>M: ¿Qué paso sigue?
    M-->>B: login
    B->>M: Correo y contraseña
    M-->>B: second_factor, o dirección de retorno
    B->>M: Código
    M-->>B: Dirección de retorno y cookie de sesión
    B->>M: Abre la dirección de retorno
    alt Falta el consentimiento
        M-->>B: Redirige a /consent/requests/{id}
        B->>M: Decisión
        M-->>B: Dirección de retorno
    end
    M-->>B: Redirige a la aplicación con el código
```

Las peticiones salen del código de la interfaz que se ejecuta en el navegador; ningún servidor de `identity-web` participa.

### Flujo de «Mi cuenta»

```mermaid
sequenceDiagram
    participant B as Navegador (identity-web)
    participant M as identity-provider
    B->>M: Pide los datos de la cuenta
    M-->>B: 401, sin sesión
    B->>M: Abre el inicio de «Mi cuenta» con la pantalla de destino
    M-->>B: Flujo normal de acceso
    B->>M: /account/callback con el código
    M-->>B: Cookie de sesión y vuelta a la pantalla de destino
    B->>M: Pide los datos de la cuenta
    M-->>B: Datos
```

### Matriz CRUD

| Entidad | Visitante | Usuario final |
| --- | --- | --- |
| Cuenta propia | C | R U D |
| Sesión propia | C | R D |
| Consentimiento y accesos propios | — | C R D |

Todo se guarda en el motor.

## 12. Datos

La interfaz no guarda datos de la persona. Los campos y sus validaciones son los de la sección 12 de [`identity-and-accounts`](../identity-provider/identity-and-accounts/SPEC.md) y de [`authentication`](../identity-provider/authentication/SPEC.md).

- **Retención y privacidad:** nada persiste al cerrar la pestaña, salvo el tema elegido (`yimall-theme`, en el almacenamiento del navegador) y las cookies que fija el motor y que JavaScript no puede leer. No hay analítica.

## 13. Casos límite y manejo de errores

| Categoría | Caso | Comportamiento esperado | Requisito |
| --- | --- | --- | --- |
| Nulo / vacío | Se abre una pantalla sin id o con uno desconocido | Pantalla de error que invita a volver a la aplicación | FR-004 |
| Nulo / vacío | El usuario no tiene aplicaciones con acceso | Se indica que no hay ninguna | FR-050 |
| Duplicados | Doble clic en «Continuar» | Un solo envío | FR-006 |
| Concurrencia | Dos pestañas con solicitudes distintas | Cada una sigue la suya, según el id de su URL | FR-001 |
| Concurrencia | La persona recarga a mitad del flujo | Se pide el paso vigente y se muestra | FR-001 |
| Permisos | La sesión de «Mi cuenta» venció mientras se editaba | Se inicia sesión de nuevo; lo no guardado se pierde | FR-044 |
| Permisos | Un administrador intenta borrarse | Se muestra el rechazo del motor | FR-053; FR-068 de `identity-and-accounts` |
| Límites | Demasiados intentos o IP bloqueada | Tiempo restante y envío deshabilitado | FR-008 |
| Fallo externo | El motor no responde | Aviso y opción de reintentar | FR-005 |
| Fallo externo | El servicio de concesiones no responde | Se muestra el resto de la cuenta | FR-052 |
| Fallo externo | La vuelta a `/account/callback` no es válida o el motor no puede canjear el código | Se indica y se ofrece intentarlo de nuevo | FR-075 |
| Fallo externo | La interfaz no está disponible | Los errores de `/authorize` se siguen viendo: los muestra el motor | FR-065 |

## 14. Requisitos no funcionales

| ID | Categoría | Requisito | Medida / umbral | Verificación |
| --- | --- | --- | --- | --- |
| NFR-001 | accesibilidad | Las pantallas deberán cumplir WCAG 2.2 nivel AA en los dos temas. | 0 incumplimientos AA en revisión manual y herramienta automática | inspección |
| NFR-002 | internacionalización | Las pantallas deberán mostrarse en español. | 100 % de los textos | inspección |
| NFR-003 | seguridad | La interfaz deberá servirse con una CSP sin scripts en línea, sin `unsafe-eval` y que no permita mostrarla en marcos; solo la de `/consent/requests/*` deberá admitir imágenes `https` de otros orígenes. | 100 % de las respuestas HTML; 0 violaciones en las pruebas | prueba |
| NFR-004 | rendimiento | La pantalla de inicio de sesión deberá cargar a tiempo. | LCP ≤ 2,5 s en móvil y ≤ 150 KB de JavaScript comprimido | prueba |
| NFR-005 | compatibilidad | La interfaz deberá funcionar en Chrome, Edge, Firefox y Safari, en computador y en móvil. | Últimas 2 versiones de cada uno, como NFR-011 de `web` | prueba |
| NFR-006 | disponibilidad | La interfaz deberá estar disponible. | 99,9 % mensual, como NFR-003 de `authentication` | análisis |
| NFR-007 | seguridad | La interfaz deberá servirse solo por TLS. | 0 respuestas de contenido por HTTP sin TLS | prueba |

## 15. Interfaces externas y recursos

| Interfaz / recurso | Propósito | Contrato |
| --- | --- | --- |
| API de `authentication` | Pasos de acceso, recuperación y cierre de sesión | FR-111 y FR-112 de [`authentication`](../identity-provider/authentication/SPEC.md) |
| API de `consent-and-grants` | Leer y decidir el consentimiento | FR-058 a FR-060 de [`consent-and-grants`](../identity-provider/consent-and-grants/SPEC.md) |
| API de `identity-and-accounts` | Autorregistro y cuenta propia | FR-136 a FR-142 de [`identity-and-accounts`](../identity-provider/identity-and-accounts/SPEC.md) |
| Caddy | TLS, archivos estáticos, cabeceras y reparto de rutas | [ADR-006](../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md) |

Rutas del motor sin token CSRF (FR-061) y qué impide que otro sitio las use desde el navegador de la persona:

| Operación | Protección |
| --- | --- |
| Registro | Solo acepta `application/json`, que otro origen no puede enviar sin permiso del motor |
| Verificación del correo | Lo mismo, y la cookie del alta es `SameSite=Strict` |
| Reenvío del código | La cookie del alta es `SameSite=Strict`: sin ella no se envía nada |
| Cancelación del borrado | Exige el `Origin` del emisor y el código del enlace |

## 16. Consideraciones de entrega

- **Cambios exigidos en el motor** (aprobados en sus SPEC el 2027-01-01 e implementados):

| Contexto | Cambio | Historia |
| --- | --- | --- |
| `audit-and-security` | IP del cliente detrás de un proxy de confianza | [US-024](../identity-provider/audit-and-security/user-stories/US-024-client-ip-behind-trusted-proxy.md) |
| `authentication` | API como única forma de mostrar los pasos | [US-021](../identity-provider/authentication/user-stories/US-021-step-api-for-identity-web.md) |
| `consent-and-grants` | API para leer y decidir | [US-014](../identity-provider/consent-and-grants/user-stories/US-014-consent-api-for-identity-web.md) |
| `identity-and-accounts` | API de la cuenta propia | [US-026](../identity-provider/identity-and-accounts/user-stories/US-026-own-account-api-for-identity-web.md) |

- **Orden sugerido:** mockups → proxy e IP de confianza → acceso y autorregistro → consentimiento → «Mi cuenta» → retiro del HTML.
- **Migración:** no hay datos que migrar. Las rutas públicas no cambian.
- **Reversión:** publicar la versión anterior de la interfaz. El motor ya no tiene pantallas.

## 17. Preguntas abiertas

| ID | Pregunta | Responsable | Bloquea | Estado |
| --- | --- | --- | --- | --- |
| OQ-001 | ¿Cuánto se espera al motor antes de ofrecer reintentar? Recomendación: 10 segundos, por encima de los 2 segundos que el motor da a cada dependencia. | `briancastro-bc` | FR-005; US-001 | respondida (2027-01-01): 10 segundos. Aplicado en FR-005. |
| OQ-002 | ¿Qué umbral de carga se exige? Recomendación: LCP ≤ 2,5 s en móvil y ≤ 150 KB de JavaScript comprimido en el inicio de sesión. | `briancastro-bc` | NFR-004; US-015 | respondida (2027-01-01): LCP ≤ 2,5 s en móvil y ≤ 150 KB de JavaScript comprimido. Aplicado en NFR-004. |
| OQ-003 | ¿Cómo se muestran los logos de las aplicaciones, que viven en servidores ajenos? Opciones: permitir imágenes `https` externas solo en el consentimiento, como hoy (el servidor ajeno ve la IP de la persona), o no mostrarlos en el MVP. Recomendación: mantener lo de hoy. | `briancastro-bc` | FR-040; US-009 | respondida (2027-01-01): se permiten imágenes `https` externas solo en el consentimiento; el servidor del logo ve la IP de la persona. Aplicado en FR-040, FR-060 y NFR-003. |
| OQ-004 | ¿Se aprueban mockups antes de implementar, como en `web`? Recomendación: sí, para inicio de sesión, consentimiento y «Mi cuenta». | `briancastro-bc` | Ninguno de comportamiento | respondida (2027-01-01): sí, para inicio de sesión, consentimiento y «Mi cuenta». |

## 18. Trazabilidad

### Requisitos → historias de usuario

| Requisito | Historias de usuario | Estado |
| --- | --- | --- |
| FR-001 | [US-001](user-stories/US-001-follow-sign-in-steps.md) | cubierto |
| FR-002 | [US-001](user-stories/US-001-follow-sign-in-steps.md) | cubierto |
| FR-003 | [US-001](user-stories/US-001-follow-sign-in-steps.md) | cubierto |
| FR-004 | [US-001](user-stories/US-001-follow-sign-in-steps.md) | cubierto |
| FR-005 | [US-001](user-stories/US-001-follow-sign-in-steps.md) | cubierto |
| FR-006 | [US-001](user-stories/US-001-follow-sign-in-steps.md) | cubierto |
| FR-007 | [US-001](user-stories/US-001-follow-sign-in-steps.md) | cubierto |
| FR-008 | [US-001](user-stories/US-001-follow-sign-in-steps.md) | cubierto |
| FR-009 | [US-001](user-stories/US-001-follow-sign-in-steps.md) | cubierto |
| FR-010 | [US-001](user-stories/US-001-follow-sign-in-steps.md) | cubierto |
| FR-011 | [US-002](user-stories/US-002-sign-in-with-password.md) | cubierto |
| FR-012 | [US-002](user-stories/US-002-sign-in-with-password.md) | cubierto |
| FR-013 | [US-002](user-stories/US-002-sign-in-with-password.md) | cubierto |
| FR-014 | [US-002](user-stories/US-002-sign-in-with-password.md) | cubierto |
| FR-015 | [US-003](user-stories/US-003-choose-account.md) | cubierto |
| FR-016 | [US-003](user-stories/US-003-choose-account.md) | cubierto |
| FR-017 | [US-002](user-stories/US-002-sign-in-with-password.md) | cubierto |
| FR-018 | [US-002](user-stories/US-002-sign-in-with-password.md) | cubierto |
| FR-019 | [US-004](user-stories/US-004-second-factor.md) | cubierto |
| FR-020 | [US-004](user-stories/US-004-second-factor.md) | cubierto |
| FR-021 | [US-004](user-stories/US-004-second-factor.md) | cubierto |
| FR-022 | [US-005](user-stories/US-005-enroll-second-factor.md) | cubierto |
| FR-023 | [US-005](user-stories/US-005-enroll-second-factor.md) | cubierto |
| FR-024 | [US-005](user-stories/US-005-enroll-second-factor.md) | cubierto |
| FR-025 | [US-005](user-stories/US-005-enroll-second-factor.md) | cubierto |
| FR-026 | [US-006](user-stories/US-006-recover-password.md) | cubierto |
| FR-027 | [US-006](user-stories/US-006-recover-password.md) | cubierto |
| FR-028 | [US-006](user-stories/US-006-recover-password.md) | cubierto |
| FR-029 | [US-006](user-stories/US-006-recover-password.md) | cubierto |
| FR-030 | [US-007](user-stories/US-007-create-account.md) | cubierto |
| FR-031 | [US-007](user-stories/US-007-create-account.md) | cubierto |
| FR-032 | [US-007](user-stories/US-007-create-account.md) | cubierto |
| FR-033 | [US-007](user-stories/US-007-create-account.md) | cubierto |
| FR-034 | [US-007](user-stories/US-007-create-account.md) | cubierto |
| FR-035 | [US-007](user-stories/US-007-create-account.md) | cubierto |
| FR-036 | [US-008](user-stories/US-008-sign-out.md) | cubierto |
| FR-037 | [US-008](user-stories/US-008-sign-out.md) | cubierto |
| FR-038 | [US-008](user-stories/US-008-sign-out.md) | cubierto |
| FR-074 | [US-008](user-stories/US-008-sign-out.md) | cubierto |
| FR-039 | [US-009](user-stories/US-009-consent-to-application.md) | cubierto |
| FR-040 | [US-009](user-stories/US-009-consent-to-application.md) | cubierto |
| FR-041 | [US-009](user-stories/US-009-consent-to-application.md) | cubierto |
| FR-042 | [US-009](user-stories/US-009-consent-to-application.md) | cubierto |
| FR-043 | [US-009](user-stories/US-009-consent-to-application.md) | cubierto |
| FR-044 | [US-010](user-stories/US-010-view-and-edit-profile.md) | cubierto |
| FR-075 | [US-010](user-stories/US-010-view-and-edit-profile.md) | cubierto |
| FR-045 | [US-010](user-stories/US-010-view-and-edit-profile.md) | cubierto |
| FR-046 | [US-010](user-stories/US-010-view-and-edit-profile.md) | cubierto |
| FR-047 | [US-011](user-stories/US-011-change-email-and-password.md) | cubierto |
| FR-048 | [US-011](user-stories/US-011-change-email-and-password.md) | cubierto |
| FR-049 | [US-011](user-stories/US-011-change-email-and-password.md) | cubierto |
| FR-050 | [US-012](user-stories/US-012-manage-connected-applications.md) | cubierto |
| FR-051 | [US-012](user-stories/US-012-manage-connected-applications.md) | cubierto |
| FR-052 | [US-012](user-stories/US-012-manage-connected-applications.md) | cubierto |
| FR-053 | [US-013](user-stories/US-013-delete-account.md) | cubierto |
| FR-054 | [US-013](user-stories/US-013-delete-account.md) | cubierto |
| FR-055 | [US-013](user-stories/US-013-delete-account.md) | cubierto |
| FR-056 | [US-014](user-stories/US-014-appearance-and-accessibility.md) | cubierto |
| FR-057 | [US-014](user-stories/US-014-appearance-and-accessibility.md) | cubierto |
| FR-058 | [US-014](user-stories/US-014-appearance-and-accessibility.md) | cubierto |
| FR-059 | [US-015](user-stories/US-015-protect-credentials-in-browser.md) | cubierto |
| FR-060 | [US-015](user-stories/US-015-protect-credentials-in-browser.md) | cubierto |
| FR-061 | [US-015](user-stories/US-015-protect-credentials-in-browser.md) | cubierto |
| FR-062 | [US-015](user-stories/US-015-protect-credentials-in-browser.md) | cubierto |
| FR-063 | [US-015](user-stories/US-015-protect-credentials-in-browser.md) | cubierto |
| ~~FR-064~~ | [US-016](user-stories/US-016-move-routes-to-identity-web.md) | retirado |
| FR-065 | [US-016](user-stories/US-016-move-routes-to-identity-web.md) | cubierto |
| FR-066 | [US-002](user-stories/US-002-sign-in-with-password.md) | cubierto |
| FR-067 | [US-002](user-stories/US-002-sign-in-with-password.md) | cubierto |
| FR-068 | [US-007](user-stories/US-007-create-account.md) | cubierto |
| FR-069 | [US-007](user-stories/US-007-create-account.md) | cubierto |
| FR-070 | [US-007](user-stories/US-007-create-account.md) | cubierto |
| FR-071 | [US-007](user-stories/US-007-create-account.md) | cubierto |
| FR-072 | [US-014](user-stories/US-014-appearance-and-accessibility.md) | cubierto |
| FR-073 | [US-014](user-stories/US-014-appearance-and-accessibility.md) | cubierto |
| FR-076 | [US-014](user-stories/US-014-appearance-and-accessibility.md) | cubierto |
| FR-077 | [US-004](user-stories/US-004-second-factor.md) | cubierto |
| FR-078 | [US-014](user-stories/US-014-appearance-and-accessibility.md) | cubierto |
| BR-001 | [US-001](user-stories/US-001-follow-sign-in-steps.md) | cubierto |
| BR-002 | [US-001](user-stories/US-001-follow-sign-in-steps.md) | cubierto |
| BR-003 | [US-005](user-stories/US-005-enroll-second-factor.md), [US-015](user-stories/US-015-protect-credentials-in-browser.md) | cubierto |
| BR-004 | [US-001](user-stories/US-001-follow-sign-in-steps.md) | cubierto |
| BR-005 | [US-014](user-stories/US-014-appearance-and-accessibility.md) | cubierto |
| BR-006 | [US-014](user-stories/US-014-appearance-and-accessibility.md) | cubierto |
| BR-007 | [US-002](user-stories/US-002-sign-in-with-password.md), [US-006](user-stories/US-006-recover-password.md), [US-007](user-stories/US-007-create-account.md) | cubierto |
| BR-008 | [US-016](user-stories/US-016-move-routes-to-identity-web.md) | cubierto |
| NFR-001 | [US-014](user-stories/US-014-appearance-and-accessibility.md) | cubierto |
| NFR-002 | [US-014](user-stories/US-014-appearance-and-accessibility.md) | cubierto |
| NFR-003 | [US-015](user-stories/US-015-protect-credentials-in-browser.md) | cubierto |
| NFR-004 | [US-015](user-stories/US-015-protect-credentials-in-browser.md) | cubierto |
| NFR-005 | [US-014](user-stories/US-014-appearance-and-accessibility.md) | cubierto |
| NFR-006 | [US-015](user-stories/US-015-protect-credentials-in-browser.md) | cubierto |
| NFR-007 | [US-015](user-stories/US-015-protect-credentials-in-browser.md) | cubierto |

### Índice de propuestas

| ID | Título | Estado |
| --- | --- | --- |
| [PROP-001](proposals/PROP-001-additional-languages.md) | Inglés y otros idiomas | propuesta |
| [PROP-002](proposals/PROP-002-passkeys.md) | Passkeys | propuesta |
| [PROP-003](proposals/PROP-003-terms-and-invitation-screens.md) | Aceptar términos nuevos y completar un alta por invitación | propuesta |
| [PROP-004](proposals/PROP-004-device-verification.md) | Verificación de dispositivo | propuesta |
| [PROP-005](proposals/PROP-005-profile-picture.md) | Foto de perfil | propuesta |
| [PROP-006](proposals/PROP-006-admin-console.md) | Consola de administración | propuesta |
| [PROP-007](proposals/PROP-007-manual-theme-choice.md) | Elegir el tema a mano | promovida (FR-076) |

## 19. Historial de cambios

| Versión | Fecha | Cambio | Autor |
| --- | --- | --- | --- |
| 0.1.0 | 2027-01-01 | Borrador inicial | `briancastro-bc` y Claude |
| 1.0.0 | 2027-01-01 | El usuario aprueba la SPEC y las historias. Se responden OQ-001 a OQ-004: cambian FR-005, FR-040, FR-060, NFR-003 y NFR-004 | `briancastro-bc` |
| 1.1.0 | 2027-01-01 | Flujos paso a paso y lenguaje visual del portal, según el prototipo aprobado: cambian FR-011 y BR-006, y se añaden FR-066 a FR-073. El usuario acepta IDW-ADR-003 y re-aprueba US-002, US-007 y US-014 | `briancastro-bc` y Claude |
| 1.2.0 | 2027-01-01 | FR-061 exceptúa las cuatro rutas sin sesión iniciada, con su protección en la sección 15 (Usuario, 2027-01-01). Sin cambios en el código | `briancastro-bc` y Claude |
| 1.3.0 | 2027-01-01 | Retiro de las pantallas del motor, aprobado por el usuario (FR-065). Retirado FR-064 y modificada BR-008. Añadidos FR-074 y FR-075 para los dos finales que aún eran HTML del motor; **pendientes de aprobación del usuario**. | Usuario y Claude |
| 1.4.0 | 2027-01-01 | Pedido del usuario: añadidos FR-076 (tema a mano, promueve PROP-007), FR-077 (código en casillas) y FR-078 (botones a todo el ancho en el teléfono); modificado FR-056 | `briancastro-bc` y Claude |
