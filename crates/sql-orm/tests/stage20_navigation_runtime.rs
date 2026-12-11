#[path = "stage20/nested_paths.rs"]
mod nested_paths;

use sql_orm::prelude::*;
use sql_orm::query::{CompiledQuery, Expr, Predicate};
use sql_orm::tiberius::MssqlConnection;

const TEST_CONNECTION_ENV: &str = "SQL_ORM_TEST_CONNECTION_STRING";
const KEEP_TABLES_ENV: &str = "KEEP_TEST_TABLES";
const PAYMENTS_TABLE: &str = "dbo.sql_orm_nav_payments";
const USERS_TABLE: &str = "dbo.sql_orm_nav_users";
const PROFILES_TABLE: &str = "dbo.sql_orm_nav_profiles";
const POSTS_TABLE: &str = "dbo.sql_orm_nav_posts";

#[derive(Entity, Debug, Clone)]
#[orm(table = "sql_orm_nav_users", schema = "dbo")]
struct RuntimeUser {
    #[orm(primary_key)]
    id: i64,
    #[orm(length = 120)]
    name: String,
    #[orm(has_one(RuntimeProfile, foreign_key = user_id))]
    profile: Navigation<RuntimeProfile>,
    #[orm(has_many(RuntimePost, foreign_key = user_id))]
    posts: Collection<RuntimePost>,
    #[orm(has_many(RuntimePayment, foreign_key = user_id))]
    payments: Collection<RuntimePayment>,
}

#[derive(Entity, Debug, Clone)]
#[orm(table = "sql_orm_nav_profiles", schema = "dbo")]
struct RuntimeProfile {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity = RuntimeUser, column = id))]
    user_id: i64,
    #[orm(length = 120)]
    bio: String,
}

#[derive(Entity, Debug, Clone)]
#[orm(table = "sql_orm_nav_posts", schema = "dbo")]
struct RuntimePost {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity = RuntimeUser, column = id))]
    user_id: i64,
    #[orm(length = 120)]
    title: String,
    #[orm(belongs_to(RuntimeUser, foreign_key = user_id))]
    user: Navigation<RuntimeUser>,
}

#[derive(Entity, Debug, Clone)]
#[orm(table = "sql_orm_nav_payments", schema = "dbo")]
struct RuntimePayment {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity = RuntimeUser, column = id))]
    user_id: i64,
}

#[derive(DbContext)]
struct RuntimeNavigationDb {
    pub users: DbSet<RuntimeUser>,
    pub profiles: DbSet<RuntimeProfile>,
    pub posts: DbSet<RuntimePost>,
    pub payments: DbSet<RuntimePayment>,
}

#[test]
fn generated_include_setters_classify_unknown_navigation_as_mapping_error() {
    let mut user = RuntimeUser {
        id: 1,
        name: "Ana".to_string(),
        profile: Navigation::empty(),
        posts: Collection::empty(),
        payments: Collection::empty(),
    };

    let profile_error =
        <RuntimeUser as IncludeNavigation<RuntimeProfile>>::set_included_navigation(
            &mut user, "missing", None,
        )
        .unwrap_err();
    assert!(
        profile_error
            .message()
            .contains("does not support include navigation")
    );
    assert_eq!(profile_error.kind(), sql_orm::core::OrmErrorKind::Mapping);

    let collection_error =
        <RuntimeUser as IncludeCollection<RuntimePost>>::set_included_collection(
            &mut user,
            "missing",
            Vec::new(),
        )
        .unwrap_err();
    assert!(
        collection_error
            .message()
            .contains("does not support include collection")
    );
    assert_eq!(
        collection_error.kind(),
        sql_orm::core::OrmErrorKind::Mapping
    );
}

#[tokio::test]
async fn val004_certifies_policy_scoped_graphs_and_groups() -> Result<(), OrmError> {
    let Some(connection) = test_connection_string() else {
        eprintln!("skipping query certification because {TEST_CONNECTION_ENV} is not set");
        return Ok(());
    };
    nested_paths::verify(&connection).await
}

