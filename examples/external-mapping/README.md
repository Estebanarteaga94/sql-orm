# Adoptar el mapeo externo por entidad

Este ejemplo usa la versión del ORM en este checkout. El crate `directory-domain` define departamentos y empleados y compila por separado. El crate `directory-storage` declara sus tablas, su relación y un contexto que conserva una entidad `Office` con derive. [Dominio](domain/src/lib.rs) · [Infraestructura](src/lib.rs)

Para adaptar el ejemplo a tu aplicación, consulta cómo declarar columnas, registrar el mapa y elegir los tiempos de espera. [Guía de configuración](../../docs/configuracion.md)

## Ejecutar el recorrido

Desde la raíz del repositorio, configura `DATABASE_URL` para una **base de SQL Server vacía y desechable** con permisos para crear tablas e insertar y actualizar filas. Ejecuta:

```sh
bash .github/scripts/test-external-mapping.sh
```

El script comprueba el dominio por separado, genera la migración en un directorio temporal a partir de `Directory`, la aplica con la CLI de este checkout y ejecuta la aplicación. En la base quedan la tabla de historial, las tres tablas del contexto y el departamento con su empleado. El ejecutable imprime las claves asignadas y el nombre leído tras la actualización. [Script](../../.github/scripts/test-external-mapping.sh) · [Aplicación](src/main.rs)

Para revisar la migración antes de aplicarla, desde la raíz del repositorio:

```sh
cd examples/external-mapping
cargo build --locked --bins
cargo run --locked --manifest-path ../../Cargo.toml -p sql-orm-cli -- \
  migration add CreateDirectory --snapshot-bin model_snapshot
cargo run --locked --manifest-path ../../Cargo.toml -p sql-orm-cli -- database update
```

Revisa el SQL de las tablas y la FK de `employees.department_id` a `departments.id`. Para aplicarlo sobre tu base de ejemplo y ejecutar las lecturas y escrituras:

```sh
cargo run --locked --manifest-path ../../Cargo.toml -p sql-orm-cli -- database update --execute
cargo run --locked --bin directory-storage
```

## Migrar un contexto existente

1. Elige una entidad. Conserva la tabla, el esquema, los nombres físicos, los tipos y las políticas del modelo existente en su mapa de infraestructura. Mueve al dominio las reglas de construcción. En el ejemplo, `Department::restore` valida la clave privada y el mapa usa `.getter(Department::id)` para leerla. Cuando una fábrica de dominio rechaza una fila, el adaptador convierte ese error en `OrmError`.
2. Sustituye el conjunto de esa entidad por `MappedDbSet<DepartmentMap>` en el mismo contexto. Mantén los demás conjuntos con derive, como `DbSet<Office>`. Exporta el snapshot del contexto completo y compara la migración con el snapshot anterior antes de aplicarla. Si solo cambió el lugar donde declaras el mismo esquema, el diff debe quedar vacío. [Comparación de schemas y políticas entre modos](../../crates/sql-orm/tests/external_policies.rs)
3. Comprueba una consulta representativa con los mismos datos, parámetros y orden. Los selectores externos vienen de los traits generados en infraestructura. En este dominio `Department::id` también es un método público, por lo que la consulta usa `<Department as DepartmentFields>::id` para seleccionar la columna. [Comparación de SQL, parámetros y filas con derive](../../crates/sql-orm/tests/external_configuration.rs)
4. Declara la FK en el mapa dependiente y añade las direcciones que el dominio puede cargar. Aquí `Department.employees` permite `include(Department::Employees)`. Un empleado conoce la clave de su departamento y admite consultas por FK. Para exponer un include en sentido empleado → departamento necesitaría también una navegación declarada en ese sentido. [Consultas por FK y paridad con derive](../../crates/sql-orm/tests/foreign_key_queries.rs)
5. Habilita `writable` en los mapas que el contexto vaya a guardar. La aplicación crea un departamento con su colección mediante `add_tracked()`, libera el handle inicial con `drop(department)`, vuelve a consultarlo con `first_tracked()` y persiste una edición en el empleado con `save_changes()`. Este recorrido usa modelos `Clone` y una clave simple generada. [Límites de escritura y seguimiento](../../docs/mapeo-externo-de-entidades.md#seguimiento-y-escritura-de-grafos-externos)
