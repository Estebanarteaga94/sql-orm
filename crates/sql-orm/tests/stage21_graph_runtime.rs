use sql_orm::prelude::*;
use sql_orm::query::CompiledQuery;
use sql_orm::tiberius::MssqlConnection;
use tokio::sync::{Mutex, MutexGuard};

use std::sync::OnceLock;

const TEST_CONNECTION_ENV: &str = "SQL_ORM_TEST_CONNECTION_STRING";
const KEEP_TABLES_ENV: &str = "KEEP_TEST_TABLES";
const USERS_TABLE: &str = "dbo.sql_orm_graph_runtime_users";
const POSTS_TABLE: &str = "dbo.sql_orm_graph_runtime_posts";
const OPTIONAL_POSTS_TABLE: &str = "dbo.sql_orm_graph_runtime_optional_posts";

#[derive(Entity, Debug, Clone, PartialEq)]
#[orm(table = "sql_orm_graph_runtime_users", schema = "dbo")]
struct GraphUser {
    #[orm(primary_key)]
    #[orm(identity)]
    id: i64,
    #[orm(length = 120)]
    name: String,
    #[orm(has_many(GraphPost, foreign_key = user_id))]
    posts: Collection<GraphPost>,
    #[orm(has_many(OptionalGraphPost, foreign_key = user_id))]
    optional_posts: Collection<OptionalGraphPost>,
}

#[derive(Entity, Debug, Clone, PartialEq)]
#[orm(table = "sql_orm_graph_runtime_posts", schema = "dbo")]
struct GraphPost {
    #[orm(primary_key)]
    #[orm(identity)]
    id: i64,
    #[orm(foreign_key(entity = GraphUser, column = id))]
    user_id: i64,
    #[orm(length = 120)]
    title: String,
    #[orm(belongs_to(GraphUser, foreign_key = user_id))]
    user: Navigation<GraphUser>,
}

#[derive(Entity, Debug, Clone, PartialEq)]
#[orm(table = "sql_orm_graph_runtime_optional_posts", schema = "dbo")]
struct OptionalGraphPost {
    #[orm(primary_key)]
    #[orm(identity)]
    id: i64,
    #[orm(nullable)]
    #[orm(foreign_key(entity = GraphUser, column = id))]
    user_id: Option<i64>,
    #[orm(length = 120)]
    title: String,
    #[orm(belongs_to(GraphUser, foreign_key = user_id))]
    user: Navigation<GraphUser>,
}

#[derive(DbContext)]
struct GraphRuntimeDb {
    pub users: DbSet<GraphUser>,
    pub posts: DbSet<GraphPost>,
    pub optional_posts: DbSet<OptionalGraphPost>,
}

#[derive(Debug, PartialEq)]
struct GraphPostRow {
    id: SqlValue,
    user_id: SqlValue,
    title: SqlValue,
}

impl FromRow for GraphPostRow {
    fn from_row<R: Row>(row: &R) -> Result<Self, OrmError> {
        Ok(Self {
            id: row.get_required("id")?,
            user_id: row.get_required("user_id")?,
            title: row.get_required("title")?,
        })
    }
}

#[derive(Debug, PartialEq)]
struct OptionalGraphPostRow {
    id: SqlValue,
    user_id: SqlValue,
    title: SqlValue,
}

