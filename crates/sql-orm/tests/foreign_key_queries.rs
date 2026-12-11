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

// Same tables, now with a materializable home department. The Home selector
// changes from a foreign-key link to a navigation; HomeLink remains available.
#[derive(Clone, Entity)]
#[orm(table = "map010_employees", tenant = Tenant)]
struct NavigableEmployee {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity = DepartmentRow, column = id))]
    home_id: Option<i64>,
    #[orm(belongs_to(foreign_key = home_id))]
    home: Option<DepartmentRow>,
}

#[derive(Clone)]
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

struct DirectoryEmployee {
    id: i64,
    home_id: Option<i64>,
    home: Option<Department>,
}

struct DirectoryEmployeeMap;

#[entity_mapping(DirectoryEmployee)]
impl EntityConfiguration<DirectoryEmployee> for DirectoryEmployeeMap {
    fn configure(b: &mut EntityBuilder<DirectoryEmployee>) {
        b.to_table("map010_employees").has_tenant::<Tenant>();
        b.has_key::<i64>(DirectoryEmployee::id);
        b.property::<Option<i64>>(DirectoryEmployee::home_id);
        b.belongs_to::<DepartmentMap>()
            .foreign_key(DirectoryEmployee::home_id)
            .navigation(DirectoryEmployee::Home);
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
    navigable: DbSet<NavigableEmployee>,
    mapped: MappedDbSet<EmployeeMap>,
    directory: MappedDbSet<DirectoryEmployeeMap>,
}

macro_rules! home_report {
    ($query:expr, $emp:ident, $path:expr, $dept:ident) => {{
        let mut inspections = Vec::new();
        let mut joined = Vec::new();
        for query in [
            $query.inner_join_relation($path.aliased("d"))?,
            $query.left_join_relation($path.aliased("d"))?,
        ] {
            let dto = query.select_as::<Joined>((
                $emp::id.as_("id"),
                $dept::id.aliased("d").as_("department"),
            ));
            inspections.push(dto.inspect(QueryTerminal::All)?);
            joined.push(dto.all().await?);
        }
        (inspections, joined)
    }};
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
        (
            inspections,
            ids,
            home_report!(q(), $emp, $link::Home, $dept),
        )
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
        let (_, ids, baseline) = derived;
        let navigable = || ctx.navigable.query().order_by(NavigableEmployee::id.asc());
        assert_eq!(
            baseline,
            home_report!(
                navigable(),
                NavigableEmployee,
                NavigableEmployee::Home,
                DepartmentRow
            )
        );
        assert_eq!(
            baseline,
            home_report!(
                navigable(),
                NavigableEmployee,
                NavigableEmployee::HomeLink,
                DepartmentRow
            )
        );
        assert_eq!(
            baseline,
            home_report!(
                ctx.directory.query().order_by(DirectoryEmployee::id.asc()),
                DirectoryEmployee,
                DirectoryEmployee::Home,
                Department
            )
        );
        let loaded = navigable()
            .include(NavigableEmployee::Home)
            .left_join_relation(NavigableEmployee::Home.aliased("report_home"))?
            .all()
            .await?;
        assert_eq!(
            loaded
                .iter()
                .map(|e| (e.id, e.home.as_ref().map(|d| d.id)))
                .collect::<Vec<_>>(),
            baseline.1[1]
                .iter()
                .map(|r| (r.id, r.department))
                .collect::<Vec<_>>()
        );
        let departments = ctx
            .employees
            .query()
            .inner_join_relation(EmployeeRow::Backup.aliased("backup"))?
            .left_join_relation(EmployeeRow::Home.aliased("home"))?
            .filter(DepartmentRow::active.aliased("backup").eq(true))
            .order_by(EmployeeRow::id.asc())
            .select_as::<Joined>((
                EmployeeRow::id,
                DepartmentRow::id.aliased("home").as_("department"),
            ))
            .all()
            .await?;
        if tenant == 7 {
            assert_eq!(
                departments,
                [
                    Joined {
                        id: 11,
                        department: None
                    },
                    Joined {
                        id: 12,
                        department: None
                    }
                ]
            );
            // Compatibility joins still see a soft-deleted department without an explicit visibility filter.
            let legacy = navigable()
                .try_left_join_navigation(NavigableEmployee::Home.aliased("d"))?
                .select_as::<Joined>((
                    NavigableEmployee::id,
                    DepartmentRow::id.aliased("d").as_("department"),
                ))
                .all()
                .await?;
            assert_eq!(
                legacy.iter().find(|r| r.id == 11).unwrap().department,
                Some(2)
            );
        }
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
                ids,
                [
                    vec![11, 12],
                    vec![10],
                    vec![11, 12, 13],
                    vec![11, 12],
                    vec![10, 11, 12, 13]
                ]
            );
            assert_eq!(
                baseline.1[0],
                [Joined {
                    id: 10,
                    department: Some(1)
                }]
            );
            assert_eq!(
                baseline.1[1]
                    .iter()
                    .map(|r| (r.id, r.department))
                    .collect::<Vec<_>>(),
                [(10, Some(1)), (11, None), (12, None), (13, None)]
            );
        } else {
            assert_eq!(ids, [vec![], vec![14], vec![], vec![14], vec![14]]);
        }
    }
    Ok(())
}
