# Guía de sql-orm

sql-orm conecta modelos Rust con SQL Server. Una aplicación define sus entidades o sus mapas, registra los conjuntos en un contexto y construye consultas que se ejecutan al esperar un terminal como `.all().await?`.

**Elige tu recorrido**

| Quiero… | Por dónde empezar |
| --- | --- |
| Crear una aplicación desde cero | [Instala la versión publicada](use-without-downloading.md) y [ejecuta tu primera migración y CRUD](quickstart.md). |
| Usar modelos de dominio existentes | [Declara el mapa en infraestructura](mapeo-externo-de-entidades.md) y sigue el [ejemplo ejecutable](../examples/external-mapping/README.md). |
| Cargar hijos en una consulta | [Elige la dirección de la relación](relationships.md) y [carga o filtra la colección](navigation.md). |
| Guardar una orden con sus líneas | [Elige entre insertar de inmediato y guardar un grafo rastreado](relaciones-y-escritura-de-grafos.md). |
| Aplicar cambios al esquema | [Genera la migración, revisa el SQL y aplica el cambio](migrations.md). |

El quickstart utiliza los paquetes `0.2.0-rc.2`. Las páginas que indican `main` describen el código de desarrollo. Consulta los [cambios posteriores a la etiqueta](../CHANGELOG.md#unreleased) antes de copiar un ejemplo a un proyecto con la versión publicada.

## Empezar

- [Instalación desde otro proyecto](use-without-downloading.md)
- [Primer proyecto con SQL Server](quickstart.md)
- [Conceptos del ORM](core-concepts.md)

## Modelar

- [Configuración de entidades y contexto](configuracion.md)
- [Entidades y esquema code-first](code-first.md)
- [Mapeo externo de un dominio independiente](mapeo-externo-de-entidades.md)
- [Claves foráneas y direcciones de una relación](relationships.md)

## Consultar

- [Constructor de consultas](query-builder.md)
- [Proyecciones a DTO](projections.md)
- [Agregaciones y grupos](aggregations.md)
- [Carga de navegaciones](navigation.md)
- [Consultas con query!](macro-consultas.md)
- [SQL manual y comprobación de literales](raw-sql.md)

## Guardar

- [Seguimiento y unidad de trabajo](tracking-unit-of-work.md)
- [Escritura de grafos](relaciones-y-escritura-de-grafos.md)
- [Tenant, borrado lógico y auditoría](entity-policies.md)

## Operar

- [Conexiones y transacciones](transactions.md)
- [Migraciones y CLI](migrations.md)

## Referencia

- [API pública, CRUD y tipos operativos](api.md)
- [Arquitectura y responsabilidades de los crates](architecture/overview.md)
- [Alcance del seguimiento de cambios](tracking-stability.md)

## Diseño e historial

- [Diseño del constructor](diseno-constructor-consultas.md)
- [Extensiones de consultas](extensiones-consultas.md)
- [Auditoría del repositorio](repository-audit.md)
- [Auditoría de estabilidad](stability-audit.md)
- [Revisión histórica de la documentación](revision-documentacion-orm.md)
- [Plan de construcción de consultas](query-construction-tasks.md)
- [Fichas de mejoras del ORM](tareas-mejoras-orm.md)
- [Renovación de la guía](plan-guia-orm.md)
- [Inventario editorial y evidencia por capítulo](inventario-guia.md)