#[tokio::test]
async fn navigation_runtime_loads_graph_shapes_against_real_sql_server() -> Result<(), OrmError> {
    let Some(connection_string) = test_connection_string() else {
        eprintln!(
            "skipping navigation runtime integration test because {TEST_CONNECTION_ENV} is not set"
        );
        return Ok(());
    };

    let keep_tables = keep_test_tables();
    reset_navigation_tables(&connection_string).await?;
    seed_navigation_rows(&connection_string).await?;
    announce_test_tables(keep_tables);

    let result = async {
        let db = RuntimeNavigationDb::connect(&connection_string).await?;
        api005_check_flat_dto(&db).await?;
        qry009_check_join_cardinality(&db).await?;
        qry010_check_complete_collection(&db).await?;
        qry011_check_split_graph_and_statement_counts(&connection_string).await?;

        let user_with_profile = db
            .users
            .query()
            .include(RuntimeUser::fields().profile.joined())
            .filter(Predicate::eq(
                Expr::from(RuntimeUser::id),
                Expr::value(SqlValue::I64(1)),
            ))
            .first()
            .await?
            .expect("user with has_one profile");

        let profile = user_with_profile
            .profile
            .as_ref()
            .expect("has_one profile should be loaded");
        assert_eq!(profile.id, 10);
        assert_eq!(profile.user_id, 1);
        assert_eq!(profile.bio, "Profile Ana");

        let user_without_profile = db
            .users
            .query()
            .include(RuntimeUser::fields().profile.joined())
            .filter(Predicate::eq(
                Expr::from(RuntimeUser::id),
                Expr::value(SqlValue::I64(2)),
            ))
            .first()
            .await?
            .expect("user without has_one profile should still be returned");
        assert!(
            user_without_profile.profile.as_ref().is_none(),
            "missing has_one rows must leave the navigation empty without dropping the root"
        );

        let post_with_user = db
            .posts
            .query()
            .include(RuntimePost::fields().user.joined())
            .filter(Predicate::eq(
                Expr::from(RuntimePost::id),
                Expr::value(SqlValue::I64(100)),
            ))
            .first()
            .await?
            .expect("post with belongs_to user");

        let post_user = post_with_user
            .user
            .as_ref()
            .expect("belongs_to user should be loaded");
        assert_eq!(post_user.id, 1);
        assert_eq!(post_user.name, "Ana");

        let overflow = db
            .users
            .query()
            .include(RuntimeUser::fields().posts.joined().max_joined_rows(2))
            .all()
            .await
            .unwrap_err();
        assert!(overflow.message().contains("configured limit of 2"));

        let users_with_posts = db
            .users
            .query()
            .include(RuntimeUser::fields().posts.joined())
            .filter(Predicate::eq(
                Expr::from(RuntimeUser::id),
                Expr::value(SqlValue::I64(1)),
            ))
            .all()
            .await?;
        assert_eq!(users_with_posts.len(), 1);

        let mut included_titles = users_with_posts[0]
            .posts
            .as_slice()
            .iter()
            .map(|post| post.title.as_str())
            .collect::<Vec<_>>();
        included_titles.sort_unstable();
        assert_eq!(included_titles, vec!["First post", "Second post"]);

        let users_with_all_posts = db
            .users
            .query()
            .include(RuntimeUser::fields().posts.joined().max_joined_rows(3))
            .order_by(RuntimeUser::id.asc())
            .all()
            .await?;
        assert_eq!(
            users_with_all_posts
                .iter()
                .map(|user| user.id)
                .collect::<Vec<_>>(),
            vec![1, 2],
            "include_many must group joined rows without duplicating roots"
        );

        let mut first_user_titles = users_with_all_posts[0]
            .posts
            .as_slice()
            .iter()
            .map(|post| post.title.as_str())
            .collect::<Vec<_>>();
        first_user_titles.sort_unstable();
        assert_eq!(first_user_titles, vec!["First post", "Second post"]);
        assert_eq!(users_with_all_posts[1].posts.as_slice().len(), 1);
        assert_eq!(
            users_with_all_posts[1].posts.as_slice()[0].title,
            "Other post"
        );

        let mut loaded_user = db.users.find(1_i64).await?.expect("materialized user");
        assert!(loaded_user.posts.as_slice().is_empty());
        db.users
            .load_collection(&mut loaded_user, RuntimeUser::fields().posts)
            .await?;

        let mut explicit_titles = loaded_user
            .posts
            .as_slice()
            .iter()
            .map(|post| post.title.as_str())
            .collect::<Vec<_>>();
        explicit_titles.sort_unstable();
        assert_eq!(explicit_titles, vec!["First post", "Second post"]);

        let mut tracked_user = db.users.find_tracked(1_i64).await?.expect("tracked user");
        assert_eq!(tracked_user.state(), EntityState::Unchanged);
        db.users
            .load_collection_tracked(&mut tracked_user, RuntimeUser::fields().posts)
            .await?;
        assert_eq!(tracked_user.state(), EntityState::Unchanged);
        assert_eq!(tracked_user.current().posts.as_slice().len(), 2);

        let bounded_nested_post = db
            .posts
            .query()
            .include(RuntimePost::fields().user.joined())
            .filter(Predicate::eq(
                Expr::from(RuntimePost::id),
                Expr::value(SqlValue::I64(101)),
            ))
            .first()
            .await?
            .expect("bounded nested step post");
        let mut bounded_nested_user = bounded_nested_post
            .user
            .as_ref()
            .expect("bounded nested step user")
            .clone();
        db.users
            .load_collection(&mut bounded_nested_user, RuntimeUser::fields().posts)
            .await?;
        assert_eq!(bounded_nested_user.posts.as_slice().len(), 2);

        let mut bounded_nested_root = db
            .users
            .query()
            .include(RuntimeUser::fields().profile.joined())
            .filter(Predicate::eq(
                Expr::from(RuntimeUser::id),
                Expr::value(SqlValue::I64(1)),
            ))
            .first()
            .await?
            .expect("bounded nested root user");
        assert!(
            bounded_nested_root.profile.as_ref().is_some(),
            "root has_one include should populate the first graph edge"
        );
        db.users
            .load_collection(&mut bounded_nested_root, RuntimeUser::fields().posts)
            .await?;
        let mut bounded_root_titles = bounded_nested_root
            .posts
            .as_slice()
            .iter()
            .map(|post| post.title.as_str())
            .collect::<Vec<_>>();
        bounded_root_titles.sort_unstable();
        assert_eq!(bounded_root_titles, vec!["First post", "Second post"]);
        assert!(
            bounded_nested_root.posts.as_slice()[0]
                .user
                .as_ref()
                .is_none(),
            "bounded graph loading must not introduce hidden nested includes"
        );

        qry012_check_collection_root_windows(&db).await?;
        qry013_check_independent_paths(&db).await?;
        qry014_check_expression_order(&db).await?;
        qry015_check_group_page(&db).await?;
        api003_check_typed_graph(&connection_string).await?;
        Ok(())
    }
    .await;

    cleanup_navigation_tables(&connection_string, keep_tables).await?;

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

fn announce_test_tables(keep_tables: bool) {
    if keep_tables {
        eprintln!("keeping navigation runtime integration tables because {KEEP_TABLES_ENV}=1");
    } else {
        eprintln!("created navigation runtime integration tables");
    }
}

async fn reset_navigation_tables(connection_string: &str) -> Result<(), OrmError> {
    let mut connection = MssqlConnection::connect(connection_string).await?;

    drop_navigation_tables(&mut connection).await?;

    connection
        .execute(CompiledQuery::new(
            format!(
                "CREATE TABLE {USERS_TABLE} (\
                    id BIGINT NOT NULL PRIMARY KEY,\
                    name NVARCHAR(120) NOT NULL\
                )"
            ),
            vec![],
        ))
        .await?;

    connection
        .execute(CompiledQuery::new(
            format!(
                "CREATE TABLE {PROFILES_TABLE} (\
                    id BIGINT NOT NULL PRIMARY KEY,\
                    user_id BIGINT NOT NULL,\
                    bio NVARCHAR(120) NOT NULL,\
                    CONSTRAINT fk_sql_orm_nav_profiles_user \
                        FOREIGN KEY (user_id) REFERENCES {USERS_TABLE}(id)\
                )"
            ),
            vec![],
        ))
        .await?;

    connection
        .execute(CompiledQuery::new(
            format!(
                "CREATE TABLE {POSTS_TABLE} (\
                    id BIGINT NOT NULL PRIMARY KEY,\
                    user_id BIGINT NOT NULL,\
                    title NVARCHAR(120) NOT NULL,\
                    CONSTRAINT fk_sql_orm_nav_posts_user \
                        FOREIGN KEY (user_id) REFERENCES {USERS_TABLE}(id)\
                )"
            ),
            vec![],
        ))
        .await?;

    connection.execute(CompiledQuery::new(format!(
        "CREATE TABLE {PAYMENTS_TABLE} (id BIGINT PRIMARY KEY, user_id BIGINT NOT NULL REFERENCES {USERS_TABLE}(id))"
    ),vec![])).await?;
    Ok(())
}

async fn seed_navigation_rows(connection_string: &str) -> Result<(), OrmError> {
    let mut connection = MssqlConnection::connect(connection_string).await?;

    connection
        .execute(CompiledQuery::new(
            format!("INSERT INTO {USERS_TABLE} (id, name) VALUES (@P1, @P2), (@P3, @P4)"),
            vec![
                SqlValue::I64(1),
                SqlValue::String("Ana".to_string()),
                SqlValue::I64(2),
                SqlValue::String("Bruno".to_string()),
            ],
        ))
        .await?;

    connection
        .execute(CompiledQuery::new(
            format!("INSERT INTO {PROFILES_TABLE} (id, user_id, bio) VALUES (@P1, @P2, @P3)"),
            vec![
                SqlValue::I64(10),
                SqlValue::I64(1),
                SqlValue::String("Profile Ana".to_string()),
            ],
        ))
        .await?;

    connection
        .execute(CompiledQuery::new(
            format!(
                "INSERT INTO {POSTS_TABLE} (id, user_id, title) \
                 VALUES (@P1, @P2, @P3), (@P4, @P5, @P6), (@P7, @P8, @P9)"
            ),
            vec![
                SqlValue::I64(100),
                SqlValue::I64(1),
                SqlValue::String("First post".to_string()),
                SqlValue::I64(101),
                SqlValue::I64(1),
                SqlValue::String("Second post".to_string()),
                SqlValue::I64(102),
                SqlValue::I64(2),
                SqlValue::String("Other post".to_string()),
            ],
        ))
        .await?;

    Ok(())
}

async fn cleanup_navigation_tables(
    connection_string: &str,
    keep_tables: bool,
) -> Result<(), OrmError> {
    if keep_tables {
        return Ok(());
    }

    let mut connection = MssqlConnection::connect(connection_string).await?;
    drop_navigation_tables(&mut connection).await
}

async fn drop_navigation_tables(connection: &mut MssqlConnection) -> Result<(), OrmError> {
    for table in [PAYMENTS_TABLE, POSTS_TABLE, PROFILES_TABLE, USERS_TABLE] {
        connection
            .execute(CompiledQuery::new(
                format!("IF OBJECT_ID('{table}', 'U') IS NOT NULL DROP TABLE {table}"),
                vec![],
            ))
            .await?;
    }

    Ok(())
}

#[derive(Debug, PartialEq, FromRow)]
struct ProfileSummary {
    id: i64,
    bio: Option<String>,
}

async fn api005_check_flat_dto(db: &RuntimeNavigationDb) -> Result<(), OrmError> {
    let user = RuntimeUser::fields();
    let bio = RuntimeProfile::fields().bio.aliased("profile");
    let projected = query! {
        from u: RuntimeUser in (db.users.query());
        left join u.profile as p;
        where u.id > 0;
        select ProfileSummary { id: u.id, bio: p.bio };
        distinct;
        order by u.id asc;
    }
    .all()
    .await?;
    let same = db
        .users
        .query()
        .composed()
        .left_join_relation(user.profile.aliased("p"))
        .filter(user.id.gt(0))
        .select_as::<ProfileSummary>((
            user.id.as_("id"),
            RuntimeProfile::fields().bio.aliased("p").as_("bio"),
        ))
        .distinct()
        .order_by(user.id.asc())
        .all()
        .await?;
    assert_eq!(projected, same);
    assert_eq!(projected.len(), 2);
    assert!(projected[1].bio.is_none());
    let rows = db
        .users
        .query()
        .select_as::<ProfileSummary>((user.id, bio.upper().as_("bio")))
        .left_join_relation(user.profile)
        .filter(user.id.gt(0))
        .order_by(user.id.asc());
    assert_eq!(
        rows.clone().all().await?,
        vec![
            ProfileSummary {
                id: 1,
                bio: Some("PROFILE ANA".into())
            },
            ProfileSummary { id: 2, bio: None }
        ]
    );
    assert_eq!(
        rows.paginate(PageRequest::new(2, 1)).first().await?,
        Some(ProfileSummary { id: 2, bio: None })
    );
    Ok(())
}

#[derive(Debug, FromRow)]
struct DistinctUserId {
    id: i64,
}

// Uses the existing navigation fixture: two users, three posts, and one profile.
async fn qry009_check_join_cardinality(db: &RuntimeNavigationDb) -> Result<(), OrmError> {
    let joined = db
        .users
        .query()
        .try_inner_join_navigation(RuntimeUser::fields().posts)?;
    assert_eq!(
        joined
            .clone()
            .select(RuntimeUser::id)
            .distinct()
            .take(1)
            .count()
            .await?,
        3
    );
    assert_eq!(
        joined
            .clone()
            .take(1)
            .count_distinct(RuntimeUser::id)
            .await?,
        2
    );
    let ids = joined
        .clone()
        .distinct()
        .select(RuntimeUser::id)
        .order_by(RuntimeUser::id.asc())
        .all_as::<DistinctUserId>()
        .await?;
    assert_eq!(ids.iter().map(|row| row.id).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(
        joined
            .filter(RuntimeUser::id.eq(-1_i64))
            .count_distinct(RuntimeUser::id)
            .await?,
        0
    );
    let profiles = db
        .users
        .query()
        .try_left_join_navigation(RuntimeUser::fields().profile)?;
    assert_eq!(
        profiles.clone().count_distinct(RuntimeProfile::id).await?,
        1
    );
    assert_eq!(
        profiles
            .filter(RuntimeUser::id.eq(2_i64))
            .count_distinct(RuntimeProfile::id)
            .await?,
        0
    );
    Ok(())
}

#[test]
fn qry009_distinct_requires_projected_order_columns_and_preserves_first_and_pagination() {
    use sql_orm::query::{Pagination, Query, SelectProjection, SelectQuery};
    use sql_orm::sqlserver::SqlServerCompiler;
    let projected = SelectQuery::from_entity_as::<RuntimeUser>("u")
        .select([SelectProjection::expr_as(
            RuntimeUser::id.aliased("u").into(),
            "user_id",
        )])
        .order_by(RuntimeUser::id.aliased("u").asc());
    let compiled =
        SqlServerCompiler::compile_query(&Query::SelectDistinct(projected.clone())).unwrap();
    assert!(
        compiled
            .sql
            .starts_with("SELECT DISTINCT [u].[id] AS [user_id]")
    );
    let first = SqlServerCompiler::compile_distinct_select_first(&projected).unwrap();
    assert!(first.sql.starts_with("SELECT DISTINCT TOP (1) "));
    let paged = projected.clone().paginate(Pagination::new(4, 2));
    let first = SqlServerCompiler::compile_distinct_select_first(&paged).unwrap();
    assert!(!first.sql.contains("TOP"));
    assert_eq!(first.params, [SqlValue::I64(4), SqlValue::I64(1)]);
    let invalid = projected.order_by(RuntimeUser::name.aliased("u").asc());
    assert!(
        SqlServerCompiler::compile_distinct_select(&invalid)
            .unwrap_err()
            .message()
            .contains("ORDER BY column u.name")
    );
    assert!(SqlServerCompiler::compile_select(&invalid).is_ok());
}

#[test]
fn qry009_grouped_count_distinct_uses_one_expression_and_preserves_bind_order() {
    use sql_orm::query::{AggregateExpr, AggregatePredicate, AggregateProjection, AggregateQuery};
    use sql_orm::sqlserver::SqlServerCompiler;
    let grouped = AggregateQuery::from_entity::<RuntimePost>()
        .group_by([RuntimePost::user_id])
        .project([AggregateProjection::count_distinct_as(
            RuntimePost::title,
            "titles",
        )])
        .filter(RuntimePost::id.gt(10_i64))
        .having(AggregatePredicate::gt(
            AggregateExpr::count_distinct(RuntimePost::title),
            SqlValue::I32(1),
        ));
    let compiled = SqlServerCompiler::compile_aggregate(&grouped).unwrap();
    assert_eq!(
        compiled
            .sql
            .matches("COUNT(DISTINCT [dbo].[sql_orm_nav_posts].[title])")
            .count(),
        2
    );
    assert!(compiled.sql.ends_with(" > @P2)"));
    assert_eq!(compiled.params, [SqlValue::I64(10), SqlValue::I32(1)]);
}

#[test]
fn qry010_correlated_scopes_share_parameters_and_resolve_shadowed_aliases() {
    use sql_orm::query::{SelectQuery, Subquery};
    use sql_orm::sqlserver::ReadOperandTypes;
    let types = ReadOperandTypes::for_entity::<RuntimeUser>();
    let users = SelectQuery::from_entity_as::<RuntimeUser>("u")
        .filter(RuntimeUser::name.aliased("u").eq("Ana".to_owned()));
    let posts = Subquery::for_entity::<RuntimePost>(Some("p"))
        .filter(Predicate::eq(
            RuntimePost::user_id.aliased("p").into(),
            RuntimeUser::id.aliased("u").into(),
        ))
        .filter(RuntimePost::title.aliased("p").eq("First post".to_owned()));
    let query = users
        .clone()
        .filter(posts.clone().exists())
        .filter(RuntimeUser::id.aliased("u").gt(0_i64));
    let compiled = types.compile_select(&query).unwrap();
    assert!(compiled.sql.contains("EXISTS (SELECT 1 FROM"));
    assert!(compiled.sql.contains("[p].[user_id] = [u].[id]"));
    assert_eq!(
        compiled.params,
        [
            SqlValue::String("Ana".into()),
            SqlValue::String("First post".into()),
            SqlValue::I64(0)
        ]
    );
    let membership = posts.clone().contains(
        RuntimeUser::id.aliased("u"),
        RuntimePost::user_id.aliased("p"),
    );
    assert!(
        types
            .compile_select(&users.clone().filter(membership))
            .unwrap()
            .sql
            .contains("[u].[id] IN (SELECT [p].[user_id]")
    );
    let wrong_type = posts.clone().contains(
        RuntimeUser::id.aliased("u"),
        RuntimePost::title.aliased("p"),
    );
    assert!(
        types
            .compile_select(&users.clone().filter(wrong_type))
            .unwrap_err()
            .message()
            .contains("incompatible")
    );
    let absent = posts.filter(RuntimeUser::id.aliased("absent").eq(1_i64));
    assert!(
        types
            .compile_select(&users.clone().filter(absent.exists()))
            .unwrap_err()
            .message()
            .contains("outside the query scope")
    );
    let shadow = Subquery::for_entity::<RuntimePost>(Some("u"))
        .filter(RuntimePost::id.aliased("u").eq(1_i64));
    assert!(
        types
            .compile_select(&users.clone().filter(shadow.clone().not_exists()))
            .unwrap()
            .sql
            .contains("NOT EXISTS")
    );
    let hidden = shadow.filter(RuntimeUser::id.aliased("u").eq(1_i64));
    assert!(
        types
            .compile_select(&users.filter(hidden.exists()))
            .unwrap_err()
            .message()
            .contains("outside the query scope")
    );
}

async fn qry010_check_complete_collection(db: &RuntimeNavigationDb) -> Result<(), OrmError> {
    let matching = || RuntimePost::title.eq("First post".to_owned());
    let users = db
        .users
        .query()
        .include(RuntimeUser::fields().posts.joined())
        .where_has(RuntimeUser::fields().posts, matching())?
        .all()
        .await?;
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].id, 1);
    let mut ids: Vec<_> = users[0]
        .posts
        .as_slice()
        .iter()
        .map(|post| post.id)
        .collect();
    ids.sort_unstable();
    assert_eq!(ids, [100, 101]);
    assert_eq!(
        db.users
            .query()
            .where_missing(RuntimeUser::fields().posts, matching())?
            .count()
            .await?,
        1
    );
    assert_eq!(
        db.users
            .query()
            .where_in_subquery(RuntimeUser::id, RuntimePost::user_id, matching())?
            .count()
            .await?,
        1
    );
    Ok(())
}

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tracing::{
    Event, Metadata, Subscriber,
    instrument::WithSubscriber,
    span::{Attributes, Id, Record},
};