impl FromRow for OptionalGraphPostRow {
    fn from_row<R: Row>(row: &R) -> Result<Self, OrmError> {
        Ok(Self {
            id: row.get_required("id")?,
            user_id: row.get_required("user_id")?,
            title: row.get_required("title")?,
        })
    }
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn qry001_nullable_fk_filters_return_complementary_rows() -> Result<(), OrmError> {
    let connection_string = test_connection_string().expect("SQL Server connection required");
    let _guard = graph_runtime_fixture_lock().await;
    reset_graph_tables(&connection_string).await?;
    let result = async {
        let db = GraphRuntimeDb::connect(&connection_string).await?;
        db.raw_exec(format!(
            "SET IDENTITY_INSERT {USERS_TABLE} ON;
             INSERT INTO {USERS_TABLE} (id, name) VALUES (7, 'owner');
             SET IDENTITY_INSERT {USERS_TABLE} OFF;
             INSERT INTO {OPTIONAL_POSTS_TABLE} (user_id, title) VALUES (NULL, 'empty'), (7, 'owned')"
        )).execute().await?;
        let missing = db.optional_posts.query().filter(OptionalGraphPost::user_id.eq(None::<i64>)).all().await?;
        let present = db.optional_posts.query().filter(OptionalGraphPost::user_id.ne(None::<i64>)).all().await?;
        assert_eq!(missing.iter().map(|row| row.user_id).collect::<Vec<_>>(), vec![None]);
        assert_eq!(present.iter().map(|row| row.user_id).collect::<Vec<_>>(), vec![Some(7)]);
        Ok(())
    }.await;
    cleanup_graph_tables(&connection_string, keep_test_tables()).await?;
    result
}

#[tokio::test]
async fn public_save_changes_persists_graph_dependent_insert_and_fk_move() -> Result<(), OrmError> {
    let Some(connection_string) = test_connection_string() else {
        eprintln!(
            "skipping graph persistence runtime integration test because {TEST_CONNECTION_ENV} is not set"
        );
        return Ok(());
    };

    let _fixture_guard = graph_runtime_fixture_lock().await;
    let keep_tables = keep_test_tables();
    reset_graph_tables(&connection_string).await?;

    let result = async {
        let db = GraphRuntimeDb::connect(&connection_string).await?;

        let mut user = db.users.add_tracked(GraphUser {
            id: 0,
            name: "Ana".to_string(),
            posts: Collection::empty(),
            optional_posts: Collection::empty(),
        });
        assert_eq!(db.save_changes().await?, 1);
        assert!(user.id > 0);

        let mut post = db.posts.add_tracked(GraphPost {
            id: 0,
            user_id: user.id,
            title: "Inserted through graph".to_string(),
            user: Navigation::empty(),
        });
        user.posts.push_tracked_related(&post)?;
        assert_eq!(post.state(), EntityState::Added);

        assert_eq!(db.save_changes().await?, 1);
        assert!(post.id > 0);
        assert_eq!(user.state(), EntityState::Unchanged);
        assert_eq!(post.state(), EntityState::Unchanged);
        assert_eq!(post.user_id, user.id);

        let inserted = raw_post_row(&connection_string, post.id)
            .await?
            .expect("dependent inserted through graph should persist");
        assert_eq!(inserted.user_id, SqlValue::I64(user.id));
        assert_eq!(
            inserted.title,
            SqlValue::String("Inserted through graph".to_string())
        );

        let new_user = db.users.add_tracked(GraphUser {
            id: 0,
            name: "Bruno".to_string(),
            posts: Collection::empty(),
            optional_posts: Collection::empty(),
        });
        assert_eq!(db.save_changes().await?, 1);
        assert!(new_user.id > 0);

        post.user.set_tracked_related(Some(&user))?;
        let _ = post.user.take_relationship_change_batch();
        post.user_id = new_user.id;
        post.user.set_tracked_related(Some(&new_user))?;

        assert_eq!(db.save_changes().await?, 1);
        assert_eq!(post.state(), EntityState::Unchanged);
        assert_eq!(post.user_id, new_user.id);

        let moved = raw_post_row(&connection_string, post.id)
            .await?
            .expect("dependent should remain after FK move");
        assert_eq!(moved.user_id, SqlValue::I64(new_user.id));

        Ok(())
    }
    .await;

    cleanup_graph_tables(&connection_string, keep_tables).await?;
    result
}

#[tokio::test]
async fn public_save_changes_persists_optional_relationship_removal_as_null() -> Result<(), OrmError>
{
    let Some(connection_string) = test_connection_string() else {
        eprintln!(
            "skipping optional graph persistence runtime integration test because {TEST_CONNECTION_ENV} is not set"
        );
        return Ok(());
    };

    let _fixture_guard = graph_runtime_fixture_lock().await;
    let keep_tables = keep_test_tables();
    reset_graph_tables(&connection_string).await?;

    let result = async {
        let db = GraphRuntimeDb::connect(&connection_string).await?;

        let mut user = db.users.add_tracked(GraphUser {
            id: 0,
            name: "Optional owner".to_string(),
            posts: Collection::empty(),
            optional_posts: Collection::empty(),
        });
        assert_eq!(db.save_changes().await?, 1);
        assert!(user.id > 0);

        let mut optional_post = db.optional_posts.add_tracked(OptionalGraphPost {
            id: 0,
            user_id: Some(user.id),
            title: "Optional through graph".to_string(),
            user: Navigation::empty(),
        });

        assert_eq!(db.save_changes().await?, 1);
        assert!(optional_post.id > 0);
        assert_eq!(optional_post.user_id, Some(user.id));
        user.optional_posts.push_tracked_related(&optional_post)?;
        let _ = user.optional_posts.take_relationship_change_batch();

        let removed = user
            .optional_posts
            .remove_related_at(0)
            .expect("optional relationship should be loaded in wrapper");
        assert_eq!(removed.title, optional_post.title);
        let optional_post_id = optional_post.id;
        optional_post.user_id = None;
        drop(optional_post);

        assert_eq!(db.save_changes().await?, 1);

        let removed_row = raw_optional_post_row(&connection_string, optional_post_id)
            .await?
            .expect("optional dependent should remain after relationship removal");
        assert_eq!(removed_row.user_id, SqlValue::Null);

        Ok(())
    }
    .await;

    cleanup_graph_tables(&connection_string, keep_tables).await?;
    result
}

#[tokio::test]
async fn public_save_changes_rejects_required_relationship_removal_before_sql()
-> Result<(), OrmError> {
    let Some(connection_string) = test_connection_string() else {
        eprintln!(
            "skipping required graph persistence rejection integration test because {TEST_CONNECTION_ENV} is not set"
        );
        return Ok(());
    };

    let _fixture_guard = graph_runtime_fixture_lock().await;
    let keep_tables = keep_test_tables();
    reset_graph_tables(&connection_string).await?;

    let result = async {
        let db = GraphRuntimeDb::connect(&connection_string).await?;

        let mut user = db.users.add_tracked(GraphUser {
            id: 0,
            name: "Required owner".to_string(),
            posts: Collection::empty(),
            optional_posts: Collection::empty(),
        });
        assert_eq!(db.save_changes().await?, 1);
        assert!(user.id > 0);

        let post = db.posts.add_tracked(GraphPost {
            id: 0,
            user_id: user.id,
            title: "Required through graph".to_string(),
            user: Navigation::empty(),
        });

        assert_eq!(db.save_changes().await?, 1);
        assert_eq!(post.user_id, user.id);
        user.posts.push_tracked_related(&post)?;
        let _ = user.posts.take_relationship_change_batch();

        let removed = user
            .posts
            .remove_related_at(0)
            .expect("required relationship should be loaded in wrapper");
        assert_eq!(removed.title, post.title);

        let error = db
            .save_changes()
            .await
            .expect_err("required relationship removal should fail before SQL");
        assert_eq!(error.kind(), sql_orm::core::OrmErrorKind::Compile);
        assert!(
            error.message().contains("required relationship"),
            "unexpected error message: {}",
            error.message()
        );
        assert_eq!(post.state(), EntityState::Unchanged);

        let persisted = raw_post_row(&connection_string, post.id)
            .await?
            .expect("required dependent should remain after rejected removal");
        assert_eq!(persisted.user_id, SqlValue::I64(user.id));

        Ok(())
    }
    .await;

    cleanup_graph_tables(&connection_string, keep_tables).await?;
    result
}

#[tokio::test]
async fn public_save_changes_rejects_conflicting_relationship_assignments_before_sql()
-> Result<(), OrmError> {
    let Some(connection_string) = test_connection_string() else {
        eprintln!(
            "skipping graph persistence conflict runtime integration test because {TEST_CONNECTION_ENV} is not set"
        );
        return Ok(());
    };

    let _fixture_guard = graph_runtime_fixture_lock().await;
    let keep_tables = keep_test_tables();
    reset_graph_tables(&connection_string).await?;

    let result = async {
        let db = GraphRuntimeDb::connect(&connection_string).await?;

        let mut first_user = db.users.add_tracked(GraphUser {
            id: 0,
            name: "First principal".to_string(),
            posts: Collection::empty(),
            optional_posts: Collection::empty(),
        });
        let mut second_user = db.users.add_tracked(GraphUser {
            id: 0,
            name: "Second principal".to_string(),
            posts: Collection::empty(),
            optional_posts: Collection::empty(),
        });
        assert_eq!(db.save_changes().await?, 2);
        assert!(first_user.id > 0);
        assert!(second_user.id > 0);
        assert_ne!(first_user.id, second_user.id);

        let post = db.posts.add_tracked(GraphPost {
            id: 0,
            user_id: 0,
            title: "Conflicting dependent".to_string(),
            user: Navigation::empty(),
        });
        first_user.posts.push_tracked_related(&post)?;
        second_user.posts.push_tracked_related(&post)?;

        let error = db
            .save_changes()
            .await
            .expect_err("conflicting relationship assignment should fail before SQL");
        assert_eq!(error.kind(), sql_orm::core::OrmErrorKind::Compile);
        assert!(
            error.message().contains("different values"),
            "unexpected error message: {}",
            error.message()
        );
        assert_eq!(post.state(), EntityState::Added);
        assert_eq!(post.id, 0);
        assert_eq!(db.posts.query().count().await?, 0);

        Ok(())
    }
    .await;

    cleanup_graph_tables(&connection_string, keep_tables).await?;
    result
}

fn test_connection_string() -> Option<String> {
    std::env::var(TEST_CONNECTION_ENV)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn keep_test_tables() -> bool {
    matches!(
        std::env::var(KEEP_TABLES_ENV)
            .ok()
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref(),
        Some("1" | "true" | "yes" | "on")
    )
}

async fn graph_runtime_fixture_lock() -> MutexGuard<'static, ()> {
    static FIXTURE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    FIXTURE_LOCK.get_or_init(|| Mutex::new(())).lock().await
}

async fn reset_graph_tables(connection_string: &str) -> Result<(), OrmError> {
    let mut connection = MssqlConnection::connect(connection_string).await?;
    drop_graph_tables(&mut connection).await?;

    connection
        .execute(CompiledQuery::new(
            format!(
                "CREATE TABLE {USERS_TABLE} (\
                    id BIGINT IDENTITY(1,1) PRIMARY KEY,\
                    name NVARCHAR(120) NOT NULL\
                )"
            ),
            vec![],
        ))
        .await?;

    connection
        .execute(CompiledQuery::new(
            format!(
                "CREATE TABLE {POSTS_TABLE} (\
                    id BIGINT IDENTITY(1,1) PRIMARY KEY,\
                    user_id BIGINT NOT NULL,\
                    title NVARCHAR(120) NOT NULL,\
                    CONSTRAINT fk_sql_orm_graph_runtime_posts_user \
                        FOREIGN KEY (user_id) REFERENCES {USERS_TABLE}(id)\
                )"
            ),
            vec![],
        ))
        .await?;

    connection
        .execute(CompiledQuery::new(
            format!(
                "CREATE TABLE {OPTIONAL_POSTS_TABLE} (\
                    id BIGINT IDENTITY(1,1) PRIMARY KEY,\
                    user_id BIGINT NULL,\
                    title NVARCHAR(120) NOT NULL,\
                    CONSTRAINT fk_sql_orm_graph_runtime_optional_posts_user \
                        FOREIGN KEY (user_id) REFERENCES {USERS_TABLE}(id)\
                )"
            ),
            vec![],
        ))
        .await?;

    Ok(())
}

async fn cleanup_graph_tables(connection_string: &str, keep_tables: bool) -> Result<(), OrmError> {
    if keep_tables {
        return Ok(());
    }

    let mut connection = MssqlConnection::connect(connection_string).await?;
    drop_graph_tables(&mut connection).await
}

async fn drop_graph_tables(connection: &mut MssqlConnection) -> Result<(), OrmError> {
    for table in [OPTIONAL_POSTS_TABLE, POSTS_TABLE, USERS_TABLE] {
        connection
            .execute(CompiledQuery::new(
                format!("IF OBJECT_ID('{table}', 'U') IS NOT NULL DROP TABLE {table}"),
                vec![],
            ))
            .await?;
    }

    Ok(())
}

async fn raw_post_row(connection_string: &str, id: i64) -> Result<Option<GraphPostRow>, OrmError> {
    let mut connection = MssqlConnection::connect(connection_string).await?;
    connection
        .fetch_one::<GraphPostRow>(CompiledQuery::new(
            format!("SELECT [id], [user_id], [title] FROM {POSTS_TABLE} WHERE [id] = @P1"),
            vec![SqlValue::I64(id)],
        ))
        .await
}

async fn raw_optional_post_row(
    connection_string: &str,
    id: i64,
) -> Result<Option<OptionalGraphPostRow>, OrmError> {
    let mut connection = MssqlConnection::connect(connection_string).await?;
    connection
        .fetch_one::<OptionalGraphPostRow>(CompiledQuery::new(
            format!("SELECT [id], [user_id], [title] FROM {OPTIONAL_POSTS_TABLE} WHERE [id] = @P1"),
            vec![SqlValue::I64(id)],
        ))
        .await
}

#[derive(TenantContext)]
struct GraphTenant {
    tenant_id: i64,
}

#[derive(AuditFields)]
#[allow(dead_code)]
struct GraphAudit {
    #[orm(created_by)]
    #[orm(length = 120)]
    #[orm(updatable = false)]
    created_by: String,
}

#[derive(Entity, Debug, Clone, PartialEq)]
#[orm(table = "sql_orm_graph_runtime_users", schema = "dbo", tenant = GraphTenant, audit = GraphAudit)]
struct NewPrincipal {
    #[orm(primary_key)]
    #[orm(identity)]
    id: i64,
    name: String,
    #[orm(has_many(NewDependent, foreign_key = user_id))]
    posts: Collection<NewDependent>,
}

#[derive(Entity, Debug, Clone, PartialEq)]
#[orm(table = "sql_orm_graph_runtime_posts", schema = "dbo", tenant = GraphTenant, audit = GraphAudit)]
struct NewDependent {
    #[orm(primary_key)]
    #[orm(identity)]
    id: i64,
    #[orm(foreign_key(entity = NewPrincipal, column = id))]
    user_id: i64,
    title: String,
}

#[derive(DbContext)]
struct NewGraphDb {
    posts: DbSet<NewDependent>,
    users: DbSet<NewPrincipal>,
}

async fn policy_graph_db(connection: &str) -> Result<NewGraphDb, OrmError> {
    let db = NewGraphDb::connect(connection)
        .await?
        .with_tenant(GraphTenant { tenant_id: 7 })
        .with_audit_request_values(AuditRequestValues::new(vec![ColumnValue::new(
            "created_by",
            SqlValue::String("graph writer".into()),
        )]));
    for table in [USERS_TABLE, POSTS_TABLE] {
        db.raw_exec(format!("ALTER TABLE {table} ADD tenant_id BIGINT NOT NULL CHECK (tenant_id = 7), created_by NVARCHAR(120) NOT NULL CHECK (created_by = 'graph writer')")).execute().await?;
    }
    Ok(db)
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn rel003_generated_graph_keys_survive_only_committed_writes() -> Result<(), OrmError> {
    let connection = test_connection_string().expect("SQL Server connection required");
    let _guard = graph_runtime_fixture_lock().await;
    reset_graph_tables(&connection).await?;
    let result = async {
        let db = policy_graph_db(&connection).await?;
        let child = |title: &str, user_id| {
            db.posts.add_tracked(NewDependent {
                id: 0,
                user_id,
                title: title.into(),
            })
        };
        let first = child("first", 0);
        let mut second = child("second", -99);
        let mut owner = db.users.add_tracked(NewPrincipal {
            id: 0,
            name: "owner".into(),
            posts: Collection::empty(),
        });
        owner.posts.push_tracked_related(&first)?;
        owner.posts.push_tracked_related(&first)?;
        owner.posts.push_tracked_related(&second)?;

        let mut other = db.users.add_tracked(NewPrincipal {
            id: 0,
            name: "other".into(),
            posts: Collection::empty(),
        });
        other.posts.push_tracked_related(&first)?;
        let error = db.save_changes().await.unwrap_err();
        assert!(
            error.message().contains("different new principals"),
            "{error}"
        );
        assert_eq!(db.users.query().count().await?, 0);
        other.detach();

        let error = db.save_changes().await.unwrap_err();
        assert!(error.message().contains("different value"), "{error}");
        assert_eq!((owner.id, first.id, first.user_id), (0, 0, 0));
        assert_eq!(db.users.query().count().await?, 0);
        assert_eq!(db.posts.query().count().await?, 0);

        second.user_id = 0;
        db.raw_exec(format!(
            "ALTER TABLE {POSTS_TABLE} ADD CONSTRAINT valid_graph_title CHECK (title <> 'invalid')"
        ))
        .execute()
        .await?;
        second.title = "invalid".into();
        let error = db.save_changes().await.unwrap_err();
        assert!(error.message().contains("valid_graph_title"), "{error}");
        assert_eq!((owner.id, first.id, second.id), (0, 0, 0));
        assert_eq!(db.users.query().count().await?, 0);
        assert_eq!(db.posts.query().count().await?, 0);
        second.title = "second".into();
        let aborted = db
            .transaction(|tx| async move {
                assert_eq!(tx.save_changes().await?, 3);
                assert_eq!(tx.save_changes().await?, 0);
                Err::<(), _>(OrmError::transaction("abort graph"))
            })
            .await;
        assert_eq!(aborted.unwrap_err().message(), "abort graph");
        assert_eq!((owner.id, first.id, second.id), (0, 0, 0));
        assert_eq!((first.user_id, second.user_id), (0, 0));
        assert_eq!(db.users.query().count().await?, 0);
        assert_eq!(db.posts.query().count().await?, 0);
        assert_eq!(db.save_changes().await?, 3);
        assert!(owner.id > 0 && first.id > 0 && second.id > 0);
        assert_ne!(first.id, second.id);
        assert_eq!((first.user_id, second.user_id), (owner.id, owner.id));
        for post in [&first, &second] {
            assert_eq!(db.posts.find(post.id).await?.unwrap().user_id, owner.id);
        }
        assert_eq!(db.posts.query().count().await?, 2);
        assert_eq!(db.save_changes().await?, 0);
        Ok(())
    }
    .await;
    cleanup_graph_tables(&connection, keep_test_tables()).await?;
    result
}

#[derive(Entity, Debug, Clone, PartialEq)]
#[orm(table = "sql_orm_graph_runtime_users", schema = "dbo")]
struct Customer {
    #[orm(primary_key, identity)]
    id: i64,
    #[orm(unsafe_default_sql = "N'generated'")]
    name: String,
    #[orm(has_many(foreign_key = customer_id))]
    orders: Vec<Order>,
}

#[derive(Entity, Debug, Clone, PartialEq)]
#[orm(table = "sql_orm_graph_runtime_posts", schema = "dbo")]
struct Order {
    #[orm(primary_key, identity)]
    id: i64,
    #[orm(column = "user_id", foreign_key(entity = Customer, column = id))]
    customer_id: i64,
    title: String,
    #[orm(belongs_to(foreign_key = customer_id))]
    customer: Option<Customer>,
    #[orm(has_many(foreign_key = order_id))]
    lines: Vec<OrderLine>,
    #[orm(has_many(OrderLine, foreign_key = order_id))]
    explicit_lines: Collection<OrderLine>,
    #[orm(has_one(foreign_key = order_id))]
    detail: Option<OrderLine>,
}

#[derive(Entity, Debug, Clone, PartialEq)]
#[orm(table = "sql_orm_graph_runtime_optional_posts", schema = "dbo")]
struct OrderLine {
    #[orm(primary_key, identity)]
    id: i64,
    #[orm(column = "user_id", foreign_key(entity = Order, column = id))]
    order_id: i64,
    title: String,
    #[orm(rowversion)]
    version: Vec<u8>,
}

#[derive(DbContext)]
struct OrderDb {
    orders: DbSet<Order>,
    lines: DbSet<OrderLine>,
    customers: DbSet<Customer>,
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn rel004_add_tracked_inserts_native_lines_and_preserves_customer() -> Result<(), OrmError> {
    let connection = test_connection_string().expect("SQL Server connection required");
    let _guard = graph_runtime_fixture_lock().await;
    reset_graph_tables(&connection).await?;
    let result = native_order_roundtrip(&connection).await;
    cleanup_graph_tables(&connection, keep_test_tables()).await?;
    result
}

async fn order_fixture(connection: &str) -> Result<OrderDb, OrmError> {
    let db = OrderDb::connect(connection).await?;
    db.raw_exec(format!(
        "ALTER TABLE {OPTIONAL_POSTS_TABLE} DROP CONSTRAINT fk_sql_orm_graph_runtime_optional_posts_user;
         ALTER TABLE {OPTIONAL_POSTS_TABLE} ADD FOREIGN KEY (user_id) REFERENCES {POSTS_TABLE}(id);
         ALTER TABLE {OPTIONAL_POSTS_TABLE} ADD version ROWVERSION;
         INSERT INTO {USERS_TABLE} (name) VALUES ('Customer')"
    )).execute().await?;
    Ok(db)
}

async fn native_order_roundtrip(connection: &str) -> Result<(), OrmError> {
    let db = order_fixture(connection).await?;
    let customer = db.customers.query().first().await?.unwrap();
    let new_order = || Order {
        id: 0,
        customer_id: customer.id,
        title: "order".into(),
        customer: Some(customer.clone()),
        lines: Vec::new(),
        explicit_lines: Collection::empty(),
        detail: None,
    };
    let empty = db.orders.add_tracked(new_order());
    assert_eq!(db.save_changes().await?, 1);
    assert!(empty.id > 0 && empty.lines.is_empty());
    assert_eq!(empty.customer.as_ref(), Some(&customer));

    let line = |title: &str| OrderLine {
        id: 0,
        order_id: 0,
        version: vec![],
        title: title.into(),
    };
    let mut order = db.orders.add_tracked(Order {
        lines: vec![line("first"), line("second")],
        ..new_order()
    });
    order.lines[1].order_id = -1;
    assert!(
        db.save_changes()
            .await
            .unwrap_err()
            .message()
            .contains("different value")
    );
    assert_eq!(db.orders.query().count().await?, 1);
    assert_eq!(db.lines.query().count().await?, 0);
    order.lines[1].order_id = 0;
    let rollback = db
        .transaction(|tx| async move {
            assert_eq!(tx.save_changes().await?, 3);
            assert_eq!(tx.save_changes().await?, 0);
            Err::<(), _>(OrmError::transaction("rollback native graph"))
        })
        .await
        .unwrap_err();
    assert_eq!(rollback.message(), "rollback native graph");
    assert_eq!(order.state(), EntityState::Added);
    assert_eq!(order.id, 0);
    assert_eq!(order.lines, vec![line("first"), line("second")]);
    assert_eq!(db.lines.query().count().await?, 0);
    assert_eq!(db.save_changes().await?, 3);
    assert!(order.id > 0);
    assert_eq!(order.lines.len(), 2);
    assert_eq!(order.lines[0].title, "first");
    assert_eq!(order.lines[1].title, "second");
    assert_ne!(order.lines[0].id, order.lines[1].id);
    for saved in &order.lines {
        assert!(saved.id > 0);
        assert_eq!(saved.order_id, order.id);
        assert_eq!(db.lines.find(saved.id).await?.as_ref(), Some(saved));
    }
    assert_eq!(order.original(), order.current());
    assert_eq!(db.save_changes().await?, 0);
    // A persisted line cannot be reinserted as a child of a new order.
    // Cancelling this invalid root must also discard its staged first line.
    let mut invalid = db.orders.add_tracked(Order {
        lines: vec![line("transient"), order.lines[0].clone()],
        ..new_order()
    });
    assert!(
        db.save_changes()
            .await
            .unwrap_err()
            .message()
            .contains("already has a generated key")
    );
    invalid.detach();
    assert_eq!(db.save_changes().await?, 0);
    assert_eq!(db.customers.query().all().await?, vec![customer]);
    assert_eq!(db.orders.query().count().await?, 2);
    assert_eq!(db.lines.query().count().await?, 2);
    Ok(())
}

#[derive(Entity, Debug, Clone, PartialEq)]
#[orm(table = "sql_orm_graph_runtime_optional_posts", schema = "dbo")]
struct OptionalLine {
    #[orm(primary_key, identity)]
    id: i64,
    #[orm(column = "user_id", foreign_key(entity = Order, column = id))]
    order_id: Option<i64>,
    title: String,
    #[orm(belongs_to(foreign_key = order_id))]
    order: Option<Order>,
}

#[derive(DbContext)]
struct OptionalLineDb {
    lines: DbSet<OptionalLine>,
    orders: DbSet<Order>,
    customers: DbSet<Customer>,
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn rel005_edit_filtered_native_graph() -> Result<(), OrmError> {
    let connection = test_connection_string().expect("SQL Server connection required");
    let _guard = graph_runtime_fixture_lock().await;
    reset_graph_tables(&connection).await?;
    let result = edit_filtered_orders(&connection).await;
    cleanup_graph_tables(&connection, keep_test_tables()).await?;
    result
}

async fn edit_filtered_orders(connection: &str) -> Result<(), OrmError> {
    let db = order_fixture(connection).await?;
    db.raw_exec(format!("INSERT INTO {USERS_TABLE} (name) VALUES ('other');
        INSERT INTO {POSTS_TABLE} (user_id, title) VALUES (1, 'order');
        INSERT INTO {OPTIONAL_POSTS_TABLE} (user_id,title) SELECT 1, CONCAT('line ', n) FROM (VALUES (1),(2),(3),(4),(5),(6),(7),(8),(9),(10)) AS lines(n)")).execute().await?;
    let filtered = || {
        db.orders
            .query()
            .include(Order::Customer)
            .include(Order::Lines)
            .filter_included(OrderLine::id.aliased("lines").lte(2_i64))
    };
    let mut order = filtered().first_tracked().await?.unwrap();
    assert_eq!(order.lines.len(), 2);
    order.lines.reverse();
    assert_eq!(db.save_changes().await?, 0);
    let before = db.lines.query().all().await?;
    let edited = order.lines[0].id;
    order.lines[0].title = "edited".into();
    order.lines.push(OrderLine {
        id: 0,
        order_id: 0,
        title: "added".into(),
        version: vec![],
    });
    let aborted = db
        .transaction(|tx| async move {
            assert_eq!(tx.save_changes().await?, 2);
            Err::<(), _>(OrmError::transaction("abort edits"))
        })
        .await
        .unwrap_err();
    assert_eq!(aborted.message(), "abort edits");
    assert_eq!(order.lines[2].id, 0);
    assert_eq!(order.lines[0].title, "edited");
    assert_eq!(db.save_changes().await?, 2);
    let fresh = &order.lines[2];
    assert!(fresh.id > 10);
    assert_eq!(fresh.order_id, order.id);
    assert_eq!(order.original(), order.current());
    let after = db.lines.query().all().await?;
    assert_eq!(after.len(), 11);
    for row in before {
        let stored = after.iter().find(|item| item.id == row.id).unwrap();
        if row.id == edited {
            assert_eq!(stored.title, "edited");
            assert_ne!(stored.version, row.version);
        } else {
            assert_eq!(stored, &row);
        }
    }
    assert_eq!(db.save_changes().await?, 0);

    order.customer = db.customers.find(2_i64).await?;
    assert_eq!(db.save_changes().await?, 1);
    assert_eq!(order.customer_id, 2);
    assert_eq!(db.orders.find(order.id).await?.unwrap().customer_id, 2);
    let customer = order.customer.take();
    assert!(
        db.save_changes()
            .await
            .unwrap_err()
            .message()
            .contains("required foreign key")
    );
    order.customer = customer;
    assert_eq!(db.save_changes().await?, 0);

    let mut removed = db.lines.find_tracked(edited).await?.unwrap();
    db.lines.remove_tracked(&mut removed);
    order.lines.retain(|item| item.id != edited);
    assert_eq!(db.save_changes().await?, 1);
    assert!(db.lines.find(edited).await?.is_none());
    order.lines.pop(); // removing from a vector alone does not delete
    assert_eq!(db.save_changes().await?, 0);
    assert_eq!(db.lines.query().count().await?, 10);
    let stale_id = order.lines[0].id;
    db.raw_exec(format!(
        "UPDATE {OPTIONAL_POSTS_TABLE} SET title='external' WHERE id={stale_id}"
    ))
    .execute()
    .await?;
    order.lines[0].title = "stale".into();
    assert_eq!(
        db.save_changes().await.unwrap_err(),
        OrmError::ConcurrencyConflict
    );
    assert_eq!(order.lines[0].title, "stale");
    order.detach();
    let mut omitted = db
        .orders
        .query()
        .include(Order::Customer)
        .first_tracked()
        .await?
        .unwrap();
    omitted.lines.push(OrderLine {
        id: 0,
        order_id: 0,
        title: "omitted".into(),
        version: vec![],
    });
    assert_eq!(db.save_changes().await?, 0);
    assert_eq!(db.lines.query().count().await?, 10);
    let optional = OptionalLineDb::connect(connection).await?;
    let mut line = optional
        .lines
        .query()
        .include(OptionalLine::Order.then(Order::Customer))
        .first_tracked()
        .await?
        .unwrap();
    line.order.as_mut().unwrap().customer.as_mut().unwrap().name = "nested edit".into();
    assert_eq!(optional.save_changes().await?, 1);
    assert_eq!(
        optional.customers.find(2_i64).await?.unwrap().name,
        "nested edit"
    );
    line.order = None;
    assert_eq!(optional.save_changes().await?, 1);
    assert!(line.order_id.is_none());
    assert!(
        optional
            .lines
            .find(line.id)
            .await?
            .unwrap()
            .order_id
            .is_none()
    );
    assert_eq!(optional.save_changes().await?, 0);

    // Two loaded paths point to the same customer. Conflicting edits fail
    // together; equal edits are written once and both roots see the result.
    db.clear_tracker();
    db.raw_exec(format!(
        "INSERT INTO {POSTS_TABLE} (user_id,title) VALUES (2, 'second')"
    ))
    .execute()
    .await?;
    let tracked_order = |id: i64| {
        db.orders
            .query()
            .filter(Order::id.eq(id))
            .include(Order::Customer)
    };
    let mut one = tracked_order(1_i64).first_tracked().await?.unwrap();
    let mut two = tracked_order(2_i64).first_tracked().await?.unwrap();
    one.customer.as_mut().unwrap().name = "shared".into();
    two.customer.as_mut().unwrap().name = "conflict".into();
    assert!(
        db.save_changes()
            .await
            .unwrap_err()
            .message()
            .contains("conflicting edits")
    );
    two.customer.as_mut().unwrap().name = "shared".into();
    assert_eq!(db.save_changes().await?, 1);
    assert_eq!(one.customer, two.customer);
    assert_eq!(db.customers.find(2_i64).await?.unwrap().name, "shared");

    // A wrapper command and a native navigation edit share the same unit of work.
    let explicit = db.lines.add_tracked(OrderLine {
        id: 0,
        order_id: one.id,
        title: "wrapper".into(),
        version: vec![],
    });
    one.explicit_lines.push_tracked_related(&explicit)?;
    one.customer.as_mut().unwrap().name = "both".into();
    assert_eq!(db.save_changes().await?, 2);
    assert!(explicit.id > 0);
    assert_eq!(db.lines.find(explicit.id).await?.unwrap().order_id, one.id);
    assert_eq!(db.customers.find(2_i64).await?.unwrap().name, "both");
    assert_eq!(db.save_changes().await?, 0);
    two.detach();
    let mut invoice = db
        .orders
        .query()
        .filter(Order::id.eq(2_i64))
        .include(Order::Detail)
        .first_tracked()
        .await?
        .unwrap();
    assert!(invoice.detail.is_none());
    invoice.detail = Some(OrderLine {
        id: 0,
        order_id: 0,
        title: "single".into(),
        version: vec![],
    });
    assert_eq!(db.save_changes().await?, 1);
    let detail_id = invoice.detail.take().unwrap().id;
    assert!(
        db.save_changes()
            .await
            .unwrap_err()
            .message()
            .contains("required foreign key")
    );
    let mut detail = db.lines.find_tracked(detail_id).await?.unwrap();
    db.lines.remove_tracked(&mut detail);
    assert_eq!(db.save_changes().await?, 1);
    assert!(db.lines.find(detail_id).await?.is_none());
    Ok(())
}

#[derive(Insertable)]
#[orm(entity = Order)]
struct NewOrder {
    customer_id: i64,
    title: String,
    #[orm(relation = Order::Lines)]
    lines: Vec<NewLine>,
}

#[derive(Insertable)]
#[orm(entity = OrderLine)]
struct NewLine {
    title: String,
}

#[derive(Insertable)]
#[orm(entity = Order)]
struct DuplicateOrderLines {
    #[orm(relation = Order::Lines)]
    first: Vec<NewLine>,
    #[orm(relation = Order::Lines)]
    second: Vec<NewLine>,
}

#[derive(Insertable)]
#[orm(entity = Customer)]
struct NewCustomerWithOrders {
    #[orm(relation = Customer::Orders)]
    orders: Vec<NestedOrder>,
}

#[derive(Insertable)]
#[orm(entity = Order)]
struct NestedOrder {
    title: String,
    #[orm(relation = Order::Lines)]
    items: Vec<NewLine>,
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn rel006_insert_returns_atomic_order_graph() -> Result<(), OrmError> {
    let connection = test_connection_string().expect("SQL Server connection required");
    let _guard = graph_runtime_fixture_lock().await;
    reset_graph_tables(&connection).await?;
    let result = async {
        insert_order_graph(order_fixture(&connection).await?).await?;
        #[cfg(feature = "pool-bb8")]
        {
            reset_graph_tables(&connection).await?;
            order_fixture(&connection).await?;
            let pool = sql_orm::MssqlPool::builder()
                .max_size(1)
                .connect(&connection)
                .await?;
            insert_order_graph(OrderDb::from_pool(pool)).await?;
        }
        reset_graph_tables(&connection).await?;
        insert_policy_graph(&connection).await
    }
    .await;
    cleanup_graph_tables(&connection, keep_test_tables()).await?;
    result
}

async fn insert_order_graph(db: OrderDb) -> Result<(), OrmError> {
    db.raw_exec(format!(
        "ALTER TABLE {OPTIONAL_POSTS_TABLE} ADD CONSTRAINT valid_line CHECK (title <> 'invalid')"
    ))
    .execute()
    .await?;
    let input = |title: &str, lines: &[&str]| NewOrder {
        customer_id: 1,
        title: title.into(),
        lines: lines
            .iter()
            .map(|name| NewLine {
                title: (*name).into(),
            })
            .collect(),
    };
    let duplicate = DuplicateOrderLines {
        first: vec![],
        second: vec![],
    };
    assert!(
        db.orders
            .insert(duplicate)
            .await
            .unwrap_err()
            .message()
            .contains("more than once")
    );
    assert_eq!(db.orders.query().count().await?, 0);
    let empty = db.orders.insert(input("empty", &[])).await?;
    assert!(empty.id > 0 && empty.lines.is_empty());
    let order = db.orders.insert(input("two", &["first", "second"])).await?;
    assert_eq!(order.lines.len(), 2);
    assert_ne!(order.lines[0].id, order.lines[1].id);
    for (line, title) in order.lines.iter().zip(["first", "second"]) {
        assert_eq!(line.title, title);
        assert!(line.id > 0);
        assert_eq!(line.order_id, order.id);
        assert_eq!(line.version.len(), 8);
        assert_eq!(db.lines.find(line.id).await?.as_ref(), Some(line));
    }
    assert_eq!(db.save_changes().await?, 0);
    let error = db
        .orders
        .insert(input("failed", &["good", "invalid"]))
        .await
        .unwrap_err();
    assert!(error.message().contains("valid_line"), "{error}");
    assert_eq!(db.orders.query().count().await?, 2);
    assert_eq!(db.lines.query().count().await?, 2);

    let aborted = db
        .transaction(|tx| async move {
            tx.orders.insert(input("external", &["one"])).await?;
            Err::<(), _>(OrmError::transaction("abort immediate graph"))
        })
        .await
        .unwrap_err();
    assert_eq!(aborted.message(), "abort immediate graph");
    assert_eq!(db.orders.query().count().await?, 2);
    assert_eq!(db.lines.query().count().await?, 2);

    db.transaction(|tx| async move {
        tx.orders.insert(input("keep", &["kept"])).await?;
        let error = tx
            .orders
            .insert(input("discard", &["good", "invalid"]))
            .await
            .unwrap_err();
        assert!(error.message().contains("valid_line"), "{error}");
        Ok(())
    })
    .await?;
    assert_eq!(db.orders.query().count().await?, 3);
    assert_eq!(db.lines.query().count().await?, 3);
    assert_eq!(db.customers.query().count().await?, 1);
    db.raw_exec(format!(
        "ALTER TABLE {USERS_TABLE} ADD DEFAULT N'generated' FOR name"
    ))
    .execute()
    .await?;
    let customer = db
        .customers
        .insert(NewCustomerWithOrders {
            orders: vec![NestedOrder {
                title: "nested order".into(),
                items: vec![NewLine {
                    title: "last level".into(),
                }],
            }],
        })
        .await?;
    assert_eq!(customer.name, "generated");
    let nested = &customer.orders[0];
    assert_eq!(nested.customer_id, customer.id);
    assert_eq!(nested.lines[0].order_id, nested.id);
    assert_eq!(
        db.lines.find(nested.lines[0].id).await?.as_ref(),
        Some(&nested.lines[0])
    );
    Ok(())
}

#[derive(Insertable)]
#[orm(entity = NewPrincipal)]
struct PrincipalInput {
    name: String,
    #[orm(relation = NewPrincipal::Posts)]
    posts: Vec<PostInput>,
}

#[derive(Insertable)]
#[orm(entity = NewDependent)]
struct PostInput {
    title: String,
}

async fn insert_policy_graph(connection: &str) -> Result<(), OrmError> {
    let db = policy_graph_db(connection).await?;
    let parent = db
        .users
        .insert(PrincipalInput {
            name: "owner".into(),
            posts: vec![PostInput {
                title: "child".into(),
            }],
        })
        .await?;
    let child = &parent.posts.as_slice()[0];
    assert_eq!(child.user_id, parent.id);
    assert_eq!(db.posts.find(child.id).await?.as_ref(), Some(child));
    Ok(())
}
