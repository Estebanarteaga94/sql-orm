# Instalar sql-orm en otro proyecto

Elige la procedencia del paquete antes de configurar las entidades. El [primer proyecto](quickstart.md) ofrece un consumidor ejecutable para la versión publicada y otro para la rama de desarrollo.

## crates.io

Para reproducir el recorrido publicado, añade a un proyecto con edición 2024:

```toml
[dependencies]
sql-orm = "=0.2.0-rc.2"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

<a id="notes"></a>

Si usas el pool, añade `features = ["pool-bb8"]` a la dependencia de `sql-orm`. Conserva `Cargo.lock` en tu aplicación. [Manifiesto probado](../examples/quickstart/Cargo.toml) · [Rustdoc de rc.2](https://docs.rs/sql-orm/0.2.0-rc.2/sql_orm/)

## CLI

Para generar y aplicar migraciones con la versión publicada:

```sh
cargo install sql-orm-cli --version '=0.2.0-rc.2' --locked
```

Cargo instala el ejecutable en su directorio de binarios. Comprueba con `command -v sql-orm-cli` qué copia resuelve tu terminal.

## Consumir una revisión de main

Para usar mapas externos, rutas anidadas y filtros de navegación desde otro repositorio, fija la biblioteca y la CLI a la misma revisión. Este ejemplo usa el commit que incluye `where_missing` sobre rutas anidadas:

```toml
[dependencies]
sql-orm = { git = "https://github.com/Estebanarteaga94/sql-orm.git", rev = "ece0c0103f6023a13a677dbbd02f065f416660c2" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

```sh
cargo install --git https://github.com/Estebanarteaga94/sql-orm.git \
  --rev ece0c0103f6023a13a677dbbd02f065f416660c2 --locked sql-orm-cli
```

Para trabajar en el checkout del ORM, el [ejemplo de mapeo externo](../examples/external-mapping/README.md) usa dependencias locales y ejecuta la CLI con `cargo run`. Puedes usarlo aunque tengas otra versión de la CLI instalada.

<a id="basic-consumer-code"></a>

## Declarar el contexto

```rust
use sql_orm::prelude::*;

#[derive(Entity, Debug, Clone)]
#[orm(table = "users", schema = "dbo")]
struct User {
    #[orm(primary_key, identity)]
    id: i64,
    #[orm(length = 180)]
    email: String,
}

#[derive(DbContext)]
struct AppDb {
    users: DbSet<User>,
}
```

<a id="migration-snapshot-export"></a>

## Exportar el modelo para migraciones

En el consumidor ejecutable, el contexto es público y vive en la biblioteca `orm_quickstart`. Su binario de snapshot importa ese contexto y escribe el JSON que leerá la CLI:

```rust
use orm_quickstart::AppDb;

fn main() -> Result<(), sql_orm::core::OrmError> {
    println!("{}", sql_orm::model_snapshot_json_from_source::<AppDb>()?);
    Ok(())
}
```

Adapta el import al nombre de tu biblioteca. Desde el directorio del consumidor, ejecuta `sql-orm-cli migration add CreateUsers --snapshot-bin model_snapshot`. [Binario completo](../examples/quickstart/src/bin/model_snapshot.rs) · [Aplicar y verificar el cambio](quickstart.md)