enum Starts {
    Count(Arc<AtomicUsize>),
    Statements(Arc<std::sync::Mutex<Vec<String>>>),
}

struct SqlField<'a>(&'a mut Vec<String>);
impl tracing::field::Visit for SqlField<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "sql" {
            self.0.push(format!("{value:?}"));
        }
    }
}
impl Subscriber for Starts {
    fn enabled(&self, meta: &Metadata<'_>) -> bool {
        meta.target() == "orm.query.start"
    }
    fn event(&self, event: &Event<'_>) {
        match self {
            Self::Count(counter) => {
                counter.fetch_add(1, Ordering::Relaxed);
            }
            Self::Statements(sql) => event.record(&mut SqlField(&mut sql.lock().unwrap())),
        }
    }
    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

async fn qry011_check_split_graph_and_statement_counts(connection: &str) -> Result<(), OrmError> {
    let db = RuntimeNavigationDb::connect_with_options(
        connection,
        MssqlOperationalOptions::new().with_tracing(MssqlTracingOptions::enabled()),
    )
    .await?;
    db.transaction(|tx| async move {
        let count = Arc::new(AtomicUsize::new(0));
        let subscriber = || Starts::Count(count.clone());
        let mut tracked = tx.posts.find_tracked(100_i64).await?.expect("seeded post");
        tracked.current_mut().title = "edited in memory".into();
        let roots = tx
            .users
            .query()
            .try_inner_join_navigation(RuntimeUser::fields().posts.aliased("dup"))?
            .include(RuntimeUser::fields().posts.aliased("loaded"))
            .order_by(RuntimeUser::id.desc())
            .all()
            .with_subscriber(subscriber())
            .await?;
        assert_eq!(count.swap(0, Ordering::Relaxed), 2);
        assert_eq!(roots.iter().map(|u| u.id).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(roots[0].posts.as_slice().len(), 1);
        assert_eq!(roots[1].posts.as_slice().len(), 2);
        assert!(
            roots[1]
                .posts
                .as_slice()
                .iter()
                .any(|p| p.id == 100 && p.title == "edited in memory")
        );

        let graph = tx
            .users
            .query()
            .include(RuntimeUser::fields().posts)
            .include(RuntimeUser::fields().profile)
            .include(RuntimeUser::fields().payments)
            .order_by(RuntimeUser::id.asc())
            .first()
            .with_subscriber(subscriber())
            .await?
            .unwrap();
        assert_eq!(count.swap(0, Ordering::Relaxed), 4);
        assert!(
            graph
                .posts
                .as_slice()
                .iter()
                .any(|p| p.id == 100 && p.title == "edited in memory")
        );

        // Leave room for exactly one parent key per child statement.
        let allowed = std::iter::repeat_n(100_i64, sql_orm::sqlserver::MAX_BOUND_VALUES - 1);
        let roots = tx
            .users
            .query()
            .include(RuntimeUser::fields().posts)
            .filter_included(RuntimePost::id.aliased("posts").is_in(allowed))
            .order_by(RuntimeUser::id.asc())
            .all()
            .with_subscriber(subscriber())
            .await?;
        assert_eq!(count.swap(0, Ordering::Relaxed), 3);
        assert_eq!(roots.len(), 2);
        assert_eq!(roots[0].posts.as_slice().len(), 1);
        assert!(roots[1].posts.as_slice().is_empty());

        let empty = tx
            .users
            .query()
            .filter(RuntimeUser::id.eq(-1_i64))
            .include(RuntimeUser::fields().posts)
            .all()
            .with_subscriber(subscriber())
            .await?;
        assert!(empty.is_empty());
        assert_eq!(count.load(Ordering::Relaxed), 1);
        Ok(())
    })
    .await
}

async fn api003_check_typed_graph(connection: &str) -> Result<(), OrmError> {
    let db = RuntimeNavigationDb::connect_with_options(
        connection,
        MssqlOperationalOptions::new().with_tracing(MssqlTracingOptions::enabled()),
    )
    .await?;
    // Twenty-one tied roots: twelve children on the first, none on the second,
    // one on each remaining root. Crossing the page boundary exercises the PK tie-break.
    let users = (1..=21)
        .map(|id| format!("({}, 'tie')", 500 + id))
        .collect::<Vec<_>>()
        .join(",");
    db.raw_exec(format!(
        "INSERT INTO {USERS_TABLE} (id,name) VALUES {users}"
    ))
    .execute()
    .await?;
    let posts = (0..12)
        .map(|i| (1000 + i, 501))
        .chain((503..=521).map(|id| (1000 + id, id)))
        .map(|(id, owner)| format!("({id},{owner},'test')"))
        .collect::<Vec<_>>()
        .join(",");
    db.raw_exec(format!(
        "INSERT INTO {POSTS_TABLE} (id,user_id,title) VALUES {posts}"
    ))
    .execute()
    .await?;

    let f = RuntimeUser::fields();
    let base = sql_orm::query! {
        from u: RuntimeUser in (db.users.query());
        where u.id > 500;
        include u.posts;
    };
    let calls = Arc::new(AtomicUsize::new(0));
    let trace = || Starts::Count(calls.clone());
    for (id, children) in [(500, None), (501, Some(12)), (502, Some(0))] {
        let row = base
            .clone()
            .filter(f.id.eq(id))
            .first()
            .with_subscriber(trace())
            .await?;
        assert_eq!(row.map(|r| r.posts.as_slice().len()), children);
        assert_eq!(
            calls.swap(0, Ordering::Relaxed),
            if children.is_some() { 2 } else { 1 }
        );
    }

    let base = base.include(f.profile).include(f.posts);
    let optional_filter = |mut graph: DbSetQueryIncludes<RuntimeUser>, name: Option<&str>| {
        if let Some(name) = name {
            graph = graph.filter(f.name.eq(name));
        }
        graph
    };
    let page = optional_filter(base.clone(), Some("tie"))
        .order_by(f.name.asc())
        .paginate(PageRequest::new(1, 20));
    let rows = page.clone().all().with_subscriber(trace()).await?;
    assert_eq!(calls.swap(0, Ordering::Relaxed), 3);
    assert_eq!(
        rows.iter().map(|r| r.id).collect::<Vec<_>>(),
        (501..=520).collect::<Vec<_>>()
    );
    assert_eq!(rows[0].posts.as_slice().len(), 12);
    assert!(rows[1].posts.as_slice().is_empty());
    assert!(
        rows[2..]
            .iter()
            .all(|r| r.posts.as_slice().len() == 1 && r.posts.as_slice()[0].user_id == r.id)
    );
    assert_eq!(page.count().with_subscriber(trace()).await?, 21);
    assert_eq!(calls.swap(0, Ordering::Relaxed), 1);
    let last = optional_filter(base, None)
        .order_by(f.name.asc())
        .paginate(PageRequest::new(2, 20))
        .first()
        .await?
        .unwrap();
    assert_eq!(last.id, 521);

    let joined = db
        .users
        .query()
        .filter(f.id.gt(500))
        .try_inner_join_navigation(RuntimeUser::fields().posts.aliased("matched"))?;
    let graph = joined.clone().include(f.posts);
    assert_eq!(joined.count().await?, 31);
    assert_eq!(graph.clone().count().with_subscriber(trace()).await?, 31);
    assert_eq!(
        graph.count_distinct(f.id).with_subscriber(trace()).await?,
        20
    );
    assert_eq!(calls.swap(0, Ordering::Relaxed), 2);
    let error = db
        .users
        .query()
        .include(f.posts)
        .take(3)
        .paginate(PageRequest::new(1, 2))
        .all()
        .with_subscriber(trace())
        .await
        .unwrap_err();
    assert!(error.message().contains("window"));
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    Ok(())
}

// Two additional roots in the fixture, one with three children and one with none.
async fn qry012_check_collection_root_windows(db: &RuntimeNavigationDb) -> Result<(), OrmError> {
    db.raw_exec(format!(
        "INSERT INTO {USERS_TABLE} (id, name) VALUES (3, 'Ada'), (4, 'Ada')"
    ))
    .execute()
    .await?;
    db.raw_exec(format!(
        "INSERT INTO {POSTS_TABLE} (id, user_id, title) VALUES
        (103, 3, 'qualifying'), (104, 3, 'other'), (105, 3, 'last')"
    ))
    .execute()
    .await?;

    let first = db
        .users
        .query()
        .filter(RuntimeUser::id.eq(3_i64))
        .include(RuntimeUser::fields().posts.joined())
        .first()
        .await?
        .expect("three-post user");
    let mut ids: Vec<_> = first.posts.as_slice().iter().map(|p| p.id).collect();
    ids.sort_unstable();
    assert_eq!(ids, [103, 104, 105]);

    let page = |number| -> Result<_, OrmError> {
        Ok(db
            .users
            .query()
            .filter(RuntimeUser::id.gt(2_i64))
            .try_left_join_navigation(RuntimeUser::fields().posts.aliased("matches"))?
            .include(RuntimeUser::fields().posts.joined())
            .order_by(RuntimeUser::name.asc())
            .paginate(PageRequest::new(number, 1)))
    };
    let roots = page(1)?
        .where_has(
            RuntimeUser::fields().posts,
            RuntimePost::title.eq("qualifying".to_owned()),
        )?
        .all()
        .await?;
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].posts.as_slice().len(), 3);
    let second = page(2)?.first().await?.expect("second distinct root");
    assert_eq!(second.id, 4);
    assert!(second.posts.as_slice().is_empty());
    assert!(page(3)?.first().await?.is_none());
    Ok(())
}

