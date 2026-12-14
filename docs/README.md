<a id="guía-de-sql-orm"></a>

# sql-orm guide

sql-orm maps Rust models to SQL Server. Register entities or external mappings in a context, build a query on the corresponding set and await a terminal such as `.all().await?` to execute it.

| I want to… | Start here |
| --- | --- |
| Create an application | [Install the published release](use-without-downloading.md) and [run your first migration and CRUD operations](quickstart.md). |
| Use an existing domain model | [Declare a mapping in infrastructure](mapeo-externo-de-entidades.md) and follow the [runnable example](../examples/external-mapping/README.md). |
| Load related records | [Choose the relationship direction](relationships.md), then [compare root and child filters on the same orders](navigation.md#what-comes-back-for-the-same-product-filter). |
| Save an order and its lines | [Choose immediate insertion or a tracked graph](relaciones-y-escritura-de-grafos.md). |
| Set tenant and actor values | [Configure policies when creating the context](entity-policies.md#configure-policies-when-creating-a-context). |
| Change the database schema | [Generate migrations from the context after each model change](migrations.md#generate-two-migrations-from-the-same-context). |

The published quickstart uses `0.2.0-rc.2`. Pages marked `main` describe the development branch. Choose an example using the [version matrix](version-compatibility.md). For exact released signatures, consult the [rc.2 rustdoc](https://docs.rs/sql-orm/0.2.0-rc.2/sql_orm/).

<a id="empezar"></a>

## Get started

- [Installation](use-without-downloading.md)
- [First project with SQL Server](quickstart.md)
- [Core concepts](core-concepts.md)

<a id="modelar"></a>

## Modeling

- [Entity and context configuration](configuracion.md)
- [Code-first models and schema](code-first.md)
- [External domain mapping](mapeo-externo-de-entidades.md)
- [Persist a Customer with an Email value object](customer-workflow.md)
- [Foreign keys and relationship directions](relationships.md)

<a id="consultar"></a>

## Queries

- [Query builder](query-builder.md)
- [DTO projections](projections.md)
- [Grouping and aggregation](aggregations.md)
- [Load navigations and filter related rows](navigation.md)
- [Queries with query!](macro-consultas.md)
- [Raw SQL and literal validation](raw-sql.md)

<a id="guardar"></a>

## Persistence

- [Direct writes, change tracking and unit of work](tracking-unit-of-work.md)
- [Writing entity graphs](relaciones-y-escritura-de-grafos.md)
- [Tenancy, soft delete and auditing](entity-policies.md)

<a id="operar"></a>

## Operations

- [Connections, transactions and diagnostics](transactions.md)
- [Migrations and CLI](migrations.md)

<a id="referencia"></a>

## Reference

- [Version compatibility and upgrades](version-compatibility.md)
- [Public API and CRUD](api.md)
- [Architecture and crate responsibilities](architecture/overview.md)
- [Change tracking support](tracking-stability.md)

<a id="diseño-e-historial"></a>

## Design and history

- [Mapping Money to two columns](multi-column-value-objects.md)
- [Query builder design](diseno-constructor-consultas.md)
- [Query extensions](extensiones-consultas.md)

## Audits and planning

- [Repository audit](repository-audit.md)
- [Stability audit](stability-audit.md)
- [Historical documentation review](revision-documentacion-orm.md)
- [Query construction plan](query-construction-tasks.md)
- [ORM improvement backlog](tareas-mejoras-orm.md)
- [Public guide roadmap](plan-guia-orm.md)
- [Chapter inventory and evidence](inventario-guia.md)

To edit or preview a chapter, see the [contributor instructions](../CONTRIBUTING.md#preview-the-guide).
