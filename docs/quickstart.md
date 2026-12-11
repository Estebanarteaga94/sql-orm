# Primer proyecto con SQL Server

Este recorrido crea una tabla, inserta una fila, la recupera, cambia su nombre y la elimina. El ejemplo usa la biblioteca y la CLI publicadas en `0.2.0-rc.2`. Si quieres empezar con un dominio independiente y la API de desarrollo, sigue el [recorrido para main](#primer-proyecto-con-main).

Necesitas Cargo con soporte para la edición 2024, acceso a SQL Server y una **base de pruebas vacía que ya exista**. La cuenta debe poder crear el esquema y las tablas, y leer y escribir filas. Tanto la aplicación como la CLI leen `DATABASE_URL`. Configúrala en la terminal donde ejecutarás los comandos, sustituyendo los valores del ejemplo por los de tu servidor:

```sh
export DATABASE_URL='server=tcp:HOST,1433;database=BASE_DE_PRUEBAS;user=USUARIO;password=CLAVE'
```

<a id="1-prepare-the-consumer-project"></a>

## 1. Preparar el consumidor publicado

Desde la raíz del repositorio, copia el ejemplo a un directorio nuevo. Su manifiesto fija la versión de crates.io y su lockfile conserva las dependencias del recorrido. Para integrar el ORM en una aplicación propia, consulta la [guía de instalación](use-without-downloading.md).

```sh
cp -R examples/quickstart ../orm-quickstart
cd ../orm-quickstart
cargo install sql-orm-cli --version '=0.2.0-rc.2' --locked
cargo build --locked --bins
```

El modelo `User` declara la tabla `sales.users`. SQL Server genera `id` e impone unicidad en `email`. El contexto contiene `users: DbSet<User>`. Para insertar se pasa un `NewUser` con correo y nombre; para actualizar, un `UpdateUser` con los campos que se quieren cambiar. [Modelo y contexto completos](../examples/quickstart/src/lib.rs) · [Manifiesto](../examples/quickstart/Cargo.toml)

<a id="2-generate-and-review-the-migration"></a>

## 2. Generar y revisar la migración

```sh
sql-orm-cli migration add CreateUsers --snapshot-bin model_snapshot
sql-orm-cli database update > database_update.sql
```

El binario `model_snapshot` exporta los metadatos de `AppDb`. Revisa el `up.sql` de la migración y busca `CREATE TABLE [sales].[users]` en `database_update.sql`. Hasta aquí solo has generado archivos locales. [Binario de snapshot](../examples/quickstart/src/bin/model_snapshot.rs)

<a id="3-apply-the-migration-and-run-crud"></a>

## 3. Aplicar el esquema y ejecutar el CRUD

```sh
sql-orm-cli database update --execute
cargo run --locked --bin orm-quickstart
```

La primera llamada aplica el cambio y registra la migración. La aplicación inserta a Ana, lee la fila por su clave generada y la busca también por correo:

```rust
let found = db.users.query()
    .filter(User::email.eq("ana@example.com".to_owned()))
    .order_by(User::id.asc())
    .first().await?;
```

Después actualiza el nombre a `Ana Perez`, vuelve a leerlo, elimina la fila y comprueba que `find` devuelve `None`. La salida esperada es:

```text
Found Ana (ana@example.com)
Verified update and delete
```

Al terminar, la tabla y el historial permanecen en la base. [Aserciones del CRUD](../examples/quickstart/src/main.rs) · [Guía de migraciones](migrations.md)

## Primer proyecto con main

Desde la raíz del checkout, apunta `DATABASE_URL` a **otra base vacía**. Este consumidor usa las rutas locales del workspace tanto para la biblioteca como para la CLI. Ejecuta:

```sh
bash .github/scripts/test-external-mapping.sh
```

El script compila el dominio por separado, genera y aplica la migración de un contexto mixto y ejecuta la aplicación. Esta guarda un departamento con un empleado, carga su colección con `include(Department::Employees)`, cambia el nombre del empleado y confirma la edición leyéndolo de nuevo. Verás las claves asignadas y el nombre `Ana María`. El ejemplo deja ambas filas en la base. [Comandos paso a paso](../examples/external-mapping/README.md) · [Código del consumidor](../examples/external-mapping/src/main.rs)

## Si el primer recorrido falla

| Síntoma | Qué comprobar |
| --- | --- |
| La aplicación termina antes de conectarse | Comprueba que `DATABASE_URL` esté exportada en la terminal actual. |
| Conexión rechazada o tiempo de espera | Revisa host, puerto TCP y que SQL Server acepte conexiones desde el equipo donde se ejecuta el ejemplo. |
| SQL Server rechaza el inicio de sesión o la base | Comprueba las credenciales, el nombre de la base y el acceso del usuario a ella. |
| La aplicación no encuentra `sales.users` | Comprueba que ejecutaste `database update --execute` y que aplicación y CLI usan la misma base. Generar `database_update.sql` solo escribe el script. |
| Cargo no encuentra una macro o feature del ejemplo | Comprueba la procedencia del paquete en `Cargo.lock` y elige el recorrido que corresponde a esa revisión. |