async fn qry013_check_independent_paths(db: &RuntimeNavigationDb) -> Result<(), OrmError> {
    db.raw_exec(format!(
        "INSERT INTO {PAYMENTS_TABLE} (id,user_id) VALUES (20,1),(21,1),(22,1)"
    ))
    .execute()
    .await?;
    let users = db
        .users
        .query()
        .filter(RuntimeUser::id.is_in([1_i64, 4]))
        .include(RuntimeUser::fields().profile)
        .include(RuntimeUser::fields().posts)
        .include(RuntimeUser::fields().payments.aliased("p"))
        .filter_included(RuntimePayment::id.aliased("p").lt(22_i64))
        .order_by(RuntimeUser::id.asc())
        .all()
        .await?;
    assert_eq!(users.len(), 2);
    assert_eq!(users[0].profile.as_ref().unwrap().id, 10);
    let mut posts: Vec<_> = users[0]
        .posts
        .as_slice()
        .iter()
        .map(|post| post.id)
        .collect();
    posts.sort_unstable();
    assert_eq!(posts, [100, 101]);
    let mut payments: Vec<_> = users[0].payments.as_slice().iter().map(|p| p.id).collect();
    payments.sort_unstable();
    assert_eq!(payments, [20, 21]);
    assert_eq!(users[1].id, 4);
    assert!(users[1].profile.as_ref().is_none());
    assert!(users[1].posts.as_slice().is_empty() && users[1].payments.as_slice().is_empty());
    Ok(())
}

