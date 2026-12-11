use sql_orm::prelude::*;

#[derive(TenantContext)]
struct Tenant {
    pub tenant_id: i64,
}

#[derive(SoftDeleteFields)]
struct Deletion {
    #[orm(deleted_by)]
    pub deleted_by: Option<String>,
}

#[derive(Clone, Entity)]
#[orm(table="map010_departments", tenant=Tenant, soft_delete=Deletion)]
struct DepartmentRow {
    #[orm(primary_key)]
    id: i64,
    active: bool,
}

#[derive(Clone, Entity)]
#[orm(table = "map010_grades")]
struct GradeRow {
    #[orm(primary_key)]
    id: i64,
}

#[derive(Clone, Entity)]
#[orm(table="map010_employees", tenant=Tenant)]
struct EmployeeRow {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity=DepartmentRow, column=id, name="fk_home"))]
    home_id: Option<i64>,
    #[orm(foreign_key(entity=DepartmentRow, column=id, name="fk_backup"))]
    backup_id: i64,
    #[orm(foreign_key(entity=GradeRow, column=id))]
    grade_id: i64,
}

struct Department {
    id: i64,
    active: bool,
}
struct Grade {
    id: i64,
}
struct Employee {
    id: i64,
    home_id: Option<i64>,
    backup_id: i64,
    grade_id: i64,
}
struct DepartmentMap;
struct GradeMap;
struct EmployeeMap;

#[entity_mapping(Department)]
impl EntityConfiguration<Department> for DepartmentMap {
    fn configure(b: &mut EntityBuilder<Department>) {
        b.to_table("map010_departments");
        b.has_tenant::<Tenant>().has_soft_delete::<Deletion>();
        b.has_key::<i64>(Department::id);
        b.property::<bool>(Department::active);
    }
}
#[entity_mapping(Grade)]
impl EntityConfiguration<Grade> for GradeMap {
    fn configure(b: &mut EntityBuilder<Grade>) {
        b.to_table("map010_grades");
        b.has_key::<i64>(Grade::id);
    }
}
#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        b.to_table("map010_employees");
        b.has_tenant::<Tenant>();
        b.has_key::<i64>(Employee::id);
        b.property::<Option<i64>>(Employee::home_id);
        b.property::<i64>(Employee::backup_id);
        b.property::<i64>(Employee::grade_id);
        b.belongs_to::<DepartmentMap>()
            .foreign_key(Employee::home_id);
        b.belongs_to::<DepartmentMap>()
            .foreign_key(Employee::backup_id);
        b.belongs_to::<GradeMap>().foreign_key(Employee::grade_id);
    }
}

#[derive(FromRow, Debug, PartialEq)]
struct Joined {
    id: i64,
    department: Option<i64>,
}

#[derive(DbContext)]
struct Db {
    employees: DbSet<EmployeeRow>,
    mapped: MappedDbSet<EmployeeMap>,
}

// Compare both the query inspection and the executed result for every operation.
macro_rules! read_cases {
    ($set:expr, $emp:ident, $link:ident, $dept:ident, $grade:ident) => {{
        let q = || $set.query().order_by($emp::id.asc());
        let mut inspections = Vec::new();
        let mut ids = Vec::new();
        for query in [
            q().filter($emp::backup_id.eq(1_i64)),
            q().where_has($link::Home, $dept::active.eq(true))?,
            q().where_missing($link::Home, $dept::active.eq(true))?,
            q().where_has($link::Backup, $dept::active.eq(true))?,
            q().where_has($link::Grade, $grade::id.eq(9_i64))?,
        ] {
            inspections.push(query.inspect(QueryTerminal::All)?);
            ids.push(
                query
                    .all()
                    .await?
                    .into_iter()
                    .map(|e| e.id)
                    .collect::<Vec<_>>(),
            );
        }
        let mut joined = Vec::new();
        for query in [
            q().inner_join_relation($link::Home.aliased("d"))?,
            q().left_join_relation($link::Home.aliased("d"))?,
        ] {
            let dto = query.select_as::<Joined>((
                $emp::id.as_("id"),
                $dept::id.aliased("d").as_("department"),
            ));
            inspections.push(dto.inspect(QueryTerminal::All)?);
            joined.push(dto.all().await?);
        }
        (inspections, ids, joined)
    }};
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn map010_query_parity() -> Result<(), OrmError> {
    let db = Db::connect(&std::env::var("SQL_ORM_TEST_CONNECTION_STRING").unwrap()).await?;
    let result = db
        .transaction(|db| async move {
            db.raw_exec(FIXTURE).execute().await?;
            verify(&db).await?;
            Err::<(), _>(OrmError::transaction("rollback MAP-010 fixture"))
        })
        .await;
    assert_eq!(result.unwrap_err().message(), "rollback MAP-010 fixture");
    Ok(())
}

const FIXTURE: &str = "
CREATE TABLE dbo.map010_departments(id bigint PRIMARY KEY, active bit, tenant_id bigint, deleted_by nvarchar(100));
CREATE TABLE dbo.map010_grades(id bigint PRIMARY KEY);
CREATE TABLE dbo.map010_employees(id bigint PRIMARY KEY, home_id bigint NULL, backup_id bigint, grade_id bigint, tenant_id bigint);
INSERT dbo.map010_departments VALUES(1,1,7,NULL),(2,1,7,'archived'),(3,1,8,NULL),(4,0,7,NULL);
INSERT dbo.map010_grades VALUES(9);
INSERT dbo.map010_employees VALUES(10,1,4,9,7),(11,2,1,9,7),(12,NULL,1,9,7),(13,3,4,9,7),(14,3,3,9,8)";

async fn verify(db: &Db) -> Result<(), OrmError> {
    for tenant in [7, 8] {
        let ctx = db.with_tenant(Tenant { tenant_id: tenant });
        let derived = read_cases!(
            ctx.employees,
            EmployeeRow,
            EmployeeRow,
            DepartmentRow,
            GradeRow
        );
        let mapped = read_cases!(ctx.mapped, Employee, EmployeeMap, Department, Grade);
        assert_eq!(derived, mapped);
        let derived_sub = ctx
            .employees
            .query()
            .related_subquery(EmployeeRow::Home, DepartmentRow::active.eq(true))?;
        let mapped_sub = ctx
            .mapped
            .query()
            .related_subquery(EmployeeMap::Home, Department::active.eq(true))?;
        let compile = |predicate| {
            sql_orm::sqlserver::SqlServerCompiler::compile_exists(
                &sql_orm::query::ExistsQuery::from_entity::<EmployeeRow>().filter(predicate),
            )
        };
        let compiled = compile(derived_sub.exists())?;
        assert_eq!(compiled, compile(mapped_sub.exists())?);
        assert!(compiled.params.contains(&SqlValue::I64(tenant)));
        assert!(compiled.params.contains(&SqlValue::Bool(true)));
        if tenant == 7 {
            assert_eq!(
                derived.1,
                [
                    vec![11, 12],
                    vec![10],
                    vec![11, 12, 13],
                    vec![11, 12],
                    vec![10, 11, 12, 13]
                ]
            );
            assert_eq!(
                derived.2[0],
                [Joined {
                    id: 10,
                    department: Some(1)
                }]
            );
            assert_eq!(
                derived.2[1]
                    .iter()
                    .map(|r| (r.id, r.department))
                    .collect::<Vec<_>>(),
                [(10, Some(1)), (11, None), (12, None), (13, None)]
            );
        } else {
            assert_eq!(derived.1, [vec![], vec![14], vec![], vec![14], vec![14]]);
        }
    }
    Ok(())
}
