# Trucker: planteamiento inicial del proyecto

| Campo | Valor |
| --- | --- |
| Documento | Especificación inicial (SPEC): planteamiento de negocio y de producto |
| Versión | 0.1, borrador para revisión |
| Fecha | 19 de noviembre de 2026 |
| Alcance geográfico | Colombia (nacional) |
| Documento base | `docs/brain/trucker/RAW.md` |
| No incluye | Decisiones técnicas (arquitectura, tecnologías, integraciones) |

> **Aviso.** La información regulatoria y de mercado de este documento se investigó en noviembre de 2026 en fuentes públicas: normas, entidades oficiales, gremios y prensa. No es asesoría legal, tributaria ni financiera. Antes de decidir el modelo de operación, los precios o el manejo de pagos, un abogado especialista en transporte y un contador deben validarla.

**Convenciones.** Las fuentes de las cifras están en la [sección 23](#23-referencias). Una cifra de gremios o de prensa sin metodología pública se marca **(estimado)**. Una hipótesis del equipo que aún no está comprobada se marca **(supuesto)**. Las etiquetas **[MVP]**, **[F2]** y **[F3]** indican en qué fase de la hoja de ruta entra cada funcionalidad.

## Contenido

1. [Resumen ejecutivo](#1-resumen-ejecutivo)
2. [Contexto del mercado](#2-contexto-del-mercado)
3. [Marco regulatorio y su impacto](#3-marco-regulatorio-y-su-impacto)
4. [Competencia y referentes](#4-competencia-y-referentes)
5. [Riesgo de nombre y marca](#5-riesgo-de-nombre-y-marca)
6. [Propuesta de valor](#6-propuesta-de-valor)
7. [Modelo de operación](#7-modelo-de-operación)
8. [Actores y roles](#8-actores-y-roles)
9. [Alcance funcional](#9-alcance-funcional)
10. [Ciclo de vida del viaje](#10-ciclo-de-vida-del-viaje)
11. [Casuísticas](#11-casuísticas)
12. [Reglas de negocio](#12-reglas-de-negocio)
13. [Experiencia para el conductor](#13-experiencia-para-el-conductor)
14. [Modelo de negocio](#14-modelo-de-negocio)
15. [Estrategia de lanzamiento](#15-estrategia-de-lanzamiento)
16. [Hoja de ruta por fases](#16-hoja-de-ruta-por-fases)
17. [Indicadores de éxito](#17-indicadores-de-éxito)
18. [Riesgos y mitigaciones](#18-riesgos-y-mitigaciones)
19. [Supuestos a validar](#19-supuestos-a-validar)
20. [Decisiones abiertas](#20-decisiones-abiertas)
21. [Fuera de alcance](#21-fuera-de-alcance)
22. [Glosario](#22-glosario)
23. [Referencias](#23-referencias)

- [Anexo A. Configuraciones vehiculares y carrocerías](#anexo-a-configuraciones-vehiculares-y-carrocerías)
- [Anexo B. Ejemplo de interacción por WhatsApp](#anexo-b-ejemplo-de-interacción-por-whatsapp)
- [Anexo C. Información mínima de una oferta de viaje](#anexo-c-información-mínima-de-una-oferta-de-viaje)

---

## 1. Resumen ejecutivo

**Qué es Trucker.** Trucker es una red que conecta a conductores y propietarios de camiones con las empresas que ofrecen viajes de carga en Colombia. Acompaña el viaje completo, desde encontrar la carga hasta recibir el pago. Lo que la distingue es que el conductor puede hacer casi todo por WhatsApp, una herramienta que ya conoce. La aplicación móvil ofrece la experiencia completa: mapa de viajes, documentos e historial.

**Hallazgo principal.** La idea es viable, pero no como un "Uber de camiones" que ponga en contacto directo a cualquier empresa con cualquier camionero. En Colombia, todo viaje de carga general debe estar a cargo de una **empresa de transporte habilitada**, que es la única que puede expedir el **Manifiesto Electrónico de Carga**. Por eso Trucker debe empezar siendo la red y la herramienta de trabajo de esas empresas y de los conductores que contratan, no un intermediario directo. La [sección 7](#7-modelo-de-operación) explica las alternativas.

**Dónde está la oportunidad.**

- **Oferta atomizada.** El 97,4 % de los propietarios tiene entre 1 y 3 vehículos (estimado). Gran parte de la carga se consigue por canales informales: llamadas, grupos de mensajería, despachadores y comisionistas.
- **Reglas nuevas a favor del transportador.** El Decreto 1017 de 2025 fijó un valor mínimo obligatorio para el flete (SICE-TAC), un plazo máximo de pago de 5 días hábiles y el pago de las horas de espera que pasen de 8 en cargue o descargue. Las empresas necesitan cumplir estas reglas y los conductores necesitan hacerlas valer, y Trucker puede servir a ambos.
- **Un espacio libre en el mercado.** Ningún competidor revisado combina un mercado abierto de viajes, una experiencia completa por WhatsApp, verificación de ambas partes y transparencia sobre cómo paga cada empresa.
- **Capacidad desaprovechada.** Entre 2022 y 2025 los viajes crecieron 28,8 % y las toneladas solo 11,6 %. Un estudio estima que cerca del 69 % de los viajes en camión sencillo regresa vacío (estimado).

**Riesgos principales.**

- **Regulación:** quién responde por el viaje y cómo se le cobra al usuario.
- **Liquidez inicial:** sin viajes no llegan conductores, y sin conductores no llegan viajes.
- **Competencia:** existe un competidor local fuerte, FletX.
- **Nombre:** en Colombia ya opera un "TRUCKER" con un servicio casi idéntico.
- **Dependencia de WhatsApp:** Meta controla el canal, sus políticas y sus precios.

**Veredicto: viable con condiciones.**

1. Operar como red y herramienta de empresas habilitadas (modelo B) y dejar la habilitación propia como opción futura.
2. Cobrar a las empresas y no al conductor. Nunca descontar comisiones del valor que se le paga al propietario del vehículo.
3. Competir por confianza, transparencia y ahorro de tiempo, no por fletes más baratos, porque la ley fija un mínimo.
4. Lanzar con liquidez concentrada: uno o dos corredores y pocas empresas ancla que inviten a sus propios conductores.
5. Resolver el nombre y la marca antes de invertir en ella.
6. Validar el modelo con asesoría legal especializada.

**Próximos pasos.** Ejecutar la Fase 0 de validación ([sección 16](#16-hoja-de-ruta-por-fases)) y tomar las decisiones de la [sección 20](#20-decisiones-abiertas).

---

## 2. Contexto del mercado

### 2.1 Cifras clave

| Indicador | Valor | Fuente |
| --- | --- | --- |
| Carga movilizada por carretera (2025) | 151 millones de toneladas (+3,7 %) | Ministerio de Transporte |
| Manifiestos de carga expedidos (2025) | Más de 13 millones | Ministerio de Transporte |
| Empresas de transporte que reportaron viajes (2025) | 2.620 | Ministerio de Transporte |
| Vehículos que reportaron viajes (2025) | Más de 166.000 | Ministerio de Transporte |
| Parque automotor de carga | Cerca de 360.000 vehículos y 318.468 propietarios (estimado) | Colfecar, 2025 |
| Propietarios con 1 a 3 vehículos | 97,4 % (estimado) | Colfecar, 2025 |
| Edad promedio del parque | 21 años (estimado) | Colfecar, 2025 |
| Edad promedio de los conductores | Cerca de 45 años (estimado) | Colfecar, 2026 |
| Concentración del origen de la carga | Valle despacha el 20,2 %; con Cundinamarca y Antioquia suma el 46,1 % | Estudio UPB con datos del RNDC 2022–2025 |
| Viajes frente a toneladas (2022–2025) | Viajes +28,8 %; toneladas +11,6 % | Estudio UPB |
| Viajes de regreso en vacío | Cerca de 69 % en camión sencillo y 66 % en tractomula 3S3, sin metodología pública (estimado) | Universidad de los Andes, 2024, citado por prensa |
| Peso del combustible en el costo del viaje | Entre 27,7 % y 31,6 % (estimado) | Prensa |
| Precio del ACPM (noviembre de 2026) | Cerca de $11.320 por galón | Prensa, con base en la CREG |
| Costo de la intermediación | Cerca de 35 de cada 100 pesos del flete (estimado) | Revista Semana, 2021 |
| Piratería terrestre | 101 casos en 2025 frente a 163 en 2024 (estimado) | Asopartes |
| Usuarios de internet en Colombia | 41,7 millones (77,8 % de la población) | DataReportal, 2026 |

**Lectura de las cifras.**

- **Hay capacidad mal aprovechada.** Más viajes con menos carga por viaje, sumados a un alto porcentaje de regresos vacíos, apuntan a ese problema. Es el problema de fondo que una red como Trucker puede atacar.
- **Hay muchos vehículos sin actividad registrada.** El parque registrado ronda los 360.000 vehículos y en 2025 reportaron viajes unos 166.000. La diferencia puede deberse a capacidad ociosa, a vehículos que salieron del mercado o a informalidad (supuesto a validar).
- **El usuario típico es un adulto con habilidad digital variable.** La edad promedio de los conductores, cerca de 45 años, describe a un adulto, no necesariamente a una persona mayor. Diseñar para baja alfabetización digital sigue siendo la decisión correcta.
- **Hay corredores donde empezar.** La carga se concentra en Valle, Cundinamarca y Antioquia, y los corredores Valle–Bogotá, Cundinamarca–Bogotá y Valle–Antioquia son los más desbalanceados. Son candidatos naturales para un piloto.
- **No existe una cifra pública de mercado para una plataforma.** Como orden de magnitud: participar en el 1 % de los manifiestos anuales equivaldría a unos 130.000 viajes al año.

### 2.2 Cómo se consigue hoy una carga

1. El **generador de carga** (dueño de la mercancía) contrata a una **empresa de transporte habilitada**.
2. La empresa, que muchas veces no tiene flota propia, busca un vehículo. Para eso recurre a su red de conocidos, a despachadores o comisionistas, a grupos de mensajería o a puntos físicos donde se reúnen los camioneros.
3. El **propietario** del vehículo acepta el viaje y asigna al **conductor**. A veces son la misma persona, el llamado "hombre-camión".
4. La empresa expide el manifiesto. El conductor carga, viaja, entrega y devuelve el **cumplido**, que es la remesa firmada por quien recibe.
5. La empresa paga el saldo al propietario después del cumplido.

Cada paso tiene fricción:

- intermediarios que cobran comisiones informales;
- información incompleta sobre la carga y sobre quien la ofrece;
- esperas largas en cargue y descargue;
- pagos tardíos;
- documentos en papel que se pierden o se demoran.

### 2.3 Dolores y necesidades por actor

#### Desde el conductor y el propietario del vehículo

- **"¿Dónde consigo carga, y también de regreso?"** Pierden tiempo buscando y muchos viajes de regreso salen vacíos.
- **"¿Me van a pagar, y cuándo?"** Antes del Decreto 1017 de 2025 eran comunes los pagos a 45 o 60 días, o más, con anticipos del 60 % al 70 % (estimado). También hay descuentos no pactados.
- **"¿Cuánto tiempo me van a tener esperando?"** Pueden pasar horas o días en un cargue o un descargue sin que les reconozcan la espera.
- **"¿Es seria esta empresa?"** Circulan ofertas falsas que piden dinero por adelantado y existen "empresas de papel".
- **"¿Cuánto me queda al final?"** Entre ACPM, peajes, retenciones y comisiones informales, es difícil saber cuánto deja un viaje.
- **"¿Llego seguro?"** Hay piratería terrestre y problemas de orden público. Colfecar reporta 30 conductores asesinados en tres años (estimado).
- **"Tengo que estar al día con todo."** Deben mantener vigentes licencia, SOAT y revisión técnico-mecánica, y pagar la seguridad social como independientes.
- **Preferencia por lo conocido.** Prefieren llamadas, notas de voz y WhatsApp a aprender herramientas nuevas y complejas.

#### Desde la empresa que ofrece viajes

- Necesita encontrar rápido un vehículo adecuado, en el lugar y la fecha correctos.
- Necesita confiar en el conductor y en el vehículo: documentos, antecedentes e historial.
- Quiere saber dónde va la carga y enterarse de lo que pase en el camino.
- Debe cumplir la ley sin multiplicar el trabajo manual: manifiesto, valor mínimo, plazos de pago, tiempos de espera, prevención de lavado de activos y gestión de flota con alertas de fatiga.
- Necesita el cumplido a tiempo para facturar y cobrarle al generador.
- Trabaja con márgenes estrechos y caja presionada. Colfecar reporta 174 quiebras de transportadoras (estimado).

#### Desde el generador de carga

- Quiere costos previsibles, citas cumplidas, trazabilidad y seguridad para su mercancía.
- Quiere evitar sanciones por pagar menos del valor mínimo, que ya se han aplicado a generadores.

#### Desde el análisis del proyecto

El problema de fondo no es solo "encontrar viajes". Es la falta de confianza y de información entre las partes. Una herramienta que solo publique viajes compite contra los grupos de WhatsApp, que son gratuitos. El valor que se sostiene está antes y después del emparejamiento: verificación, documentos, evidencias, pagos y reputación.

---

## 3. Marco regulatorio y su impacto

### 3.1 La regla central: empresa habilitada y manifiesto

- **Quién presta el servicio.** El servicio público de carga se presta bajo la responsabilidad de una empresa de transporte legalmente constituida y habilitada. Lo dice el Decreto 1079 de 2015, capítulo 7, que el Decreto 1017 del 21 de septiembre de 2025 modificó a fondo.
- **Quién expide el manifiesto.** Solo esa empresa puede expedir el **Manifiesto Electrónico de Carga (MEC)** en el **Registro Nacional de Despachos de Carga (RNDC)**, y el manifiesto es obligatorio para todo viaje. Además existe la **remesa terrestre de carga**. El manifiesto sirve como título para cobrar.
- **Vehículos de terceros.** La empresa puede vincular de forma transitoria vehículos de terceros, es decir, de camioneros independientes, bajo su responsabilidad. **Este es el mecanismo legal que hace posible el modelo de Trucker.**
- **La excepción.** Algunos productos permiten que el generador contrate directamente con el propietario del vehículo, mediante un registro de contratación directa en el RNDC. Son los del Decreto 2044 de 1988 (entre otros, productos agrícolas del campo a centros urbanos, ganado menor, envases vacíos y materiales de construcción) y el ganado bovino en pie.
- **La posición del Ministerio de Transporte.** En 2014 el ministerio fijó que las plataformas tecnológicas son herramientas de empresas habilitadas y que la responsabilidad del servicio no se puede ceder a un tercero. No se encontró un pronunciamiento vigente específico sobre aplicaciones de carga. El proyecto de ley sobre plataformas que cursa en 2026 trata solo el transporte individual de pasajeros.
- **Qué valida el RNDC al expedir un manifiesto** (Resolución 20263040016075 de 2026, que compila sus reglas):
  - que la placa esté en el RUNT con matrícula activa, servicio público y modalidad carga;
  - que el SOAT y la revisión técnico-mecánica estén vigentes hasta la cita de descargue;
  - que la licencia de conducción esté vigente;
  - que el peso corresponda a la configuración del vehículo;
  - el valor a pagar, las retenciones y el anticipo.

**Impacto para Trucker.** Trucker no puede intermediar directamente la carga general a menos que sea una empresa habilitada. Lo que Trucker valide al registrar a un conductor o a un vehículo debe coincidir con lo que el RNDC validará después. Si no coincide, Trucker estaría asignando viajes que no se pueden despachar.

### 3.2 Reglas económicas que protegen al transportador

Estas reglas vienen del Decreto 1017 de 2025.

| Regla | Qué establece | Oportunidad para Trucker |
| --- | --- | --- |
| Valor mínimo (SICE-TAC) | Los costos del SICE-TAC son mínimos obligatorios. El RNDC no expide el manifiesto si el valor a pagar es menor. Ya se han multado generadores y empresas. | Mostrar el piso de referencia al publicar y no permitir valores inferiores. Competir por eficiencia, no por precio. |
| Plazo de pago | Salvo pacto en contrario, la fecha de pago al propietario no puede pasar de 5 días hábiles. La mora genera intereses a la tasa máxima. | Mostrar la fecha de pago comprometida antes de aceptar. Medir y publicar los días promedio de pago de cada empresa. |
| Tiempos de cargue y descargue | El tope es de 8 horas desde la cita. Cada hora adicional se le paga al propietario: 3 salarios mínimos diarios (SMDLV) si el vehículo es articulado y 2 si es rígido. La empresa paga aunque el generador no le haya pagado a ella. | Registrar con evidencia la llegada y el inicio y el fin del cargue y del descargue. Avisar cuando se acerque el tope. |
| Cobros y descuentos | Se prohíben los cobros o descuentos no permitidos al propietario y trasladarle los costos de la empresa. La Supertransporte formuló cargos contra la filial de una plataforma por presuntos descuentos de "pronto pago". | No cobrar comisiones descontadas del valor a pagar. Someter a revisión legal cualquier servicio financiero. |
| Anticipo | Existe y se reporta en el manifiesto, sin un porcentaje regulado. | Mostrar el monto del anticipo y el momento en que se gira. |

### 3.3 Requisitos para ser empresa habilitada

Aplican solo si Trucker decide habilitarse en el futuro.

- **Capital.** Capital pagado o patrimonio líquido mínimo de 1.000 salarios mínimos mensuales (SMMLV). Si la empresa la conforman solo propietarios de hasta 3 vehículos, el mínimo es de 250 SMMLV y tienen 5 años para llegar a 1.000.
- **Gestión de flota.** Un área con un mecanismo tecnológico de seguimiento, programación y despacho, que incluya alertas de fatiga.
- **Controles.** Pruebas de alcoholimetría, seguros y un sistema de prevención de lavado de activos (SARLAFT, según la Resolución 2328 de 2025 de la Supertransporte).
- **Supervisión.** La Supertransporte hace una revisión integral cada 3 años. Las sanciones van de 1 a 700 SMMLV y pueden llegar a la cancelación de la habilitación.

**Observación.** Las empresas habilitadas deben tener un mecanismo de seguimiento, programación y despacho con alertas de fatiga, y eso es justamente lo que Trucker puede ofrecerles como herramienta. Es un argumento de venta directo: **Trucker ayuda a cumplir**.

### 3.4 Documentos del conductor, del vehículo y del propietario

| Sujeto | Documentos y verificaciones |
| --- | --- |
| Conductor | Documento de identidad (cédula o documento migratorio vigente). Licencia de conducción de servicio público: categoría C2 para vehículos rígidos y C3 para articulados. Multas (SIMIT). Antecedentes (Policía, Procuraduría, Contraloría, medidas correctivas). Listas restrictivas. Seguridad social como independiente. |
| Vehículo | Licencia de tránsito (tarjeta de propiedad) registrada en el RUNT con servicio público, modalidad carga y matrícula activa. SOAT vigente. Revisión técnico-mecánica vigente (los vehículos con menos de 2 años de matrícula están exentos). Configuración y carrocería. |
| Propietario | Identidad o razón social. Relación con el vehículo. Cuenta bancaria a su nombre, porque es quien recibe el pago. RUT. |
| Empresa | NIT y certificado de cámara de comercio. Habilitación vigente ante la Supertransporte. Representante legal. RUT. Listas restrictivas. Sedes, zona de operación y orígenes frecuentes. |

**Seguridad social del conductor independiente.** Según la guía de la UGPP de 2026, el conductor cotiza sobre el 40 % de su ingreso neto, con un mínimo de 1 SMMLV: salud 12,5 %, pensión 16 % y riesgos laborales 4,35 %. La UGPP cruza esta información con los datos del RNDC. Para Trucker es una oportunidad: recordarle al conductor sus aportes y, con un aliado, acompañarlo para que esté al día.

### 3.5 Cargas especiales

- **Mercancías peligrosas.**
  - El conductor debe tener un curso registrado en el sistema oficial (SISCONMP).
  - El vehículo debe ser apto.
  - La póliza de responsabilidad civil extracontractual es obligatoria.
  - Las multas llegan a 200 SMMLV o a la inmovilización del vehículo.
  - Hay un proyecto de decreto de 2026 que podría modificar estas reglas.
- **Carga extradimensionada.** Requiere permiso del INVÍAS y póliza de responsabilidad civil extracontractual.
- **Carga refrigerada.** Requiere un vehículo con equipo de frío. Sus requisitos específicos no se verificaron y quedan pendientes.

### 3.6 Retenciones, impuestos y facturación

Esta sección es solo de alto nivel y debe validarla un contador.

- **Retenciones.** La empresa titular del manifiesto practica las retenciones: en la fuente, de industria y comercio (ICA) y una del 0,1 % del flete con destino al FOPAT en vehículos de más de 10,5 toneladas. La tarifa de retención en la fuente tiene conceptos de la DIAN contradictorios y una norma suspendida por el Consejo de Estado en 2026.
- **Facturación.** El titular del manifiesto factura electrónicamente. Desde 2025, el generador debe registrar el flete y aceptar la factura electrónica.
- **IVA.** El transporte de carga estaría excluido de IVA; está por validar. La comisión que cobre Trucker como servicio tecnológico probablemente sí lo tendría.
- **Para Trucker.** Estas obligaciones son de la empresa. Trucker debe mostrarle al conductor un **estimado del valor neto** que recibirá, para que sepa cuánto le queda.

### 3.7 Protección de datos personales

- **Autorización.** La Ley 1581 de 2012 exige autorización previa, expresa e informada, una política de tratamiento publicada y finalidades claras.
- **Ubicación.** Es un dato personal. Requiere una autorización específica y solo debe usarse en la medida necesaria.
- **Biometría.** Verificar la identidad con una selfie implica un dato sensible, y autorizar su uso es voluntario. Siempre debe existir una alternativa no biométrica.
- **Antecedentes.** Solo se consultan con autorización, con una finalidad legítima y con criterios de decisión documentados.
- **Registro de bases de datos ante la SIC.** Solo es obligatorio para sociedades con activos de más de 100.000 UVT. Las demás obligaciones aplican desde el primer día.
- **Inteligencia artificial.** Si se usa con datos personales, aplica la Circular 002 de 2024 de la SIC.
- **Mensajes comerciales.** La Ley 2300 de 2023 limita su envío a lunes a viernes de 7:00 a. m. a 7:00 p. m. y a sábados de 8:00 a. m. a 3:00 p. m. Por prudencia, conviene aplicar ese horario a todo mensaje promocional.

### 3.8 WhatsApp como canal

- **Consentimiento.** Escribirle a un usuario requiere su autorización previa.
- **Ventana de 24 horas.** Pasadas 24 horas desde el último mensaje del usuario, solo se pueden enviar mensajes con plantillas aprobadas por Meta. Por eso las ofertas de viaje deben diseñarse como plantillas.
- **Paso a una persona.** Toda automatización debe ofrecer un camino claro hacia una persona.
- **Costos.**
  - Meta cobra por mensaje desde julio de 2025.
  - Desde octubre de 2026 también se cobran los mensajes de servicio que superen un cupo gratuito mensual y los de utilidad enviados dentro de la ventana de 24 horas.
  - Las tarifas para Colombia son bajas para mensajes de utilidad y más altas para los de marketing. Hay que confirmar las vigentes, porque Meta las ajusta cada trimestre.
- **Bots de inteligencia artificial.** Desde enero de 2026 Meta prohíbe los asistentes de inteligencia artificial de propósito general. Un bot propio para atender y gestionar viajes sigue permitido.
- **Mercancías peligrosas.** La política comercial de WhatsApp restringe los "productos peligrosos". Hay que validar si afecta la publicación de cargas de mercancías peligrosas por ese canal.
- **Riesgo de dependencia.** Meta puede cambiar precios y políticas, como hizo en 2025 y en 2026, o suspender un número.

---

## 4. Competencia y referentes

### 4.1 Competidores señalados en la idea base

| Competidor | Qué es | A quién sirve | Uso de WhatsApp | Lectura para Trucker |
| --- | --- | --- | --- | --- |
| TruckerTrack | Software de gestión de flotas (rutas, GPS, evidencia de entrega) para la operación México–Estados Unidos. Está en acceso temprano y cobra suscripción. | Flotas, despachadores y conductores | Se presenta como reemplazo de "Excel y WhatsApp" | No compite directamente en Colombia. Sirve como referencia de herramienta de gestión. |
| trucker.com.co ("Global Trucker") | Según la información que muestran los buscadores, ofrece "transporte formal, trazable y eficiente en todo Colombia" y vincula conductores independientes como "TRUCKER aliado" por WhatsApp. El sitio expone poca información. | Empresas que solicitan transporte y camioneros independientes | La vinculación se hace escribiendo por WhatsApp | **Competidor con el mismo nombre y un modelo casi idéntico.** Ver la [sección 5](#5-riesgo-de-nombre-y-marca). |
| App Carga (CARGA S.A.S.) | Aplicación de una transportadora habilitada para su propia red de transportadores. Tiene turnos, viajes cercanos que se toman con un clic y documentos que llegan automáticamente por WhatsApp. | Transportadores vinculados a una sola empresa | Envía ofertas con enlace, documentos y reportes en puestos de control | Es el referente más cercano al flujo "viaje cercano más WhatsApp", pero solo para la flota de una empresa. Posiblemente fue retirada de la tienda de aplicaciones. |
| Mueve Logística | Aplicación gratuita con ofertas por GPS, alertas de vías, puntos, ranking y bitácora. Trabaja con despachadores validados en la región Caribe y Norte de Santander. | Transportistas | No lo usa | Tiene buenas ideas (alertas de vía, gamificación) pero señales de baja inversión o de inactividad. |
| MasCarga | Mercado entre generador y transportador "sin intermediarios", con negociación en la aplicación y rastreo. Separó su producto en dos: carga urbana y carga nacional con RNDC. | Generadores y transportadores | Solo como enlace de contacto | Partió el producto en dos para cumplir con el RNDC en la carga nacional. |
| RODAR | Se presenta como un "Despegar o Booking del transporte de carga" con inteligencia artificial. Sugiere a las transportadoras "los conductores más probables" para cada viaje. | Generadores (a través de empresas afiliadas), transportadoras, conductores y propietarios | Para hablar con un asesor | Su arquitectura, que agrega viajes sobre transportadoras habilitadas, es la más viable legalmente. Su tracción no se puede verificar públicamente. |

No se pudieron obtener descargas ni calificaciones en tiendas de aplicaciones para ninguno de estos competidores. Queda pendiente para la Fase 0.

### 4.2 Otros competidores relevantes

| Competidor | Descripción | Lectura para Trucker |
| --- | --- | --- |
| **FletX** (Colombia) | El líder local. Reporta más de 2,1 millones de despachos, más de 47.000 conductores y vehículos activos y 24.000 propietarios. Ofrece combustible a 45 días, peajes a 30 días y factoring. Opera en Estados Unidos y tiene pilotos en Ecuador y Perú. Integra empresas habilitadas. | El rival a superar. Trucker no debe competir de frente en todo el país desde el inicio, sino en un segmento y un canal donde FletX sea más débil. |
| **Teclogi** (Colombia) | Mercado de carga que levantó US$4,6 millones en 2023 y opera con una filial habilitada. La Supertransporte le formuló cargos en 2025 por presuntos descuentos de "pronto pago" al propietario. | Confirma el modelo "tecnológica más filial habilitada" y el riesgo regulatorio de cobrar al transportador. |
| **Kamyon** (Colombia y región andina) | Opera dentro del RNDC y responde por el viaje. Cotiza con el piso del SICE-TAC y ofrece anticipos, seguro por viaje y calificación crediticia. | Ejemplo del modelo C (empresa que responde). Muestra que el cumplimiento puede ser un argumento de venta. |
| **MULERO** (Colombia) | Bolsa web gratuita de cargas. Empresa y conductor cierran el trato por WhatsApp y no se verifica a nadie. | Muestra que existe demanda de "bolsa más WhatsApp" y también sus límites: sin verificación no hay confianza. |
| **VePAI** (Colombia) | Bot de WhatsApp que recoge audios, fotos y eventos de camioneros para generar datos de riesgo. Recibió inversión inicial de US$300.000 en 2026. | Valida el enfoque de WhatsApp primero. Puede ser un aliado para la calificación de riesgo, no un competidor. |
| **inDrive Fletes** | inDrive ya ofrece fletes en Colombia. En México atiende desde camionetas hasta camiones grandes y refrigerados. | Amenaza en la carga liviana y urbana, y posible entrante en la carga pesada con una gran base de usuarios. |
| **Frete.com / Fretebras** (Brasil) | Reporta 900.000 camiones activos y 25.000 empresas. Llegó a México en 2025 como "Flete". Históricamente cobró suscripción a las empresas y fue gratuito para los camioneros. | Referente de modelo de negocio. Posible entrante regional. |
| **TruckPad** (Brasil) | Gratuito para ambas partes. | Referente de adopción masiva entre camioneros. |
| **Uber Freight** y **Avancargo** | Uber Freight tiene una aplicación gratuita para transportistas en México. Avancargo (Argentina) pasó de mercado abierto a software para empresas. | No se confirmó su presencia en Colombia. Avancargo ilustra un pivote frecuente hacia el software. |
| **Liftit** (Colombia) | Levantó US$39,2 millones. Vendió su operación en Brasil por US$800.000. | Su estado actual en Colombia no se verificó. Es una advertencia sobre escalar rápido con márgenes estrechos. |

### 4.3 El competidor informal

Hoy el principal competidor es la forma tradicional de conseguir carga:

- llamadas a conocidos;
- despachadores y comisionistas que cobran por conseguir la carga;
- puntos físicos donde las empresas buscan camioneros;
- grupos de WhatsApp y de redes sociales.

**Ventajas:** es gratuito o se paga solo cuando hay viaje, es inmediato y se basa en relaciones personales.

**Desventajas:**

- no hay verificación ni registro de nada;
- facilita estafas;
- no hay historial ni reputación;
- no hay evidencia de esperas ni de pagos;
- la información está dispersa en decenas de grupos.

**Implicación.** Trucker debe ser **más fácil que un grupo de WhatsApp para encontrar carga** y aportar lo que el canal informal no tiene: confianza, evidencias y respaldo.

### 4.4 Lecciones de fracasos y pivotes

- **Convoy (Estados Unidos, 2023).** Cerró cuando cayó el mercado de fletes y se endureció el crédito, y dejó transportistas sin pagar. *Lección:* intermediar fletes tiene márgenes estrechos y cíclicos, y no pagarle al transportista destruye la confianza.
- **KeepTruckin.** Cerró su unidad de intermediación por ser "operativamente intensa". *Lección:* la intermediación directa exige mucha operación humana.
- **Liftit.** Tuvo una inversión grande y luego vendió su operación en Brasil a bajo valor. *Lección:* crecer a varios países antes de dominar un mercado es arriesgado.
- **Avancargo.** Pasó de mercado abierto a software. *Lección:* las empresas pagan con más facilidad por una herramienta que por un intermediario.
- **Conclusiones para Trucker:**
  - los subsidios compran volumen pero no lealtad;
  - los efectos de red son más débiles de lo que parecen si las partes pueden seguir el trato por fuera;
  - la confianza del conductor depende de que le paguen a tiempo.

### 4.5 Referentes de otro nicho: Uber e inDrive

| Práctica | Referente | ¿Aplica? | Adaptación para Trucker |
| --- | --- | --- | --- |
| Mostrar ganancia, distancia y destino antes de aceptar | Uber | Sí | Mostrar valor a pagar, anticipo, fecha de pago, kilómetros, tipo de carga y reputación de pago de la empresa (ver Anexo C). |
| Temporizador de segundos para aceptar | Uber | No | Un flete se decide en minutos u horas. La empresa define una ventana de respuesta razonable. |
| Tasa de aceptación que penaliza los rechazos | Uber (solicitudes exclusivas) | No | Se usa el modelo de oferta abierta: rechazar no penaliza. Sí penaliza cancelar después de aceptar. |
| Oferta visible para varios conductores a la vez | Uber (Trip Radar) | Sí | La oferta se muestra a todos los conductores compatibles cercanos y la empresa elige o asigna al primero que confirma. |
| Calificación con umbral mínimo y plazo para mejorar | Uber | Sí, con matices | Calificación de ambas partes, con mayor peso de las métricas objetivas (puntualidad, cancelaciones, días de pago). |
| Verificación con antecedentes y selfie | Uber, inDrive | Sí | Siempre con una alternativa no biométrica, porque la biometría es un dato sensible. |
| Negociación de precio con contraofertas | inDrive | Sí, con piso | Nunca por debajo del SICE-TAC. Contraofertas con botones (por ejemplo, +5 % o +10 %), sin texto libre obligatorio. En Colombia, el 74 % de los conductores de inDrive dice preferir negociar la tarifa. |
| Comisión baja para atraer conductores | inDrive | Parcial | Para el conductor, Trucker es gratuito. Se cobra a la empresa. |
| Incorporación masiva y rápida de conductores | inDrive | Sí | Registro por WhatsApp, verificación automática con revisión humana y embajadores en puntos de cargue. |
| Mapa de zonas de alta demanda | Uber | Sí | El conductor ve un mapa de viajes y de zonas con carga frecuente. La empresa ve un mapa agregado y anónimo de vehículos disponibles. |

**Sobre el "monopolio" de las plataformas de movilidad.** inDrive creció en Colombia con comisiones bajas, negociación de precio y una incorporación muy sencilla. Su fuerza ya llegó a los fletes livianos. La lección para Trucker es doble: la simplicidad para el conductor gana mercado, y un actor grande puede entrar al segmento. Hay que construir defensas en lo que es propio de la carga pesada: verificación especializada, documentos del RNDC, cumplimiento del Decreto 1017 y relación con empresas habilitadas.

### 4.6 Brechas y posicionamiento

| Posición | Ejemplos |
| --- | --- |
| WhatsApp, pero solo para la flota de una empresa | App Carga |
| Bolsa abierta sin verificación | MULERO, grupos informales |
| Aplicación abierta y verificada | FletX, RODAR, MasCarga, Kamyon |
| **WhatsApp primero, red abierta, verificación de ambas partes y transparencia de pagos** | **Espacio libre: posición propuesta para Trucker** |

**Diferenciadores propuestos:**

1. **WhatsApp de principio a fin.** Ofertas, aceptación o contraoferta, documentos, estados del viaje y cumplido, con botones y notas de voz.
2. **Reputación de quien paga.** Se publican los días promedio de pago de cada empresa. Ataca el dolor número uno del conductor.
3. **Evidencia de tiempos de espera.** Se registran la llegada, el cargue y el descargue para hacer valer el pago por espera del Decreto 1017.
4. **Carga de regreso.** Se ofrece carga en el destino del viaje en curso, no solo en un radio alrededor del conductor.
5. **Verificación de ambas partes.** El conductor también sabe con quién trabaja: empresa habilitada, sin sanciones vigentes y con buen historial de pago.
6. **Cumplimiento como servicio para la empresa.** Valor mínimo, plazos, tiempos de espera, alertas de fatiga y documentos al día.

---

## 5. Riesgo de nombre y marca

- **Un competidor directo usa el nombre.** El sitio `trucker.com.co` está activo y usa "TRUCKER" y "TRUCKER aliado" para el mismo servicio y en el mismo país. El riesgo de confusión y de conflicto es **alto**, aunque no se sabe si tiene la marca registrada.
- **Hay otros usos del nombre.** Existe "Carrocerías y Furgones Trucker S.A.S." (Bucaramanga, desde 2012) y hay varias aplicaciones llamadas "Trucker" en las tiendas, además de TruckerTrack y Trucker Path.
- **El nombre es débil como marca.** "Trucker" es una palabra descriptiva en inglés. Es difícil de registrar en exclusiva y de defender.
- **La consulta en la SIC está pendiente.** No se consultó el registro de marcas de la SIC.

**Recomendación:**

1. Antes de invertir en la marca, consultar en la SIC las clases 9, 35, 39 y 42 con las variantes TRUCKER, TRUKER y TRUCKERS.
2. Revisar el RUES por razón social.
3. Evaluar un nombre más distintivo, que en lo posible esté en español y sea fácil de pronunciar y de recordar para un conductor.
4. Mientras tanto, "Trucker" puede seguir como nombre de trabajo interno.

---

## 6. Propuesta de valor

### 6.1 Visión

Ser la herramienta de confianza del transporte de carga por carretera en Colombia. Con ella, un camionero consigue viajes, cobra a tiempo y gestiona su trabajo desde WhatsApp, y una empresa encuentra vehículos verificados y cumple la ley sin papeleo.

### 6.2 Declaración de posicionamiento

Trucker es la red de carga para conductores independientes, pequeñas flotas y empresas de transporte en Colombia que pierden tiempo y dinero buscando carga o vehículos, esperando pagos y llevando documentos en papel. Funciona desde WhatsApp y garantiza transparencia sobre el valor, el plazo de pago y los tiempos de espera, siempre con empresas y conductores verificados. A diferencia de los grupos informales, Trucker da confianza y evidencias. A diferencia de otras aplicaciones, no obliga al conductor a aprender una herramienta nueva.

### 6.3 Propuesta por actor

| Actor | Qué gana con Trucker |
| --- | --- |
| Conductor y propietario | Viajes cercanos y de regreso sin buscar en decenas de grupos. Valor, anticipo y fecha de pago claros antes de aceptar. Empresas verificadas, con historial de pago visible. Evidencia para cobrar las horas de espera. Documentos y recordatorios de vencimiento en un solo lugar. Uso gratuito. |
| Empresa de transporte | Vehículos y conductores verificados, disponibles cerca del origen. Menos llamadas para conseguir un vehículo. Seguimiento del viaje y cumplido digital. Apoyo para cumplir el SICE-TAC, los plazos, los tiempos de espera y la gestión de flota. Una red de conductores de confianza que crece. |
| Generador de carga (F2) | Trazabilidad, empresas habilitadas y confiables, cumplimiento de citas y reportes. |
| El sector | Menos viajes vacíos, menos intermediación informal, más formalidad y mejores condiciones para el transportador. |

### 6.4 Principios de producto

1. **WhatsApp primero.** Todo lo que el conductor haga con frecuencia debe poder hacerse por WhatsApp. La aplicación complementa, no reemplaza.
2. **Simple antes que completo.** Botones antes que formularios, voz antes que texto y pocos pasos.
3. **Transparencia con el dinero.** El conductor siempre ve cuánto, cuándo y quién le paga antes de comprometerse.
4. **Cumplimiento por defecto.** La herramienta no permite lo que la ley prohíbe, como publicar por debajo del valor mínimo o asignar un vehículo con documentos vencidos.
5. **Confianza de ambos lados.** Se verifica tanto a la empresa como al conductor.
6. **Seguridad vial.** El conductor no debe manipular el celular mientras conduce. Las interacciones se diseñan para hacerse con el vehículo detenido o por voz.
7. **Humano disponible.** Siempre hay una persona a un mensaje de distancia.
8. **Neutralidad.** Trucker no toma partido en conflictos gremiales ni presiona los fletes a la baja.

---

## 7. Modelo de operación

Esta es la decisión más importante del proyecto, porque define la responsabilidad legal, el capital necesario, el modelo de ingresos y la experiencia de uso.

### 7.1 Alternativas

| Criterio | A. Mercado directo (idea original) | B. Red y herramienta de empresas habilitadas | C. Trucker como empresa habilitada |
| --- | --- | --- | --- |
| Cómo funciona | Cualquier empresa publica y cualquier camionero acepta. Trucker solo conecta. | Las empresas habilitadas publican viajes y expiden el manifiesto. Trucker aporta la red de conductores verificados, la herramienta de gestión y el canal de WhatsApp. | Una filial habilitada de Trucker contrata con los generadores, expide el manifiesto y responde por el viaje. |
| Legalidad en carga general | No es viable, porque falta quién expida el manifiesto. Solo sirve para los productos del Decreto 2044. | Viable. La empresa aliada expide el manifiesto y responde por el viaje. | Viable. Trucker expide el manifiesto y responde por el viaje. |
| Capital requerido | Bajo | Bajo a medio | Alto: mínimo 1.000 SMMLV, o 250 si la conforman solo pequeños propietarios |
| Responsabilidad sobre la carga | Difusa, lo que es un riesgo | De la empresa aliada | Total de Trucker |
| Supervisión estatal | Alta incertidumbre | Indirecta, porque la carga la supervisan sobre la empresa | Directa: Supertransporte, SARLAFT y UGPP |
| Control de la experiencia | Alto | Medio | Alto |
| Velocidad para salir al mercado | No aplica | Alta | Baja |
| Ingreso potencial | No aplica | Medio: suscripción más tarifa por viaje | Alto en volumen, pero con margen estrecho y presión de caja |
| Ejemplos | MULERO, sin verificación | RODAR, FletX | Kamyon; Teclogi con su filial |

### 7.2 Recomendación

**Empezar con el modelo B, evolucionar hacia B ampliado y evaluar C cuando haya volumen.**

- **Fase 1, modelo B.** Las "empresas" del documento base son, en la práctica, **empresas de transporte habilitadas** y sus despachadores. Publican viajes en Trucker, los conductores los ven y los aceptan, la empresa expide el manifiesto y Trucker acompaña la ejecución.
- **Fase 2, B ampliado.** Los **generadores de carga** entran como clientes de la red. Publican su necesidad y una empresa habilitada aliada la toma y la ampara. Trucker sugiere qué empresa aliada puede hacerlo.
- **Fase 3, evaluar C.** Si el volumen y el margen lo justifican, Trucker puede constituir o adquirir una filial habilitada. Esto tiene que ir precedido de un análisis legal y financiero completo.
- **Nicho opcional, modelo A limitado.** Los productos del Decreto 2044 (agrícolas y materiales de construcción, entre otros) permiten la contratación directa. Pueden ser un nicho para un mercado directo, sujeto a validación legal.

### 7.3 Cómo funciona un viaje con el modelo B

1. La empresa habilitada crea el viaje en Trucker y se valida que el valor esté por encima del piso de referencia.
2. Trucker ofrece el viaje a los conductores compatibles: los cercanos, los que van de regreso hacia esa zona y los favoritos de la empresa.
3. El conductor acepta o hace una contraoferta, y la empresa elige a quién asignar.
4. La empresa expide el manifiesto en el RNDC, y Trucker se lo hace llegar al conductor por WhatsApp y por la aplicación.
5. Trucker acompaña el viaje: estados, ubicación, evidencias, tiempos de espera y novedades.
6. El conductor envía el cumplido y la empresa lo aprueba.
7. La empresa paga al propietario fuera de Trucker. Trucker registra la fecha comprometida y la confirmación de ambas partes, y alimenta con eso la reputación de pago.
8. Ambas partes se califican.

---

## 8. Actores y roles

### 8.1 Actores externos

| Actor | Descripción | Fase |
| --- | --- | --- |
| Conductor | Persona que maneja el vehículo. Puede o no ser el propietario. | MVP |
| Propietario | Dueño o poseedor del vehículo y titular del pago del flete. Puede tener uno o varios vehículos. | MVP |
| Hombre-camión | Propietario que también conduce su vehículo. Es el caso más frecuente. | MVP |
| Pequeña flota | Propietario con 2 o 3 vehículos que asigna conductores. | MVP básico, F2 completo |
| Empresa de transporte habilitada | Publica viajes, expide el manifiesto, paga al propietario y responde por el viaje. | MVP |
| Generador de carga | Dueño de la mercancía. Contrata a la empresa habilitada. | F2 |
| Destinatario | Recibe la carga y firma el cumplido. No necesita cuenta. | MVP (sin cuenta) |
| Aliados | Aseguradoras, entidades financieras, estaciones de servicio, empresas de monitoreo, parqueaderos, talleres, gremios y asociaciones. | F2 y F3 |

### 8.2 Roles dentro de una empresa

| Rol | Puede hacer |
| --- | --- |
| Administrador | Gestionar usuarios, datos de la empresa, verificación, facturación de Trucker y políticas (cancelación, pagos). |
| Despachador o coordinador | Crear y publicar viajes, elegir y asignar conductores, hacer seguimiento y aprobar cumplidos. |
| Tesorería | Registrar pagos y anticipos y atender reclamaciones de pago. |
| Consulta | Ver viajes e informes sin modificar nada. |

### 8.3 Roles internos de Trucker

| Rol | Responsabilidad |
| --- | --- |
| Verificación | Revisar documentos, antecedentes y casos dudosos. |
| Soporte | Atender a conductores y empresas por WhatsApp y por teléfono. |
| Operaciones | Vigilar la liquidez por corredor, los viajes sin asignar y los incidentes en ruta. |
| Cumplimiento y riesgo | Fraude, disputas, sanciones a usuarios, protección de datos y relación con autoridades. |
| Embajadores de campo | Inscripción asistida en puntos de cargue, parqueaderos y estaciones de servicio. |

### 8.4 Relaciones clave

- Un **conductor** puede estar vinculado a varios **vehículos**, pero solo tiene uno activo a la vez en modo flete.
- Un **vehículo** tiene un **propietario**, que recibe el pago, y uno o varios conductores autorizados.
- Un **propietario** debe aprobar que un conductor use su vehículo en Trucker.
- Una **empresa** puede tener una **red de confianza** de conductores favoritos que ven sus viajes primero.
- Un **viaje** puede tener uno o varios cupos (vehículos), y cada cupo tiene su propio conductor, manifiesto y seguimiento.

---

## 9. Alcance funcional

### 9.1 Registro e incorporación

- **[MVP]** Registro del conductor o del propietario por WhatsApp o por la aplicación, sin necesidad de instalarla al inicio.
- **[MVP]** Registro unificado para el hombre-camión, sin pasos duplicados.
- **[MVP]** Autorizaciones de tratamiento de datos claras, aceptadas una por una y con lenguaje sencillo: datos generales, ubicación, biometría opcional y consulta de antecedentes.
- **[MVP]** Envío de documentos con fotos tomadas desde WhatsApp, con indicaciones concretas ("la foto salió borrosa, tómela de nuevo con buena luz").
- **[MVP]** Registro de la empresa por un administrador, que después invita a sus despachadores.
- **[MVP]** Invitación de la empresa a sus conductores de confianza. Es clave para resolver la liquidez inicial.
- **[MVP]** Inscripción asistida por embajadores. El embajador acompaña el proceso, pero el conductor da su propio consentimiento.
- **[F2]** Programa de referidos entre conductores.

### 9.2 Verificación y confianza

**Niveles de verificación del conductor**, que se muestran a las empresas como insignias:

| Nivel | Requisitos | Qué permite |
| --- | --- | --- |
| Registrado | Datos básicos y número de WhatsApp confirmado | Ver viajes, sin postularse |
| Verificado | Identidad; licencia de servicio público con la categoría correcta; vehículo en el RUNT con servicio público y modalidad carga; SOAT y revisión técnico-mecánica vigentes; antecedentes revisados | Postularse y recibir viajes |
| Verificado plus (F2) | Lo anterior más historial en Trucker, referencias de empresas, seguridad social al día y, opcionalmente, GPS instalado | Viajes con requisitos altos (carga de alto valor, por ejemplo) |

**Experiencia.** Se distingue entre experiencia **declarada** y **verificada**. La verificada se apoya en la antigüedad de la licencia, en los viajes cumplidos en Trucker y en referencias de empresas.

**Funcionalidades:**

- **[MVP]** Verificación de documentos con revisión humana, apoyada en consultas a fuentes oficiales (RUNT, SIMIT y antecedentes).
- **[MVP]** Control de vencimientos con avisos a 30, 15 y 5 días. Al vencer un documento, el conductor deja de recibir viajes nuevos.
- **[MVP]** Verificación de empresas: NIT, cámara de comercio, habilitación vigente ante la Supertransporte, representante legal y listas restrictivas.
- **[MVP]** Datos operativos de la empresa: sedes, zonas de operación, orígenes y destinos frecuentes y tipos de carga habituales.
- **[F2]** Reverificación periódica de antecedentes y del estado de la habilitación.
- **[F2]** Consulta de sanciones de la Supertransporte a las empresas, visible según la política que se defina.
- **[F2]** Verificación de identidad al iniciar un viaje de alto valor (opcional y con consentimiento).

### 9.3 Vehículos y capacidades

- **[MVP]** Ficha del vehículo: placa, configuración (C2, C3, 3S3 y otras), carrocería, capacidad, fotos y documentos.
- **[MVP]** Equipamiento: carpa, equipo de frío, GPS, rampas, cadenas y otros.
- **[F2]** Habilitaciones especiales: mercancías peligrosas, carga extradimensionada y alimentos.
- **[F2]** Un propietario con varios vehículos gestiona sus conductores autorizados.

### 9.4 Publicación de viajes

Esta es la funcionalidad que la idea base llama "remitentes de viajes".

- **[MVP]** Creación del viaje con:
  - origen y destino (dirección y nombre del lugar como lo conocen los conductores);
  - fecha y hora de las citas de cargue y descargue;
  - tipo de carga, peso y volumen;
  - vehículo requerido (configuración y carrocería);
  - valor a pagar, anticipo y fecha de pago comprometida;
  - requisitos especiales y observaciones.
- **[MVP]** Piso de referencia del SICE-TAC para la ruta y el vehículo. No se puede publicar por debajo de él.
- **[MVP]** Dos modalidades de asignación:
  - **selección:** la empresa elige entre los interesados;
  - **inmediata:** el viaje se asigna al primer conductor verificado que confirma.
- **[MVP]** Publicación privada, solo para la red de confianza de la empresa, con apertura automática a toda la red después de un tiempo que define la empresa.
- **[MVP]** Edición del viaje. Si cambia el valor, la fecha, el origen, el destino o el peso, se avisa a los interesados y se les pide confirmar de nuevo.
- **[F2]** Viajes con varias paradas, cada una con su propia cita.
- **[F2]** Viajes con varios cupos (por ejemplo, diez tractomulas para la misma carga).
- **[F2]** Plantillas y viajes recurrentes.
- **[F2]** Información de la mercancía en dos niveles: una categoría general antes de asignar y el detalle después, para reducir el riesgo de robo planificado.

### 9.5 Modo flete y mapa de actividad

- **[MVP]** El conductor activa el modo flete para indicar que está disponible.
- **[MVP]** Radio de notificación configurable en kilómetros alrededor de su ubicación. Un valor inicial sugerido es 50 km, ajustable (supuesto).
- **[MVP]** Mapa de viajes disponibles cerca, con filtros por tipo de carga, vehículo, destino y valor.
- **[MVP]** Preferencias: rutas y destinos de interés, tipos de carga, días y horarios, valor mínimo aceptable y horario de silencio.
- **[F2]** Disponibilidad programada: "estaré libre en Buenaventura el jueves".
- **[F2]** Carga de regreso: al aceptar un viaje, el conductor recibe ofertas en su destino para la hora estimada de llegada.
- **[F2]** Para las empresas, un mapa agregado y anónimo de vehículos disponibles por zona y tipo ("hay 12 tractomulas disponibles a menos de 30 km de su origen").
- **[F2]** Zonas con carga frecuente, al estilo de las zonas de alta demanda de Uber.

### 9.6 Ofertas, negociación y asignación

- **[MVP]** La oferta llega por WhatsApp y por la aplicación con toda la información del Anexo C.
- **[MVP]** Respuestas con botones: "Me interesa", "No, gracias" y "Proponer otro valor".
- **[MVP]** Rechazar u omitir una oferta no penaliza. Cancelar después de aceptar sí afecta la reputación.
- **[MVP]** Orden de notificación:

 1. la red de confianza de la empresa;
 2. los conductores compatibles más cercanos;
 3. el resto, ampliando el radio.

- **[MVP]** Aviso de cierre a los demás interesados cuando el viaje se asigna.
- **[MVP]** Un conductor no puede tener dos viajes con horarios incompatibles.
- **[F2]** Contraofertas al estilo de inDrive, solo iguales o superiores al piso, con montos sugeridos en botones. La empresa acepta, rechaza o contrapropone una vez.
- **[F2]** Turnos o rotación opcional, para que la empresa reparta los viajes de forma equitativa entre su red.

### 9.7 Canal WhatsApp

Por WhatsApp el conductor puede:

- **[MVP]** Registrarse y enviar documentos.
- **[MVP]** Recibir ofertas y responderlas con botones.
- **[MVP]** Recibir la confirmación de la asignación y los documentos del viaje.
- **[MVP]** Reportar los estados del viaje con botones: "Voy en camino", "Llegué al cargue", "Cargado", "Llegué al descargue", "Entregado".
- **[MVP]** Enviar fotos del cumplido y de las novedades.
- **[MVP]** Consultar sus viajes y el estado de sus pagos.
- **[MVP]** Hablar con una persona en cualquier momento.
- **[MVP]** Recibir avisos de vencimiento de documentos.
- **[F2]** Enviar notas de voz que el sistema interpreta para acciones simples. Si no las entiende, ofrece opciones o pasa a una persona.
- **[F2]** Compartir su ubicación en tiempo real durante el viaje.

**Reglas del canal:**

- consentimiento previo del conductor;
- plantillas aprobadas para mensajes fuera de la ventana de 24 horas;
- límite de mensajes no esenciales para controlar costos y evitar saturación;
- respeto del horario de silencio;
- plan de contingencia si el número se suspende: aplicación, SMS y un número alterno.

### 9.8 Ejecución y seguimiento del viaje

- **[MVP]** Estados del viaje (ver [sección 10](#10-ciclo-de-vida-del-viaje)) visibles para la empresa y el conductor.
- **[MVP]** Registro de la hora y la ubicación de llegada al cargue y al descargue, y del inicio y el fin de cada operación. Es la evidencia para el pago por espera.
- **[MVP]** Aviso a ambas partes cuando la espera se acerca a 8 horas y cuando las supera.
- **[MVP]** Reporte de novedades con foto y descripción: retraso, avería, accidente, vía cerrada, retén, carga distinta a la publicada o rechazo en la entrega.
- **[F2]** Ubicación durante el viaje para la empresa, solo entre la confirmación y el cumplido.
- **[F2]** Alertas de pérdida de señal prolongada, de desvío de ruta y de detenciones largas, que la empresa configura.
- **[F2]** Recordatorios de descanso según las horas de conducción continua (alertas de fatiga).
- **[F2]** Transbordo: reasignar la carga a otro vehículo si hay una avería, con trazabilidad completa.

### 9.9 Documentos del viaje

- **[MVP]** La empresa adjunta el manifiesto, la remesa y la orden de cargue. Trucker se los entrega al conductor por WhatsApp y por la aplicación, y quedan disponibles sin conexión.
- **[MVP]** Cumplido digital: fotos de la remesa firmada y sellada, más observaciones de la entrega.
- **[MVP]** La empresa aprueba el cumplido o lo rechaza indicando el motivo.
- **[F2]** Registro de la entrega del cumplido físico cuando la empresa lo exige.
- **[F3]** Registro de contratación directa para los productos del Decreto 2044, si se habilita ese nicho.

### 9.10 Pagos y liquidación

En el MVP, Trucker **no recibe ni maneja dinero**. Los pagos ocurren entre la empresa y el propietario como hoy. Trucker registra los compromisos y las confirmaciones.

- **[MVP]** Antes de aceptar, el conductor ve el valor a pagar, el anticipo, un estimado de retenciones y del valor neto y la fecha máxima de pago.
- **[MVP]** La empresa marca el anticipo y el saldo como pagados, y el propietario confirma que los recibió.
- **[MVP]** Indicador de días promedio de pago de cada empresa, visible para los conductores.
- **[MVP]** Reclamación de pago no recibido, parcial o con descuentos no pactados, con las evidencias del viaje.
- **[F2]** Liquidación del pago por espera según los tiempos registrados.
- **[F2]** Información al conductor sobre sus derechos (plazo legal, intereses por mora, canales de queja ante la Supertransporte).
- **[F3]** Servicios financieros con aliados regulados: anticipos, pronto pago o crédito de combustible. Requieren revisión legal previa por el riesgo de "descuentos no permitidos".

### 9.11 Reputación y calificaciones

- **[MVP]** Calificación de ambas partes después del cumplido. Es ciega: ninguna parte ve la calificación de la otra hasta que ambas califican o vence el plazo.
- **[MVP]** Métricas objetivas del conductor: viajes cumplidos, puntualidad en las citas, cancelaciones y novedades atribuibles.
- **[MVP]** Métricas objetivas de la empresa: días promedio de pago, pagos a tiempo, cancelaciones, tiempo promedio de espera en sus sitios de cargue y reclamaciones.
- **[F2]** Comentarios moderados, sin datos personales ni lenguaje ofensivo.
- **[F2]** Insignias, como "paga a tiempo", "conductor puntual" o "cero cancelaciones".

### 9.12 Comunicación entre las partes

- **[MVP]** El contacto directo (teléfono o WhatsApp) entre la empresa y el conductor se habilita solo después de la asignación.
- **[F2]** Chat del viaje dentro de Trucker, con historial que sirve de evidencia en disputas.

### 9.13 Seguridad y emergencias

- **[MVP]** Botón de emergencia en la aplicación y por WhatsApp, que avisa a la empresa, a los contactos de emergencia del conductor y al equipo de Trucker.
- **[MVP]** Protocolo documentado para accidente, robo o piratería.
- **[F2]** Alertas de seguridad por corredor y zonas de riesgo.
- **[F2]** Parqueaderos seguros recomendados en ruta.
- **[F2]** Información de restricciones de circulación para vehículos de carga en festivos y en ciudades.

### 9.14 Panel de la empresa

- **[MVP]** Viajes en un tablero por estado: publicados, con interesados, asignados, en ruta, entregados, con novedad y cerrados.
- **[MVP]** Detalle del viaje: conductor, vehículo, documentos, estados, novedades, evidencias y cumplido.
- **[MVP]** Red de confianza: favoritos, conductores bloqueados y notas internas.
- **[MVP]** Usuarios y permisos de la empresa.
- **[F2]** Vencimientos de documentos de los conductores de su red.
- **[F2]** Informes de cumplimiento: valor mínimo, plazos de pago, tiempos de espera y alertas de fatiga. Ayudan a la empresa ante la Supertransporte.
- **[F2]** Mapa de viajes en curso.

### 9.15 Herramientas para propietarios de pequeñas flotas

- **[MVP]** Ver los vehículos, sus documentos y sus vencimientos.
- **[F2]** Asignar conductores a vehículos y recibir las ofertas en nombre de la flota.
- **[F2]** Ver ingresos por vehículo y por conductor.

### 9.16 Operación interna de Trucker

- **[MVP]** Bandeja de verificación con criterios documentados, decisión, motivo y apelación.
- **[MVP]** Atención de soporte por WhatsApp, con historial del usuario.
- **[MVP]** Gestión de reclamaciones y disputas.
- **[MVP]** Suspensión y reactivación de cuentas, siempre con un motivo.
- **[MVP]** Vista de liquidez por corredor: viajes publicados, asignados y sin asignar, y conductores disponibles.
- **[F2]** Detección de patrones de fraude: cuentas múltiples, placas repetidas, reportes de estafa.

### 9.17 Informes y analítica

- **Para el conductor [MVP]:** viajes, ingresos, kilómetros y pagos pendientes. **[F2]:** kilómetros en vacío y oportunidades de regreso aprovechadas.
- **Para la empresa [F2]:** costos por ruta, tiempos de asignación, cumplimiento de citas, tiempos de espera por sitio y desempeño de su red.
- **Para Trucker [MVP]:** los indicadores de la [sección 17](#17-indicadores-de-éxito).

### 9.18 Comunidad y alertas de vía

- **[F2]** Reportes de los conductores: derrumbes, cierres, bloqueos, retenes y estado de la vía, con confirmación de otros conductores y vencimiento automático.
- **[F3]** Comunidad: noticias del sector, cambios normativos explicados en lenguaje sencillo y capacitaciones.

### 9.19 Servicios de valor agregado con aliados

- **[F3]** Seguro por viaje para la mercancía o de responsabilidad civil.
- **[F3]** Combustible y peajes con descuento o a crédito.
- **[F3]** Anticipos y pronto pago con entidades reguladas, con revisión legal previa.
- **[F3]** Acompañamiento en el pago de la seguridad social.
- **[F3]** Talleres, llantas y repuestos en convenio.
- **[F3]** Capacitación, por ejemplo el curso de mercancías peligrosas.

**Regla.** Ningún servicio se cobra descontándolo del valor a pagar del viaje sin una autorización expresa y separada, y solo si la revisión legal confirma que es válido.

### 9.20 Generadores de carga (F2)

- Registro y verificación del generador.
- Publicación de necesidades de transporte, que toma una empresa habilitada aliada.
- Seguimiento de sus cargas y reportes.
- Calificación de la empresa de transporte.

### 9.21 Resumen del alcance por fase

| Módulo | MVP | F2 | F3 |
| --- | --- | --- | --- |
| Registro e incorporación | Completo básico | Referidos | |
| Verificación | Niveles registrado y verificado | Verificado plus y reverificación | |
| Publicación de viajes | Viaje simple, selección o inmediata, privado o abierto | Varias paradas, varios cupos, plantillas | |
| Modo flete | Radio, mapa, preferencias | Regreso, disponibilidad programada, mapa para empresas | |
| Ofertas y asignación | Aceptar o rechazar | Contraofertas, turnos | |
| WhatsApp | Flujo completo con botones | Notas de voz, ubicación en vivo | |
| Ejecución | Estados, tiempos de espera, novedades | Ubicación, alertas, transbordo | |
| Documentos | Manifiesto entregado, cumplido digital | Cumplido físico | Contratación directa |
| Pagos | Registro, confirmación, reputación de pago | Liquidación de esperas, derechos | Servicios financieros |
| Reputación | Calificación ciega y métricas objetivas | Comentarios e insignias | |
| Seguridad | Botón y protocolo | Zonas de riesgo, parqueaderos | |
| Panel de empresa | Viajes, red, usuarios | Cumplimiento, vencimientos, mapa | |
| Generadores | | Completo | |
| Valor agregado | | | Completo |

---

## 10. Ciclo de vida del viaje

### 10.1 Estados principales

| # | Estado | Lo provoca | Qué pasa |
| --- | --- | --- | --- |
| 1 | Borrador | Empresa | El viaje se está creando y nadie más lo ve. |
| 2 | Publicado | Empresa | Se valida el valor mínimo y se notifica a los conductores compatibles. |
| 3 | Con interesados | Conductores | Hay postulaciones o contraofertas pendientes. |
| 4 | Asignado | Empresa (o automático en modalidad inmediata) | Se avisa al conductor elegido y a los demás interesados que el viaje se cerró. |
| 5 | Confirmado | Conductor | El conductor ratifica y se habilita el contacto directo. |
| 6 | Documentado | Empresa | El manifiesto y la remesa están cargados y se entregan al conductor. |
| 7 | En camino al cargue | Conductor | Comienza el seguimiento. |
| 8 | En sitio de cargue | Conductor | Se registra la hora de llegada y empieza a contar el tiempo de espera. |
| 9 | Cargado y en tránsito | Conductor | Se registra el fin del cargue y el tiempo total de la operación. |
| 10 | En sitio de descargue | Conductor | Se registra la hora de llegada y empieza a contar el tiempo de espera. |
| 11 | Entregado | Conductor | Se envía el cumplido con fotos y empieza a correr el plazo de pago. |
| 12 | Cumplido aprobado | Empresa | Se confirma la fecha de pago del saldo. |
| 13 | Pagado | Empresa marca y propietario confirma | Alimenta la reputación de pago. |
| 14 | Cerrado | Automático tras las calificaciones o al vencer el plazo para calificar | El viaje pasa al historial. |

### 10.2 Estados excepcionales

| Estado | Cuándo ocurre | Qué pasa |
| --- | --- | --- |
| Expirado | Nadie se interesó o no hubo asignación antes de la cita | Se le sugiere a la empresa ampliar el radio, revisar el valor o republicar. |
| Cancelado | Lo cancela la empresa, el conductor o Trucker | Se registra el motivo y quién canceló. Se aplica la política de cancelación y el efecto en la reputación. |
| Con novedad | Hay un retraso, una avería, un bloqueo o un problema con la carga | El viaje sigue, pero queda marcado. Las partes acuerdan los pasos. |
| En emergencia | Se activó el botón de emergencia | Se ejecuta el protocolo y el viaje queda bajo atención prioritaria. |
| Reasignado | Hubo transbordo o cambio de conductor o de vehículo | Se conserva la trazabilidad de ambos tramos. |
| En disputa | Hay una reclamación de pago, de cumplido o de calificación | El viaje queda en mediación con las evidencias. |

---

## 11. Casuísticas

Cada tabla describe una situación concreta y la respuesta esperada de Trucker. Las respuestas que dependen de una decisión pendiente remiten a la [sección 20](#20-decisiones-abiertas).

### 11.1 Registro e incorporación (REG)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| REG-01 | El conductor solo usa WhatsApp y no quiere instalar la aplicación. | Puede registrarse, verificarse y trabajar por WhatsApp. La aplicación es opcional y aporta el mapa y el historial. |
| REG-02 | El conductor no es el propietario del vehículo. | Registra el vehículo indicando quién es el propietario. El propietario debe aprobar la vinculación por WhatsApp, porque es el titular del pago. |
| REG-03 | Un propietario tiene varios vehículos y conductores. | Tiene una cuenta de propietario y decide si las ofertas le llegan a él, a sus conductores o a ambos. |
| REG-04 | Un conductor maneja vehículos de distintos propietarios. | Puede estar vinculado a varios vehículos, pero solo uno puede estar activo en modo flete a la vez. |
| REG-05 | El hombre-camión es propietario y conductor. | Hace un registro unificado, sin pasos duplicados. |
| REG-06 | El conductor es extranjero. | Debe tener un documento migratorio vigente y una licencia válida en Colombia, y pasa por una revisión manual adicional. |
| REG-07 | Alguien intenta registrar una empresa cuyo NIT ya existe. | No se crea un duplicado. Se envía una solicitud de acceso al administrador existente. |
| REG-08 | Un despachador quiere unirse a la cuenta de su empresa. | Necesita la invitación o la aprobación del administrador. |
| REG-09 | Alguien se registra con documentos de otra persona. | La verificación de identidad lo detecta. La cuenta se bloquea y se reporta. |
| REG-10 | El conductor no tiene licencia de servicio público o no tiene la categoría necesaria. | Puede registrarse, pero no recibe ofertas hasta cumplir. Se le explica qué le falta. |
| REG-11 | El propietario no tiene cuenta bancaria. | El pago sigue siendo responsabilidad de la empresa. Trucker le informa opciones de cuentas digitales, sin manejar el dinero. |
| REG-12 | La inscripción la hace un embajador en un punto de cargue. | El embajador acompaña, pero las autorizaciones las da el propio conductor desde su número. |
| REG-13 | Se registra un menor de edad. | No es posible: la licencia de servicio público exige mayoría de edad. |
| REG-14 | El vehículo tiene placa particular (amarilla). | No es apto para el servicio público de carga. Su posible uso en el nicho del Decreto 2044 queda por validar legalmente. |
| REG-15 | El conductor no entiende un paso del registro. | Puede pedir ayuda en cualquier paso. Una persona lo atiende por WhatsApp o por llamada. |

### 11.2 Verificación y documentos del conductor (VER)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| VER-01 | Un documento está por vencer (SOAT, revisión técnico-mecánica o licencia). | Avisos a 30, 15 y 5 días. Al vencer, el conductor deja de recibir ofertas nuevas. |
| VER-02 | El SOAT vence antes de la cita de descargue de un viaje. | No se puede asignar ese viaje, porque el RNDC lo rechazaría. Se le informa al conductor el motivo. |
| VER-03 | La categoría de la licencia no corresponde al vehículo (por ejemplo, C2 para un articulado). | No se le muestran viajes para esa configuración. |
| VER-04 | El conductor tiene multas pendientes en el SIMIT. | Se le informa al conductor. Si se bloquea o solo se informa a la empresa es una decisión pendiente. |
| VER-05 | Los antecedentes tienen anotaciones. | Revisión humana con criterios escritos y no discriminatorios. Se comunica la decisión con su motivo y existe apelación. |
| VER-06 | El vehículo tiene la matrícula inactiva, es de servicio particular o tiene otra modalidad. | No es apto para recibir viajes. |
| VER-07 | La foto de un documento es ilegible o está incompleta. | Se pide reenviar ese documento específico, con instrucciones sencillas. |
| VER-08 | Los datos no coinciden entre documentos (por ejemplo, el nombre). | Revisión manual. Se le pide al conductor que aclare. |
| VER-09 | La verificación se demora. | El conductor ve el estado. Puede explorar viajes, pero no postularse. Hay un tiempo de respuesta objetivo. |
| VER-10 | Los años de experiencia que declara no se pueden comprobar. | Se muestran como "declarados", separados de los "verificados" (antigüedad de la licencia, viajes en Trucker). |
| VER-11 | El conductor pide ver o corregir sus datos. | Se atiende como un derecho de habeas data, dentro de los plazos legales. |
| VER-12 | Llega el momento de la reverificación periódica. | Se repiten las consultas de antecedentes. Si hay cambios, se revisa el caso. |

### 11.3 Verificación de empresas (EMP)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| EMP-01 | La empresa no tiene habilitación vigente. | No puede publicar viajes de carga general. |
| EMP-02 | La habilitación se cancela mientras la empresa opera. | Se suspenden las publicaciones nuevas y se avisa a los conductores con viajes asignados. |
| EMP-03 | La empresa tiene sanciones de la Supertransporte. | Se registra. Qué se muestra a los conductores es una decisión pendiente. |
| EMP-04 | Alguien se hace pasar por una transportadora real. | Se valida el NIT, la habilitación y el representante legal. El administrador debe demostrar su vínculo con la empresa. |
| EMP-05 | Un despachador se retira de la empresa. | El administrador revoca su acceso. Sus viajes en curso pasan a otro usuario de la empresa. |
| EMP-06 | La empresa entra en liquidación o cierra. | Los viajes en curso se terminan y los pagos pendientes quedan visibles. Se avisa a los conductores afectados. |

### 11.4 Publicación de viajes (PUB)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| PUB-01 | El valor del viaje está por debajo del piso del SICE-TAC. | No se permite publicar. Se muestra el piso de referencia. |
| PUB-02 | El viaje tiene varios puntos de cargue o de entrega. | Se publica como un viaje con varias paradas en orden, cada una con su cita (F2). |
| PUB-03 | La carga necesita varios vehículos. | Se publica un viaje con varios cupos. Cada vehículo tiene su conductor, su manifiesto y su seguimiento (F2). |
| PUB-04 | El viaje se repite cada semana. | Se usa una plantilla o una programación recurrente (F2). |
| PUB-05 | La carga es una mercancía peligrosa. | Solo se ofrece a conductores con el curso vigente y vehículos aptos, y exige póliza. Por ahora se ofrece solo por la aplicación, mientras se valida la política de WhatsApp. |
| PUB-06 | La carga es extradimensionada. | Exige registrar el permiso del INVÍAS y la póliza. |
| PUB-07 | La carga es refrigerada. | Exige un vehículo con equipo de frío y un rango de temperatura. |
| PUB-08 | La empresa edita el viaje cuando ya hay interesados. | Si cambian el valor, la fecha, la ruta o el peso, se avisa a los interesados y deben confirmar de nuevo. Si el valor baja, se anulan las postulaciones anteriores. |
| PUB-09 | El viaje no tiene interesados después de un tiempo. | Se le sugiere a la empresa ampliar el radio, revisar el valor o abrirlo a toda la red. Se avisa a conductores con regreso compatible. |
| PUB-10 | El viaje es urgente, para el mismo día. | Se marca como urgente, se notifica con prioridad y se sugiere la modalidad inmediata. |
| PUB-11 | La empresa quiere ofrecer el viaje solo a su red de confianza. | Se publica en privado y se abre a toda la red después del tiempo que defina la empresa. |
| PUB-12 | La carga es de alto valor. | Se exigen requisitos adicionales (verificado plus, GPS) y el detalle de la mercancía se oculta hasta la asignación. |
| PUB-13 | Un viaje parece duplicado o falso. | Se modera. Si se confirma, se sanciona a la empresa. |
| PUB-14 | La empresa publica un viaje de un generador cliente suyo. | Se muestra la empresa como responsable. El nombre del generador es opcional. |

### 11.5 Ofertas y modo flete (OFE)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| OFE-01 | El conductor está fuera del radio, pero va en ruta hacia el origen del viaje. | Se tiene en cuenta su destino declarado o el destino de su viaje actual (F2). |
| OFE-02 | El conductor tiene un viaje en curso. | Recibe ofertas de regreso desde su destino para la hora estimada de llegada (F2). |
| OFE-03 | El conductor no tiene señal. | Las ofertas quedan en espera. Al recuperar la señal ve las vigentes, y las vencidas aparecen marcadas. |
| OFE-04 | El conductor recibe demasiadas ofertas. | Hay un límite diario, un resumen agrupado y preferencias para afinar lo que recibe. |
| OFE-05 | Es el horario de silencio del conductor. | No se le envían ofertas, salvo que él lo autorice. |
| OFE-06 | El conductor rechaza muchas ofertas. | No se le penaliza. Se usan los rechazos para afinar sus preferencias. |
| OFE-07 | El conductor deja de responder durante días. | Se pausa su modo flete y se le pregunta si quiere reactivarlo. |
| OFE-08 | Varios conductores se interesan a la vez. | En modalidad de selección elige la empresa. En modalidad inmediata gana el primero que confirma. |
| OFE-09 | El viaje ya se asignó. | Los demás interesados reciben un aviso de cierre. |
| OFE-10 | Un conductor no verificado ve viajes. | Puede verlos para motivarse, pero no postularse. Se le indica qué le falta. |
| OFE-11 | La oferta llega mientras el conductor maneja. | Se le recuerda que responda con el vehículo detenido. Se puede ofrecer un aviso por voz opcional. |
| OFE-12 | Los mismos conductores ganan siempre los viajes de una empresa. | La empresa puede activar turnos o rotación (F2). |

### 11.6 Negociación y asignación (ASG)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| ASG-01 | El conductor acepta el valor publicado. | Queda preseleccionado y la empresa confirma, o se asigna automáticamente en modalidad inmediata. |
| ASG-02 | El conductor hace una contraoferta. | Solo se permite igual o por encima del piso. La empresa acepta, rechaza o contrapropone una vez. La contraoferta vence después de un plazo (F2). |
| ASG-03 | La empresa no responde a una postulación. | La postulación vence y el conductor queda libre para otros viajes. |
| ASG-04 | El conductor asignado se arrepiente antes del cargue. | Cancela indicando el motivo. El efecto en su reputación depende de la anticipación. El viaje se reabre a los demás interesados. |
| ASG-05 | El conductor no se presenta al cargue. | La empresa lo reporta y se reasigna rápido. Afecta la reputación, y la reincidencia lleva a suspensión. |
| ASG-06 | La empresa cancela cuando el conductor ya se desplazó. | Se aplica la política de cancelación tardía (reconocimiento de gastos) y afecta la reputación de la empresa. |
| ASG-07 | El conductor intenta aceptar dos viajes con horarios incompatibles. | No se permite. |
| ASG-08 | El viaje se asigna a un propietario con varios vehículos. | El propietario designa el vehículo y el conductor. Los documentos de ambos deben estar al día. |
| ASG-09 | Se cambia el conductor o el vehículo después de la asignación. | Requiere aprobación de la empresa y, si aplica, un nuevo manifiesto. |
| ASG-10 | El anticipo no se gira a tiempo. | El conductor puede no iniciar el viaje sin penalización. El hecho queda registrado en la reputación de la empresa. |
| ASG-11 | El manifiesto no está expedido a la hora del cargue. | Se le advierte al conductor que no debe salir sin él y se alerta a la empresa. |

### 11.7 Ejecución del viaje (EJE)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| EJE-01 | El conductor llega al cargue y la carga no está lista. | Se registra la llegada con hora y ubicación y empieza a contar el tiempo. Al acercarse a 8 horas se avisa a ambas partes, y al superarlas queda la evidencia para el pago por espera. |
| EJE-02 | La carga no corresponde a lo publicado (más peso, otro tipo o mal embalaje). | El conductor lo reporta con fotos. Si la diferencia es importante, puede rechazar el viaje sin penalización. La empresa decide cómo seguir. |
| EJE-03 | La carga excede el peso permitido. | El conductor no debe aceptarla. Se registra la novedad. |
| EJE-04 | El vehículo se vara por una avería. | Se reporta la novedad y el tiempo estimado de reparación. Si es necesario, se hace un transbordo a otro vehículo con trazabilidad (F2). |
| EJE-05 | Hay un accidente. | Botón de emergencia y protocolo: aviso a la empresa y a los contactos, datos de la aseguradora y registro de lo ocurrido. |
| EJE-06 | Hay un robo o un ataque de piratería. | Botón de emergencia y aviso a la empresa y a las autoridades según el protocolo. El viaje queda en emergencia. |
| EJE-07 | La vía está cerrada (derrumbe, paro o bloqueo). | Se reporta la novedad con una nueva hora estimada. No penaliza al conductor. Se genera una alerta para otros conductores (F2). |
| EJE-08 | El conductor pierde la señal por mucho tiempo. | La empresa ve "sin señal desde las…". Si la ausencia supera el umbral para esa zona, se escala (F2). |
| EJE-09 | El vehículo se desvía mucho de la ruta. | Se alerta a la empresa, si activó ese control (F2). |
| EJE-10 | Una autoridad detiene o inmoviliza el vehículo. | Se reporta la novedad con los documentos del viaje disponibles. |
| EJE-11 | El destinatario no está o no recibe la carga. | Se registra la espera en el descargue. La empresa da instrucciones. |
| EJE-12 | La entrega tiene novedades (faltantes, averías o rechazo parcial). | El cumplido se envía con observaciones y fotos. Si hay desacuerdo, se abre una disputa. |
| EJE-13 | El conductor lleva muchas horas manejando sin parar. | Se le recuerda descansar (F2). El registro sirve a la empresa para su gestión de fatiga. |
| EJE-14 | La empresa pide cambiar el destino en plena ruta. | El conductor debe aceptar el cambio. Se ajusta el valor si corresponde y se actualizan los documentos. |
| EJE-15 | Hay restricciones de circulación (festivo o ciudad). | Se informa con anticipación para planear el viaje (F2). |

### 11.8 Documentos del viaje (DOC)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| DOC-01 | El manifiesto tiene un error (placa o conductor). | La empresa lo corrige y Trucker entrega la versión vigente. |
| DOC-02 | El conductor necesita sus documentos sin conexión. | Quedan guardados en WhatsApp y en la aplicación, disponibles sin señal. |
| DOC-03 | La empresa exige el cumplido físico además del digital. | Se registra la entrega del físico como un paso adicional (F2). |
| DOC-04 | El conductor pierde los documentos en papel. | Dispone de la copia digital y la empresa puede reexpedirlos. |
| DOC-05 | La empresa rechaza el cumplido digital. | Indica el motivo y el conductor puede corregirlo o complementarlo. |

### 11.9 Pagos (PAG)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| PAG-01 | El conductor quiere saber cuánto le queda antes de aceptar. | Ve el valor a pagar, el anticipo, un estimado de retenciones y del valor neto y la fecha máxima de pago. |
| PAG-02 | La empresa marca un pago, pero el propietario dice que no lo recibió. | Se abre una reclamación y la empresa debe aportar el soporte del pago. |
| PAG-03 | La empresa paga después del plazo comprometido. | Se alerta a la empresa y se refleja en su indicador de días de pago. Se le informa al conductor sobre sus derechos (intereses por mora y canales de queja). |
| PAG-04 | El pago es parcial o tiene descuentos no pactados. | El conductor reclama con evidencia y Trucker media. La reincidencia lleva a la suspensión de la empresa. |
| PAG-05 | La empresa no reconoce el pago por espera. | Trucker aporta los tiempos registrados como evidencia para la reclamación. |
| PAG-06 | El conductor no es el propietario. | El pago va al propietario. El conductor ve el estado del pago solo si el propietario lo autoriza. |
| PAG-07 | El propietario cambia su cuenta bancaria. | Verificación reforzada y aviso por el canal registrado, porque es una de las formas más comunes de fraude. |
| PAG-08 | Una empresa acumula moras con varios conductores. | Alerta interna, aviso a los conductores y posible suspensión de sus publicaciones. |
| PAG-09 | El conductor necesita más anticipo por un imprevisto. | Puede enviar la solicitud a la empresa por Trucker y queda registrada. |

### 11.10 Reputación (REP)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| REP-01 | Una de las partes califica en represalia. | Las calificaciones son ciegas y se publican al mismo tiempo. Las métricas objetivas pesan más que las estrellas. |
| REP-02 | Un conductor nuevo no tiene historial. | Muestra la insignia de "nuevo" con su nivel de verificación. Las empresas pueden darle viajes de prueba. |
| REP-03 | Una de las partes no está de acuerdo con una calificación. | Puede pedir una revisión con argumentos. Se retira si viola las reglas (datos personales, ofensas). |
| REP-04 | Una persona crea varias cuentas para limpiar su reputación. | Se permite una cuenta por persona (cédula) y por vehículo (placa). Se detectan los duplicados. |
| REP-05 | El conductor cambia de vehículo. | La reputación es del conductor, no del vehículo. |

### 11.11 Fraude (FRA)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| FRA-01 | Una oferta falsa le pide dinero al conductor para "asegurar" el viaje. | Regla absoluta: ni Trucker ni las empresas cobran al conductor por acceder a un viaje. Se educa, se puede reportar con un botón y se sanciona. |
| FRA-02 | Un vehículo tiene la placa clonada. | Se cruzan los datos del RUNT con las fotos y el historial. Las alertas se revisan manualmente. |
| FRA-03 | Otra persona maneja en lugar del conductor asignado. | Verificación opcional de identidad al iniciar los viajes de alto valor. Sanción si se confirma. |
| FRA-04 | Un intermediario republica viajes de otras empresas. | Solo puede publicar la empresa responsable del viaje. Se detecta y se sanciona. |
| FRA-05 | Las partes se conocen en Trucker y siguen trabajando por fuera. | No se prohíbe, pero se pierden la reputación y las evidencias. Trucker debe ofrecer suficiente valor para que convenga quedarse. |
| FRA-06 | Alguien usa la información de la plataforma para planear el robo de una carga. | Se revela el mínimo de información antes de la asignación y se exige verificación reforzada para la carga de valor. |

### 11.12 Canal WhatsApp (WAP)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| WAP-01 | El conductor responde con texto libre o con una nota de voz. | Se interpreta lo básico. Si no se entiende, se ofrecen opciones o se pasa a una persona. |
| WAP-02 | El conductor pide hablar con una persona. | Siempre es posible, con un tiempo de respuesta objetivo. |
| WAP-03 | El conductor retira el consentimiento o bloquea el número. | Se le deja de escribir. Puede seguir usando la aplicación y se le explica cómo reactivar WhatsApp. |
| WAP-04 | El conductor cambia de número. | Recupera su cuenta verificando su identidad. |
| WAP-05 | El celular lo comparten varias personas de la familia. | Se le advierte. Las acciones sensibles (aceptar un viaje, cambiar la cuenta bancaria) requieren confirmación adicional. |
| WAP-06 | Hay que escribirle al conductor fuera de la ventana de 24 horas. | Solo con plantillas aprobadas. Las ofertas están diseñadas como plantillas. |
| WAP-07 | Meta suspende el número de Trucker. | Se activa el plan de contingencia: aplicación, SMS y número alterno. Se avisa a los usuarios. |
| WAP-08 | Suben los costos de mensajería. | Se limitan los mensajes no esenciales y se agrupan las notificaciones. Se revisa el modelo de costos. |

### 11.13 Cuentas y datos personales (CUE)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| CUE-01 | El usuario pide eliminar su cuenta. | Se elimina lo que no se deba conservar. Los registros de viajes que la ley exige se conservan durante el plazo legal. |
| CUE-02 | Un usuario es suspendido. | Se le explica el motivo y puede apelar. Una persona revisa la apelación. |
| CUE-03 | El conductor revoca el permiso de ubicación. | No puede usar el modo flete. Si tiene un viaje en curso, se informa a la empresa. |
| CUE-04 | El conductor no acepta la biometría. | Se le ofrece una verificación de identidad alternativa, sin perder acceso. |

### 11.14 Contexto del país (PAI)

| ID | Situación | Respuesta esperada |
| --- | --- | --- |
| PAI-01 | Hay un paro camionero nacional. | Se publica un aviso informativo, se pausan las ofertas en las zonas afectadas y no se penalizan los retrasos. Trucker se mantiene neutral. |
| PAI-02 | Hay alteración del orden público en un corredor. | Se alerta a los usuarios y la empresa puede pausar sus viajes en esa zona. |
| PAI-03 | Cambia la norma (por ejemplo, se actualiza el SICE-TAC). | Se actualiza el piso de referencia y se explica el cambio en lenguaje sencillo. |
| PAI-04 | Es temporada alta (cosechas o fin de año). | Se refuerzan las notificaciones y el soporte, y se monitorea la liquidez por corredor. |
| PAI-05 | Sube el ACPM o los peajes. | Se informa del impacto en el piso de referencia cuando el SICE-TAC se actualice. |

---

## 12. Reglas de negocio

| ID | Regla |
| --- | --- |
| RN-01 | Todo viaje de carga general debe estar a cargo de una empresa habilitada que expida el manifiesto antes del inicio del viaje. |
| RN-02 | No se publica ni se acepta un valor a pagar por debajo del piso del SICE-TAC aplicable. |
| RN-03 | Una contraoferta solo puede ser igual o mayor al piso. |
| RN-04 | Trucker es gratuito para conductores y propietarios. Nunca se descuentan comisiones del valor a pagar al propietario. |
| RN-05 | Ni Trucker ni las empresas pueden cobrarle al conductor por acceder a un viaje. |
| RN-06 | Solo se ofrece un viaje a conductores verificados cuyo vehículo, licencia y documentos cumplan los requisitos del viaje. |
| RN-07 | El SOAT y la revisión técnico-mecánica deben estar vigentes hasta la cita de descargue. |
| RN-08 | La categoría de la licencia debe corresponder a la configuración del vehículo: C2 para rígidos y C3 para articulados. |
| RN-09 | El vehículo debe ser de servicio público, de modalidad carga y con matrícula activa en el RUNT. |
| RN-10 | Al vencer un documento obligatorio, el conductor no recibe ofertas nuevas. Los avisos previos se envían a 30, 15 y 5 días. |
| RN-11 | Antes de aceptar, el conductor debe ver el valor a pagar, el anticipo y la fecha máxima de pago. Esa fecha no puede pasar de 5 días hábiles, salvo un pacto válido. |
| RN-12 | Las horas de llegada, de inicio y de fin del cargue y del descargue se registran con evidencia. Al superar 8 horas desde la cita, se marca el viaje para pago por espera. |
| RN-13 | Un conductor no puede tener asignados viajes con horarios incompatibles. |
| RN-14 | Rechazar u omitir una oferta no penaliza. Cancelar después de aceptar, o no presentarse, sí afecta la reputación. |
| RN-15 | La empresa que cancela después de que el conductor se desplazó aplica la política de cancelación tardía y su reputación se ve afectada. |
| RN-16 | La calificación es de ambas partes y ciega, dentro de un plazo después del cumplido. |
| RN-17 | En modo flete, la ubicación exacta del conductor no se comparte con las empresas. Durante un viaje se comparte solo con la empresa responsable, desde la confirmación hasta el cumplido. |
| RN-18 | Los datos de contacto entre las partes se revelan solo después de la asignación. |
| RN-19 | Los viajes de mercancías peligrosas o de carga extradimensionada exigen los requisitos legales del conductor, del vehículo y de las pólizas. |
| RN-20 | En WhatsApp siempre hay un camino visible para hablar con una persona. |
| RN-21 | Las ofertas respetan el horario de silencio que configure el conductor. |
| RN-22 | Las empresas deben tener la habilitación vigente para publicar viajes, y se verifica de nuevo periódicamente. |
| RN-23 | Cambiar la cuenta bancaria del propietario exige una verificación reforzada. |
| RN-24 | Se permite una cuenta por persona (cédula), por empresa (NIT) y por vehículo (placa). |
| RN-25 | Toda suspensión o rechazo de verificación se comunica con su motivo y se puede apelar ante una persona. |
| RN-26 | Antes de la asignación, la información de la mercancía se muestra a nivel general. El detalle se revela después. |
| RN-27 | Los servicios financieros o de terceros nunca se cobran mediante descuentos al valor a pagar sin una autorización expresa, separada y validada legalmente. |
| RN-28 | Trucker no recibe ni maneja dinero de los viajes en el MVP. |

---

## 13. Experiencia para el conductor

### 13.1 Principios de diseño

- **Lenguaje sencillo.** Sin anglicismos ni términos técnicos. Se usan las palabras del gremio: flete, cargue, descargue, cumplido, anticipo, standby.
- **Botones antes que escribir.** Cada decisión frecuente se resuelve con uno o dos toques.
- **Voz.** Se aceptan notas de voz y se ofrecen avisos por voz opcionales.
- **Letra grande y alto contraste**, pensadas para leerse bajo el sol y por personas con presbicia.
- **Montos y fechas claros.** Pesos con separador de miles, fechas con el día de la semana ("jueves 26 de noviembre") y horas en formato de 12 horas.
- **Lugares como los conocen.** "Bodega de Siberia, Funza", no solo una dirección.
- **Poco consumo de datos** y funcionamiento con señal intermitente.
- **Seguridad vial.** El Código Nacional de Tránsito sanciona usar el celular sin manos libres al conducir, así que nada exige interactuar en movimiento.
- **Respeto por el tiempo y el descanso.** Horario de silencio, límite de mensajes y resúmenes agrupados.
- **Trato respetuoso**, de "usted".

### 13.2 Incorporación asistida

- Embajadores en puntos de cargue, parqueaderos de carga y estaciones de servicio de los corredores piloto.
- Videos cortos (de menos de un minuto) que explican cada paso, enviados por WhatsApp.
- Línea de ayuda por llamada para quien lo prefiera.
- Alianzas con asociaciones de camioneros para jornadas de inscripción.

### 13.3 Qué debe saber el conductor antes de aceptar

Ver el **Anexo C**. Ninguna oferta debe llegar sin el valor, el anticipo, la fecha de pago y el nombre de la empresa con su reputación de pago.

### 13.4 Cómo se gana la confianza del conductor

- Que la primera experiencia sea un viaje real, bien pagado y pagado a tiempo.
- Que cada promesa de Trucker se cumpla y que, cuando algo falle, una persona responda.
- Que los conductores vean que Trucker los defiende ante los abusos: mora, esperas no pagadas y descuentos.
- Que otros conductores lo recomienden, porque los referidos y los embajadores son el canal más creíble.

---

## 14. Modelo de negocio

### 14.1 Quién paga

**Paga la empresa; el conductor no.** Hay tres razones:

1. La norma prohíbe los cobros y descuentos no permitidos al propietario, y ya hubo cargos contra una plataforma por eso.
2. La oferta de conductores es la más difícil de atraer y la más sensible al precio.
3. Los referentes que tuvieron éxito (Fretebras y TruckPad) fueron gratuitos para el camionero.

### 14.2 Fuentes de ingreso por fase

| Fase | Fuente | Descripción |
| --- | --- | --- |
| MVP (piloto) | Gratis o con descuento para las empresas ancla | Prioridad: aprender y generar liquidez. Se acuerda un precio futuro desde el inicio. |
| F2 | Suscripción para empresas | Planes según el número de usuarios, de viajes o de funcionalidades (informes de cumplimiento, mapa de disponibilidad). |
| F2 | Tarifa por viaje asignado | Un cobro a la empresa por cada viaje asignado con éxito por la red de Trucker. Una alternativa o un complemento de la suscripción. |
| F2 | Servicios para generadores | Suscripción o tarifa por el acceso a empresas aliadas y la trazabilidad. |
| F3 | Comisiones de aliados | Seguros, combustible, financiación y talleres. Las paga el aliado, no el conductor. |
| F3 | Información agregada | Índices de precios, tiempos de espera y corredores, de forma anónima y agregada, respetando la protección de datos. |
| F3 (opcional) | Margen del flete | Solo si Trucker se habilita (modelo C). |

### 14.3 Qué no hacer

- Descontar comisiones del valor a pagar al propietario.
- Cobrarle al conductor por ver o acceder a viajes.
- Ofrecer "pronto pago" con descuento sin revisión legal.
- Subsidiar fletes para ganar volumen, porque compra volumen sin lealtad.
- Manejar el dinero de terceros sin analizar antes la regulación financiera.

### 14.4 Costos principales

Son costos de negocio, no técnicos:

- verificación de documentos y antecedentes (consultas y revisión humana);
- mensajería de WhatsApp (costo por mensaje);
- soporte humano por WhatsApp y por teléfono;
- embajadores de campo y adquisición de usuarios;
- asesoría legal, tributaria y de protección de datos;
- seguros propios de la operación;
- equipo de operaciones y de riesgo.

### 14.5 Economía por viaje a validar

- Costo de adquirir un conductor verificado y una empresa activa.
- Viajes por empresa al mes y por conductor al mes.
- Porcentaje de viajes publicados que se asignan.
- Costo de mensajería y de soporte por viaje.
- Ingreso por viaje y por empresa al mes.
- Retención de empresas y de conductores a 30, 90 y 180 días.

---

## 15. Estrategia de lanzamiento

### 15.1 Resolver el arranque en frío

En un mercado de dos lados, sin viajes no llegan conductores y sin conductores no llegan viajes. La estrategia recomendada es **"vienen por la herramienta y se quedan por la red"**:

1. Conseguir de 3 a 5 **empresas ancla**: transportadoras habilitadas pequeñas o medianas en el corredor piloto.
2. Esas empresas usan Trucker como herramienta para gestionar sus viajes con los conductores que ya conocen, y los **invitan a Trucker**.
3. Esos conductores reciben viajes de su empresa y, después, de otras empresas de la red.
4. Las nuevas empresas llegan porque en Trucker ya hay conductores verificados disponibles.

### 15.2 Corredor piloto

- **Candidatos:** Valle–Bogotá, Cundinamarca–Bogotá o Valle–Antioquia. Concentran la carga y son los más desbalanceados, lo que permite probar la carga de regreso.
- **Criterio de elección:** donde se consigan las empresas ancla y donde haya un punto físico para los embajadores.
- **Alcance:** empezar con uno o dos corredores, no con todo el país.

### 15.3 Adquisición de conductores

- Invitaciones de las empresas ancla.
- Embajadores en puntos de cargue, parqueaderos, estaciones de servicio y básculas del corredor.
- Referidos entre conductores, con incentivos no monetarios o servicios de aliados.
- Asociaciones y agremiaciones de camioneros.
- Presencia respetuosa en las comunidades existentes, sin enviar mensajes no solicitados.
- Radio regional y emisoras que escuchan los camioneros.

### 15.4 Adquisición de empresas

- Venta directa a transportadoras pequeñas y medianas sin herramienta propia.
- Mensaje: "consiga vehículo verificado más rápido y cumpla el Decreto 1017 sin papeleo".
- Gremios del transporte y eventos del sector.
- Testimonios de las empresas ancla.

### 15.5 Mensajes clave

- **Para el conductor:** "Carga cerca, de ida y de regreso, desde su WhatsApp. Sepa cuánto y cuándo le pagan antes de aceptar. Gratis."
- **Para la empresa:** "Vehículos verificados cuando los necesita, y cumplimiento del valor mínimo, los plazos y los tiempos de espera sin trabajo extra."
- **Para el sector:** "Más formalidad y menos viajes vacíos. No bajamos fletes: hacemos que se paguen bien y a tiempo."

---

## 16. Hoja de ruta por fases

### Fase 0. Validación

**Objetivo:** confirmar el problema, el modelo y la viabilidad legal antes de construir.

- Entrevistas con al menos 30 conductores y propietarios y con 10 empresas de transporte del corredor candidato.
- Concepto legal sobre el modelo B, los cobros a las empresas, el manejo de datos y el nicho del Decreto 2044.
- Concepto tributario sobre las retenciones y la facturación.
- Búsqueda de marca en la SIC y decisión sobre el nombre.
- Prueba manual (sin producto): coordinar viajes reales de una empresa ancla con conductores por WhatsApp, operado por personas, para medir la disposición a usarlo.
- Revisión de la competencia en las tiendas de aplicaciones (descargas, calificaciones, quejas) y una prueba directa de FletX y RODAR.
- Confirmar las tarifas de WhatsApp vigentes para Colombia.

**Criterio de salida:**

- empresas ancla comprometidas para el piloto;
- concepto legal favorable al modelo;
- nombre definido;
- evidencia de que los conductores responden por WhatsApp.

### Fase 1. MVP en el corredor piloto

**Objetivo:** demostrar que se pueden asignar viajes reales con confianza y que ambas partes repiten.

Incluye todo lo marcado como **[MVP]** en la [sección 9](#9-alcance-funcional):

- registro y verificación;
- publicación simple;
- modo flete con radio y mapa;
- ofertas y respuestas por WhatsApp;
- estados del viaje y tiempos de espera;
- cumplido digital;
- registro de pagos y reputación de pago;
- calificación;
- botón de emergencia;
- panel básico de la empresa;
- operación interna.

**Criterio de salida:**

- las metas de liquidez y de repetición de la [sección 17](#17-indicadores-de-éxito) se cumplen durante varias semanas seguidas;
- se validó la disposición a pagar de las empresas.

### Fase 2. Crecimiento

**Objetivo:** ampliar corredores, profundizar la propuesta de valor y empezar a cobrar.

- Contraofertas, carga de regreso, disponibilidad programada y mapa para las empresas.
- Viajes con varias paradas y varios cupos, y plantillas.
- Ubicación en viaje, alertas, transbordo y alertas de fatiga.
- Liquidación de esperas, informes de cumplimiento y derechos del conductor.
- Entrada de los generadores de carga (modelo B ampliado).
- Alertas de vía y comunidad.
- Suscripción o tarifa por viaje para las empresas.
- Expansión a nuevos corredores.

**Criterio de salida:**

- unidad económica positiva por empresa;
- crecimiento sostenido de viajes;
- presencia en varios corredores.

### Fase 3. Ecosistema

**Objetivo:** convertir a Trucker en la plataforma de trabajo del camionero y de la pequeña transportadora.

- Servicios de aliados: seguros, combustible, financiación, talleres, seguridad social y capacitación.
- Evaluación del modelo C (filial habilitada).
- Nicho de contratación directa (Decreto 2044), si se valida.
- Cobertura nacional.
- Información agregada del sector.

---

## 17. Indicadores de éxito

Las metas son hipótesis iniciales que se deben calibrar en el piloto.

| Dimensión | Indicador | Meta inicial sugerida (supuesto) |
| --- | --- | --- |
| Liquidez | Viajes publicados que se asignan | Más del 70 % |
| Liquidez | Tiempo hasta el primer interesado | Menos de 30 minutos |
| Liquidez | Tiempo hasta la asignación | Menos de 4 horas en viajes programados |
| Oferta | Conductores verificados activos por semana en el corredor | Por definir según el volumen de las empresas ancla |
| Oferta | Tiempo de verificación de un conductor | Menos de 24 horas |
| Oferta | Registros que terminan la verificación | Más del 60 % |
| Demanda | Empresas activas que publican cada semana | Las empresas ancla, más crecimiento mes a mes |
| Calidad | Viajes cumplidos sin novedad atribuible | Más del 90 % |
| Calidad | Cancelaciones tardías y ausencias | Menos del 5 % |
| Pagos | Pagos dentro del plazo comprometido | Más del 90 % |
| Pagos | Días promedio de pago | 5 días hábiles o menos |
| Espera | Tiempo promedio de cargue y descargue | Tendencia a la baja; menos de 8 horas |
| Canal | Interacciones del conductor por WhatsApp | Medir sin meta (valida la hipótesis central) |
| Retención | Conductores que hacen un segundo viaje en 30 días | Más del 50 % |
| Retención | Empresas activas a los 90 días | Más del 70 % |
| Impacto | Viajes de regreso conseguidos por Trucker | Medir desde F2 |
| Satisfacción | Recomendación neta (NPS) por actor | Positiva y creciente |
| Negocio | Ingreso por viaje frente a costo por viaje (mensajería, verificación, soporte) | Positivo en F2 |

---

## 18. Riesgos y mitigaciones

| Riesgo | Probabilidad | Impacto | Mitigación |
| --- | --- | --- | --- |
| El modelo de operación incumple la norma de transporte | Media | Alto | Modelo B, concepto legal en la Fase 0, seguimiento normativo permanente. |
| Sanción por cobros o descuentos al propietario | Media | Alto | Gratuito para el conductor y cobro a la empresa (RN-04 y RN-27). |
| No se logra la liquidez inicial | Alta | Alto | Empresas ancla que traen su red, uno o dos corredores, prueba manual previa. |
| FletX u otro actor grande reacciona o entra al segmento | Alta | Medio | Diferenciarse en WhatsApp, transparencia de pagos y cumplimiento; enfocarse en pequeñas y medianas transportadoras. |
| Conflicto de marca con "Global Trucker" u otros | Alta | Medio | Búsqueda en la SIC y cambio de nombre antes del lanzamiento. |
| Las partes siguen trabajando por fuera de la plataforma | Alta | Medio | Valor continuo: evidencias, reputación, documentos, regreso y servicios. Cobro por suscripción en lugar de solo por transacción. |
| Fraude (empresas falsas, suplantación, estafas al conductor) | Media | Alto | Verificación de ambas partes, RN-05, reportes y operación de riesgo. |
| Robo de carga con información de la plataforma | Baja | Alto | Información en dos niveles y verificación reforzada para la carga de valor. |
| Incidente grave en un viaje (accidente, muerte) | Media | Alto | Protocolo de emergencia, términos claros sobre la responsabilidad, comunicación preparada. |
| Meta cambia precios o políticas o suspende el número | Media | Alto | Canales alternos (aplicación y SMS), control del volumen de mensajes, cumplimiento estricto de las políticas. |
| Baja adopción tecnológica de los conductores | Media | Alto | WhatsApp primero, inscripción asistida, embajadores, voz. |
| Paros y alteraciones del orden público | Media | Medio | Neutralidad, avisos y pausas por zona, sin penalizar retrasos. |
| Costos de verificación y de soporte mayores de lo previsto | Media | Medio | Verificación por niveles y automatización progresiva, medidas desde el piloto. |
| Incumplimiento en protección de datos | Baja | Alto | Autorizaciones por finalidad, biometría opcional, política de tratamiento y revisión legal. |
| Dependencia de pocas empresas ancla | Media | Medio | Diversificar las empresas desde la Fase 2. |
| Ciclo bajo del mercado de fletes (caída de la demanda) | Media | Medio | Ingresos por suscripción y no solo por volumen; costos variables. |
| Cambios normativos (SICE-TAC, RNDC, plataformas) | Media | Medio | Seguimiento normativo, relación con gremios y diseño flexible de las reglas. |

---

## 19. Supuestos a validar

| # | Supuesto | Cómo validarlo | Señal de éxito |
| --- | --- | --- | --- |
| S-01 | Los conductores prefieren gestionar viajes por WhatsApp antes que por una aplicación. | Entrevistas y prueba manual de la Fase 0 | La mayoría responde y completa los pasos por WhatsApp. |
| S-02 | Las pequeñas y medianas transportadoras tienen dificultad real para conseguir vehículo a tiempo. | Entrevistas y datos de sus despachos | Reportan horas perdidas o viajes caídos por falta de vehículo. |
| S-03 | Las empresas pagarían por la herramienta. | Cartas de intención y precio acordado con las empresas ancla | Al menos la mitad de las empresas ancla acepta un precio futuro. |
| S-04 | La reputación de pago influye en la decisión del conductor. | Pruebas con y sin el indicador | Los conductores prefieren a las empresas con mejor indicador. |
| S-05 | Los regresos vacíos son relevantes en el corredor piloto. | Datos de las empresas ancla y de los conductores | Una proporción importante de los viajes regresa vacía. |
| S-06 | Las empresas compartirían su red de conductores en Trucker. | Conversación con las empresas ancla | Invitan a sus conductores. |
| S-07 | El registro de tiempos de espera es valioso para ambas partes. | Piloto | Los conductores lo usan y las empresas no lo rechazan. |
| S-08 | El costo de verificación por conductor es razonable. | Medición en el piloto | El costo es compatible con el ingreso esperado por conductor. |
| S-09 | Un radio de 50 km es un buen valor inicial. | Datos del piloto | Equilibrio entre el número de ofertas y su pertinencia. |
| S-10 | La negociación de precio aporta valor en los fletes. | Prueba en la F2 | Más viajes asignados sin conflictos adicionales. |

---

## 20. Decisiones abiertas

| # | Decisión | Opciones | Recomendación |
| --- | --- | --- | --- |
| D-01 | Modelo de operación | A, B o C ([sección 7](#7-modelo-de-operación)) | **B**, con evolución a B ampliado y evaluación posterior de C. |
| D-02 | Nombre y marca | Mantener "Trucker" o cambiar | Cambiar a un nombre distintivo tras la búsqueda en la SIC. |
| D-03 | Cómo cobrar | Suscripción, tarifa por viaje o mixto | Gratis en el piloto. Después, una suscripción con un componente por viaje. |
| D-04 | Negociación desde el MVP | Sí o no | No en el MVP (precio publicado), sí en la F2 con piso. |
| D-05 | Multas en el SIMIT | Bloquear, informar a la empresa o solo informar al conductor | Informar al conductor y mostrar un indicador a la empresa, sin bloquear. Validar con las empresas. |
| D-06 | Política de cancelación tardía | Sin compensación, compensación fija o pactada por la empresa | Que cada empresa declare su política al publicar, con un mínimo definido por Trucker. |
| D-07 | Contacto directo entre las partes | Número visible tras la asignación o comunicación siempre a través de Trucker | Número visible tras la asignación (es la costumbre del gremio), más chat del viaje en la F2. |
| D-08 | Manejo de dinero | Nunca, con aliados regulados o directamente | Nunca en el MVP. En la F3, solo con aliados regulados. |
| D-09 | Carga liviana y urbana | Incluir o excluir | Excluir al inicio: la competencia (inDrive Fletes) es fuerte y el problema es distinto. |
| D-10 | Mercancías peligrosas | Desde el MVP o después | Después (F2), por los requisitos adicionales y la política de WhatsApp. |
| D-11 | Visibilidad de las sanciones de las empresas | Mostrar, ocultar o resumir | Mostrar un indicador resumido y validarlo legalmente. |
| D-12 | Corredor piloto | Valle–Bogotá, Cundinamarca–Bogotá o Valle–Antioquia | Definirlo según dónde estén las empresas ancla. |
| D-13 | Nivel mínimo para operar | Solo verificado o permitir registrados con restricciones | Solo verificado para postularse. Los registrados solo ven viajes. |
| D-14 | Aplicación para empresas | Solo panel web o también aplicación móvil | Definirlo en el diseño de producto según cómo trabajan los despachadores. |

---

## 21. Fuera de alcance

Esto queda fuera por ahora:

- transporte internacional de carga (Comunidad Andina, fronteras);
- última milla y mensajería urbana;
- transporte de pasajeros;
- mudanzas de hogares;
- recibir o manejar dinero de los viajes;
- que Trucker expida manifiestos o actúe como empresa de transporte (posible en la F3);
- un sistema completo de gestión de flotas (mantenimiento, inventarios, nómina);
- rastreo satelital propio con dispositivos físicos;
- las decisiones técnicas de construcción del producto, que van en un documento posterior.

---

## 22. Glosario

| Término | Definición |
| --- | --- |
| ACPM | Combustible diésel. Es el principal costo variable del camión. |
| Anticipo | Parte del flete que se paga antes o al inicio del viaje. |
| Cargue y descargue | Operaciones de subir la mercancía al vehículo y de bajarla. |
| Configuración vehicular | Tipo de vehículo según sus ejes y si es rígido o articulado: C2, C3, 2S2, 3S2, 3S3 y otras. Ver el Anexo A. |
| Cumplido | Prueba de entrega: la remesa firmada y sellada por el destinatario. |
| Decreto 1017 de 2025 | Norma que modificó las reglas del transporte de carga: valor mínimo, plazos de pago y tiempos de cargue y descargue, entre otras. |
| Decreto 2044 de 1988 | Norma que permite la contratación directa entre generador y propietario para ciertos productos. |
| Despachador | Persona que asigna los vehículos a los viajes de una empresa. |
| Empresa habilitada | Empresa autorizada por el Ministerio de Transporte para prestar el servicio público de carga y vigilada por la Supertransporte. |
| Flete | Precio del transporte de la carga. |
| FOPAT | Destino de una retención del 0,1 % sobre el flete en vehículos de más de 10,5 toneladas. Validar el detalle con un contador. |
| Generador de carga | Dueño de la mercancía que necesita transportarla. |
| Hombre-camión | Propietario que conduce su propio vehículo. |
| INVÍAS | Instituto Nacional de Vías. Otorga los permisos para la carga extradimensionada. |
| Manifiesto Electrónico de Carga (MEC) | Documento obligatorio de cada viaje, expedido por la empresa habilitada en el RNDC. |
| Modo flete | Estado en el que el conductor indica que está disponible para recibir ofertas. |
| Piratería terrestre | Robo de mercancía o de vehículos de carga en las vías. |
| Placa blanca | Placa de los vehículos de servicio público. La amarilla corresponde a los particulares. |
| Remesa terrestre de carga | Documento que respalda el contrato de transporte de la mercancía. |
| Retorno o viaje en vacío | Trayecto que el camión recorre sin carga, por lo general al regresar. |
| RNDC | Registro Nacional de Despachos de Carga, el sistema del Ministerio de Transporte. |
| RUNT | Registro Único Nacional de Tránsito: vehículos, licencias y conductores. |
| SARLAFT | Sistema de administración del riesgo de lavado de activos y financiación del terrorismo. |
| SICE-TAC | Sistema que calcula los costos eficientes del transporte de carga. Desde 2025 es un mínimo obligatorio. |
| SIMIT | Sistema de información de multas de tránsito. |
| SISCONMP | Sistema de registro de los cursos de conductores de mercancías peligrosas. |
| SMMLV / SMDLV | Salario mínimo mensual o diario legal vigente. |
| SOAT | Seguro obligatorio de accidentes de tránsito. |
| Standby | Tiempo de espera del vehículo en cargue o descargue, y el pago que se reconoce por ese tiempo. |
| Supertransporte | Superintendencia de Transporte, la entidad de vigilancia y control. |
| UGPP | Entidad que vigila los aportes a la seguridad social. |

---

## 23. Referencias

Fuentes consultadas en noviembre de 2026. Las marcadas como secundarias deben confirmarse en la fuente primaria antes de usarlas para decidir.

### Regulación

- Decreto 1079 de 2015 modificado por el Decreto 1017 de 2025 (SISJUR): <https://www.alcaldiabogota.gov.co/sisjur/normas/Norma1.jsp?i=190858>
- Decreto 1079 de 2015 (normograma): <https://cancilleria.gov.co/sites/default/files/Normograma/docs/decreto_1079_2015_pr016.htm>
- Resolución RNDC 20263040016075 de 2026: <https://plc.mintransporte.gov.co/Portals/0/Documentos/04_RESOLUCION%20RNDC%20No.%2016075%202026.pdf?ver=2026-05-06-085446-740>
- Posición del Ministerio de Transporte sobre plataformas (2014): <https://mintransporte.gov.co/publicaciones/3960/ministerio-fija-posicion-frente-a-utilizacion-de-plataformas-tecnologicas-para-servicio-de-transporte/>
- Circular de la Supertransporte sobre el SICE-TAC (2024): <https://supertransporte.gov.co/documentos/2024/Septiembre/Despacho_01/120245330000034_00001_Circular_Externa_SICETAC_firmado.pdf>
- Circular de la Supertransporte a generadores de carga (2024): <https://www.supertransporte.gov.co/documentos/2024/Diciembre/Juridica_26/120245330000064_00001_Circular_Externa_Generadores_de_Carga_reporte_SICE_TAC.pdf>
- Actuación de la Supertransporte sobre descuentos de pronto pago (2025): <https://www.supertransporte.gov.co/documentos/2025/diciembre/NotificacionesRIA_14/14802_anexotecnico.pdf>
- Proyecto de ley 430 de 2026 sobre plataformas (pasajeros): <https://www.camara.gov.co/wp-content/uploads/2026/10/proyectos-ley/documentos/proyecto-36512/P.L.430-2026SC-.pdf>
- Guía de la UGPP para transportadores independientes (2026): <https://www.ugpp.gov.co/wp-content/uploads/2026/01/ABC-Trabajador-Independiente-Cuenta-Propia-Actividad-Transporte-Publico-Carga.pdf>
- Seguros obligatorios de responsabilidad civil (Fasecolda): <https://www.fasecolda.com/wp-content/uploads/SEGUROS-OBLIGATORIOS-DE-RESPONSABILIDAD-CIVIL-EN-COLOMBIA-ACTUALIZADO-1.pdf>
- Pesos por configuración, Resolución 4100 de 2004: <https://www.funcionpublica.gov.co/eva/gestornormativo/norma_pdf.php?i=36620>
- Registro Nacional de Bases de Datos, Decreto 090 de 2018: <https://www.funcionpublica.gov.co/eva/gestornormativo/norma_pdf.php?i=85039>
- Circular 002 de 2024 de la SIC (IA y datos personales): <https://sedeelectronica.sic.gov.co/sites/default/files/normativa/Circular%20Externa%20No.%20002%20del%2021%20de%20agosto%20de%202024.pdf>
- Ley 2300 de 2023: <https://normativa.colpensiones.gov.co/colpens/compilacion/docs/ley_2300_2023.htm>
- SARLAFT en la Supertransporte (secundaria): <https://www.perezllorca.com/es-co/actualidad/boletin/superintendencia-de-transporte-modifica-sarlaft-nuevos-sujetos-obligados-y-plazos-extendidos/>
- Retención en la fuente en transporte de carga (secundaria): <https://www.fenalco.com.co/blog/juridico-2/notijuridico-008-la-dian-emitio-concepto-sobre-la-tarifa-de-retencion-en-la-fuente-del-transporte-de-carga-por-carretera-8636>
- Retención del 0,1 %, Concepto DIAN 12605 de 2026 (secundaria): <https://accounter.co/normatividad/retencion-del-01-en-el-transporte-de-carga-para-el-simple-y-operaciones-con-flota-propia-concepto-dian-12605-de-2026>

### Mercado

- Carga movilizada en 2025 (Ministerio de Transporte): <https://mintransporte.gov.co/publicaciones/12268/mintransporte-colombia-movilizo-mas-de-151-millones-de-toneladas-de-carga-en-2025-y-crecio-37/>
- Edad del parque automotor de carga (La República): <https://www.larepublica.co/economia/colfecar-revelo-que-la-edad-promedio-de-los-vehiculos-de-carga-en-colombia-es-21-anos-4228080>
- Viajes frente a toneladas, estudio UPB (Portafolio): <https://www.portafolio.co/economia/colombia-mueve-mas-camiones-con-menos-carga-los-viajes-crecieron-28-8-y-el-peso-apenas-11-6-entre-2022-y-504777>
- Viajes en vacío, Universidad de los Andes (secundaria): <https://thelogisticsworld.com/actualidad-logistica/casi-69-de-los-viajes-en-colombia-se-hacen-vacios-y-sin-carga-universidad-de-los-andes>
- Edad de los conductores (Portafolio): <https://www.portafolio.co/economia/vicepresidente-llevara-al-sena-la-propuesta-de-formar-conductores-de-carga-y-entregarles-la-licencia-gratuita-503677>
- Escasez de conductores de carga (Portafolio): <https://www.portafolio.co/negocios/industrias/escasez-de-conductores-de-carga-en-colombia-por-auge-de-plataformas-digitales-641832>
- Intermediación en el flete (Semana): <https://www.semana.com/economia/macroeconomia/articulo/asi-va-el-agarron-entre-el-mintransporte-y-la-andi-por-la-tabla-de-fletes/202122/>
- Plazos de pago y anticipos (Portafolio): <https://www.portafolio.co/negocios/industrias/colfecar-pide-austeridad-al-gobierno-en-vez-de-subirle-al-acpm-o-a-la-gasolina-613594>
- Quiebras de transportadoras (Portafolio): <https://www.portafolio.co/negocios/empresas/empresas-de-transporte-en-riesgo-colfecar-reporta-174-quiebras-y-advierte-mas-cierres-en-colombia-640180>
- Críticas de Colfecar al Decreto 1017 (Portafolio): <https://www.portafolio.co/negocios/industrias/colfecar-critica-el-decreto-1017-mayores-costos-y-trabas-para-el-transporte-de-carga-en-colombia-640551>
- Socialización del Decreto 1017 (La República): <https://www.larepublica.co/economia/mintransporte-socializo-el-decreto-1017-de-2025-que-regula-el-transporte-de-carga-4234978>
- Multas por pagar debajo del SICE-TAC (Portafolio): <https://www.portafolio.co/economia/gobierno/galletas-noel-y-otras-dos-empresas-a-pagar-mas-de-1-500-millones-de-pesos-a-supertransporte-561493>
- Precio del ACPM (La República): <https://www.larepublica.co/economia/el-gobierno-nacional-anuncio-que-mantiene-estables-los-precios-de-la-gasolina-y-acpm-4515626>
- Piratería terrestre (Autocosmos): <https://noticias.autocosmos.com.co/2026/09/04/asopartes-pide-reforzar-la-seguridad-en-las-rutas-de-carga-de-colombia>
- Seguridad en rutas de carga (CONtexto Ganadero): <https://www.contextoganadero.com/economia/lanzan-plan-de-choque-para-proteger-al-gremio-de-transportadores-en-rutas-estrategicas-del-pais>
- Paros de 2016 y 2021: <https://www.larepublica.co/analisis/luis-guillermo-velez-cabrera-402232/historia-de-dos-paros-2841595> y <https://www.vanguardia.com/colombia/principio-de-acuerdo-entre-gobierno-y-transportadores-para-levantar-bloqueos-YX3808652>
- Acuerdo del paro de 2024 (Vanguardia): <https://www.vanguardia.com/colombia/2024/09/06/abece-del-acuerdo-entre-el-gobierno-y-los-transportadores-habra-aumento-de-800-en-el-acpm/>
- Conectividad en Colombia (DataReportal): <https://datareportal.com/reports/digital-2026-colombia>

### Competencia y referentes

- TruckerTrack: <https://truckertrack.io/es/>
- trucker.com.co: <https://trucker.com.co/>
- App Carga: <https://carga.com.co/app-carga/>
- Mueve Logística: <https://www.grupomueve.com/aplicacion-para-transporte-de-carga/>
- MasCarga: <https://www.mascarga.com.co/>
- RODAR: <https://rodar.co/>
- FletX (Portafolio): <https://www.portafolio.co/negocios/empresas/fletx-ecosistema-digital-colombiano-que-revoluciona-el-transporte-de-carga-y-crece-en-america-641621>
- Teclogi (LatamList): <https://latamlist.com/logistics-startup-teclogi-raises-4-6m>
- Kamyon: <https://kamyon.com.co/>
- MULERO: <https://mulero.com.co/>
- VePAI (El Espectador): <https://www.elespectador.com/economia/emprendimiento-y-liderazgo/el-emprendedor-colombiano-que-quiere-visibilizar-a-mas-de-310-mil-camioneros/>
- inDrive en Colombia: <https://blog.indrive.com/article/indrive-money-comes-to-colombia>
- inDrive Flete en México (Cluster Industrial): <https://clusterindustrial.com.mx/indrive-revoluciona-la-entrega-de-carga-con-su-plataforma-indrive-flete/>
- Comisión de inDrive (La República): <https://www.larepublica.co/empresas/indrive-y-beat-son-las-plataformas-que-menos-cobran-comision-a-sus-conductores-3477602>
- inDrive en Colombia (Forbes, contenido patrocinado): <https://forbes.co/2026/04/27/actualidad/indrive-colombia-crecimiento-movilidad-senya-andreev/>
- Preferencia por negociar la tarifa (Publimetro): <https://www.publimetro.co/tecnologia/2026/10/05/una-plataforma-de-movilidad-aporto-745-billones-a-la-economia-colombiana-en-2025/>
- Uber, tasas de aceptación y cancelación: <https://www.uber.com/en-CO/blog/understanding-acceptance-and-cancellation-rates>
- Uber, perfil del conductor en Colombia: <https://www.uber.com/es-CO/blog/perfil-conductor-uber>
- Frete.com en México (Expansión): <https://expansion.mx/empresas/2025/08/18/uber-de-camiones-flete-revolucionar-transporte-de-carga>
- TruckPad (Mundo Logística): <https://mundologistica.com.br/noticias/truckpad-se-consolida-como-lider-entre-os-aplicativos-para-caminhoneiros>
- Avancargo (Forbes Argentina): <https://www.forbesargentina.com/negocios/las-claves-empresa-logistica-avancargo-facturar-us-20-millones-2023-n29341>
- Liftit, Serie B (Forbes): <https://forbes.co/2020/07/08/emprendedores/liftit-levanta-us225-millones-en-serie-b-automatizando-la-logistica/>
- Liftit, venta de la operación en Brasil (LatamList): <https://latamlist.com/carryt-acquires-liftits-operations-in-brazil-for-800k/>
- Cierre de Convoy (CNBC): <https://www.cnbc.com/2023/10/19/bezos-backed-freight-firm-convoy-shuts-down-read-ceo-memo-here.html>
- Reflexión sobre Convoy (FreightWaves): <https://www.freightwaves.com/news/convoy-co-founder-reflects-on-digital-brokerages-rise-and-fall>
- Cierre de la intermediación de KeepTruckin (FreightWaves): <https://www.freightwaves.com/news/breaking-keeptruckin-shutters-one-point-logistics-brings-smart-load-board-to-market>
- Carrocerías y Furgones Trucker S.A.S. (EMIS): <https://www.emis.cn/php/company-profile/CO/Carrocerias_y_Furgones_Trucker_SAS_en_4064575.html>

### WhatsApp

- Política de WhatsApp Business: <https://whatsappbusiness.com/policy/>
- Precios de la plataforma de WhatsApp (Meta): <https://developers.facebook.com/docs/whatsapp/pricing>
- Cambio de precios de octubre de 2026 (secundaria): <https://www.ycloud.com/es/blog/whatsapp-api-message-pricing-update-effective-october-1-2026>
- Restricción a los chatbots de propósito general (TechCrunch): <https://techcrunch.com/2025/10/18/whatssapp-changes-its-terms-to-bar-general-purpose-chatbots-from-its-platform/>

### Pendiente de verificar

- Descargas, calificaciones y reseñas de los competidores en las tiendas de aplicaciones.
- Contenido completo y situación legal de `trucker.com.co` y estado de la marca "TRUCKER" ante la SIC.
- Situación actual de Liftit en Colombia y comisión vigente de inDrive.
- Penetración de WhatsApp y de teléfonos inteligentes entre los conductores de carga.
- Participación exacta del modo carretero en el transporte de carga del país.
- Requisitos específicos de la carga refrigerada.
- Tarifa vigente de retención en la fuente y tratamiento de IVA.
- Tarifas vigentes de WhatsApp para Colombia.

---

## Anexo A. Configuraciones vehiculares y carrocerías

### Configuraciones y peso bruto vehicular máximo

Según la Resolución 4100 de 2004 y sus modificaciones. La carga útil es aproximada y depende del peso propio del vehículo.

| Configuración | Nombre común | Peso bruto máximo | Carga útil aproximada |
| --- | --- | --- | --- |
| C2 | Camión sencillo (dos ejes) | 17 t | 8 a 10 t |
| C3 | Doble troque (tres ejes) | 28 t | Unas 17 t |
| 2S1 | Tractocamión de dos ejes con semirremolque de un eje | 27 t | Variable |
| 2S2 | Tractocamión de dos ejes con semirremolque de dos ejes | 32 t | Variable |
| 2S3 | Tractocamión de dos ejes con semirremolque de tres ejes | 40,5 t | Variable |
| 3S1 | Tractocamión de tres ejes con semirremolque de un eje | 29 t | Variable |
| 3S2 | Tractomula de tres ejes con semirremolque de dos ejes | 48 t | Variable |
| 3S3 | Tractomula de tres ejes con semirremolque de tres ejes | 52 t | Unas 34 t |

El Decreto 1017 de 2025 considera carga liviana la de vehículos de 3,5 a 10,5 t de peso bruto, y carga pesada la de más de 10,5 t.

### Carrocerías comunes

| Carrocería | Uso típico |
| --- | --- |
| Estacas | Carga general, sacos, agrícola |
| Furgón | Carga seca protegida, consumo masivo |
| Refrigerado o isotérmico | Alimentos perecederos, farmacéuticos |
| Tanque | Líquidos, combustibles, químicos |
| Planchón o plataforma | Acero, maquinaria, materiales de construcción |
| Volco | Materiales a granel (arena, gravilla, carbón) |
| Portacontenedor | Contenedores de puerto |
| Cama baja | Maquinaria pesada y carga extradimensionada |
| Niñera | Transporte de vehículos |
| Granelero | Granos y cereales |
| Ganadera | Ganado en pie |

---

## Anexo B. Ejemplo de interacción por WhatsApp

Es un ejemplo ilustrativo. Los nombres y valores son ficticios.

```text
Trucker:
Buenos días, don Carlos. Hay una carga a 18 km de usted.

Origen: Yumbo, Valle
Destino: Funza, Cundinamarca
Carga: alimentos empacados, 32 t (carga seca, no peligrosa)
Vehículo: tractomula 3S3, furgón
Cita de cargue: jueves 26 de noviembre, 6:00 a. m.
Valor a pagar: $ X.XXX.XXX (por encima del mínimo de ley)
Anticipo: 60 % al cargar
Saldo: hasta 5 días hábiles después del cumplido
Empresa: Transportes Ejemplo S.A.S. (verificada)
Paga en promedio en 4 días · Espera promedio en ese cargue: 2 horas

[ Me interesa ]  [ Proponer otro valor ]  [ No, gracias ]

Conductor: [ Proponer otro valor ]

Trucker:
¿Cuánto quiere proponer?
[ +5 % ]  [ +10 % ]  [ Hablar con la empresa ]

Conductor: [ +5 % ]

Trucker:
Listo. Enviamos su propuesta a Transportes Ejemplo.
Le avisamos cuando respondan (máximo 2 horas).

Trucker:
¡Buenas noticias! La empresa aceptó su propuesta. El viaje es suyo.
Le enviaremos el manifiesto antes del cargue.
[ Ver detalle del viaje ]

(Día del viaje)

Trucker:
Su cita de cargue es hoy a las 6:00 a. m. Cuando llegue, avísenos.
[ Ya llegué ]

Conductor: [ Ya llegué ]

Trucker:
Registramos su llegada a las 5:52 a. m. en Yumbo.
Si el cargue pasa de 8 horas desde la cita, usted tiene
derecho a pago por espera. Nosotros llevamos el registro.

(Al entregar)

Trucker:
Envíenos una foto de la remesa firmada y sellada para registrar el cumplido.

Conductor: (foto)

Trucker:
Cumplido recibido. La empresa debe pagarle el saldo a más tardar
el viernes 4 de diciembre. Le avisaremos cuando lo marquen como pagado.
¿Quiere ver cargas de regreso desde Funza?
[ Sí, ver cargas ]  [ Ahora no ]
```

---

## Anexo C. Información mínima de una oferta de viaje

Toda oferta debe incluir, como mínimo:

| Dato | Por qué es necesario |
| --- | --- |
| Distancia del conductor al origen | Para saber si le conviene desplazarse. |
| Origen y destino (municipio y lugar conocido) | Para decidir la ruta y el regreso. |
| Fecha y hora de las citas de cargue y descargue | Para planear el tiempo y evitar choques de horario. |
| Tipo de carga, peso y si es peligrosa | Para saber si su vehículo y sus permisos sirven. |
| Vehículo requerido (configuración y carrocería) | Para descartar rápido lo que no le aplica. |
| Valor a pagar y comparación con el mínimo de ley | Para saber cuánto gana y si es justo. |
| Anticipo (porcentaje y momento del giro) | Para cubrir el combustible y los peajes del viaje. |
| Fecha máxima de pago del saldo | Para planear su caja. |
| Empresa, verificación y días promedio de pago | Para saber con quién trabaja. |
| Espera promedio en ese sitio de cargue (F2) | Para estimar el tiempo real del viaje. |
| Requisitos especiales (GPS, pólizas, cursos) | Para no aceptar algo que no puede cumplir. |
| Cargas de regreso posibles desde el destino (F2) | Para reducir los kilómetros en vacío. |