#[test]
fn qry014_compiles_order_expressions_in_scope_and_parameter_order() {
    use sql_orm::query::{Pagination, SelectProjection, SelectQuery};
    use sql_orm::sqlserver::ReadOperandTypes;
    let types = ReadOperandTypes::for_entity::<RuntimePost>();
    let weighted = RuntimePost::id
        .times(RuntimePost::user_id)
        .times(SqlValue::I64(2));
    let query = SelectQuery::from_entity::<RuntimePost>()
        .filter(RuntimePost::id.lt(100_i64))
        .order_by(weighted.clone().desc())
        .order_by(RuntimePost::title.lower().asc())
        .order_by(RuntimePost::id.asc())
        .paginate(Pagination::new(1, 2));
    let compiled = types.compile_select(&query).unwrap();
    assert!(compiled.sql.ends_with("ORDER BY (([dbo].[sql_orm_nav_posts].[id] * [dbo].[sql_orm_nav_posts].[user_id]) * @P2) DESC, LOWER([dbo].[sql_orm_nav_posts].[title]) ASC, [dbo].[sql_orm_nav_posts].[id] ASC OFFSET @P3 ROWS FETCH NEXT @P4 ROWS ONLY"));
    assert_eq!(
        compiled.params,
        [
            SqlValue::I64(100),
            SqlValue::I64(2),
            SqlValue::I64(1),
            SqlValue::I64(2)
        ]
    );

    let distinct = SelectQuery::from_entity::<RuntimePost>()
        .select([SelectProjection::expr_as(weighted.clone(), "score")])
        .order_by(weighted.desc());
    let compiled = types.compile_distinct_select(&distinct).unwrap();
    assert!(compiled.sql.ends_with("ORDER BY 1 DESC"));
    assert_eq!(compiled.params, [SqlValue::I64(2)]);
    assert!(
        types
            .compile_distinct_select(&distinct.order_by(RuntimePost::title.lower().asc()))
            .is_err()
    );
    let query = SelectQuery::from_entity::<RuntimePost>();
    assert!(
        types
            .compile_select(&query.clone().order_by(RuntimePost::id.lower().asc()))
            .is_err()
    );
    assert!(
        types
            .compile_select(&query.order_by(RuntimeUser::name.lower().desc()))
            .unwrap_err()
            .message()
            .contains("outside the query scope")
    );
}

async fn qry014_check_expression_order(db: &RuntimeNavigationDb) -> Result<(), OrmError> {
    db.raw_exec(format!("INSERT INTO {POSTS_TABLE} (id,user_id,title) VALUES (6,1,'ALPHA'),(3,2,'alpha'),(4,2,'Zoo'),(2,3,'zeta'),(1,1,'Beta')")).execute().await?;
    let rows = db
        .posts
        .query()
        .filter(RuntimePost::id.lt(100_i64))
        .order_by(RuntimePost::id.times(RuntimePost::user_id).desc())
        .order_by(RuntimePost::title.lower().asc())
        .order_by(RuntimePost::id.asc())
        .paginate(PageRequest::new(2, 2))
        .all()
        .await?;
    assert_eq!(rows.iter().map(|p| p.id).collect::<Vec<_>>(), [6, 2]);
    Ok(())
}

#[derive(Debug, PartialEq, FromRow)]
struct UserPostCount {
    user_id: i64,
    post_count: i32,
}

async fn qry015_check_group_page(db: &RuntimeNavigationDb) -> Result<(), OrmError> {
    let posts = RuntimePost::id.aliased("p");
    let before = db
        .users
        .query()
        .try_inner_join_navigation(RuntimeUser::fields().posts.aliased("p"))?
        .filter(posts.gt(99_i64))
        .group_by(RuntimeUser::id)?;
    let after = db
        .users
        .query()
        .group_by(RuntimeUser::id)?
        .try_inner_join_navigation(RuntimeUser::fields().posts.aliased("p"))?
        .filter(posts.gt(99_i64));
    let page = |group: DbSetGroupedQuery<RuntimeUser>| {
        group
            .select_aggregate((
                AggregateProjection::group_key_as(RuntimeUser::id, "user_id"),
                AggregateProjection::count_as("post_count"),
            ))
            .having(AggregatePredicate::gte(
                AggregateExpr::count_all(),
                SqlValue::I32(2),
            ))
            .order_by(AggregateOrderBy::desc(AggregateExpr::count_all()))
            .order_by(AggregateOrderBy::asc(AggregateExpr::group_key(
                RuntimeUser::id,
            )))
            .paginate(PageRequest::new(2, 1))
    };
    let expected = vec![UserPostCount {
        user_id: 1,
        post_count: 2,
    }];
    assert_eq!(page(before).all_as::<UserPostCount>().await?, expected);
    assert_eq!(page(after).all_as::<UserPostCount>().await?, expected);
    Ok(())
}
