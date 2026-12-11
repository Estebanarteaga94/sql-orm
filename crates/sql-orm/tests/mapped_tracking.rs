use sql_orm::prelude::*;

#[derive(Clone)]
struct Team {
    id: i64,
    members: Vec<Member>,
}
#[derive(Clone)]
struct Member {
    id: i64,
    team_id: Option<i64>,
    lead_id: i64,
    reviewer_id: i64,
    lead: Option<Person>,
    reviewer: Option<Box<Person>>,
}
#[derive(Clone)]
struct Person {
    id: i64,
    name: String,
    office: i64,
}

struct TeamMap;
struct MemberMap;
struct PersonMap;

fn team(id: i64) -> Result<Team, OrmError> {
    Ok(Team {
        id,
        members: vec![],
    })
}
#[entity_mapping(Team,writable,factory=team)]
impl EntityConfiguration<Team> for TeamMap {
    fn configure(b: &mut EntityBuilder<Team>) {
        b.to_table("map007_teams");
        b.has_key::<i64>(Team::id).is_identity();
    }
}
#[entity_mapping(Member, writable)]
impl EntityConfiguration<Member> for MemberMap {
    fn configure(b: &mut EntityBuilder<Member>) {
        b.to_table("map007_members");
        b.has_key::<i64>(Member::id).is_identity();
        b.property::<Option<i64>>(Member::team_id);
        b.property::<i64>(Member::lead_id);
        b.property::<i64>(Member::reviewer_id);
        b.belongs_to::<TeamMap>()
            .foreign_key(Member::team_id)
            .inverse_many(Team::Members);
        b.belongs_to::<PersonMap>()
            .foreign_key(Member::lead_id)
            .navigation(Member::Lead);
        b.belongs_to::<PersonMap>()
            .foreign_key(Member::reviewer_id)
            .navigation(Member::Reviewer);
    }
}
macro_rules! people {
    ($map:ident,$table:tt) => {
        #[entity_mapping(Person, writable)]
        impl EntityConfiguration<Person> for $map {
            fn configure(b: &mut EntityBuilder<Person>) {
                b.to_table($table);
                b.has_key::<i64>(Person::id);
                b.property::<String>(Person::name);
                b.property::<i64>(Person::office);
            }
        }
    };
}
people!(PersonMap, "map007_people");
mod archives {
    use super::{EntityBuilder, EntityConfiguration, Person, entity_mapping};
    pub(super) struct ArchiveMap;
    people!(ArchiveMap, "map007_archives");
}

#[derive(DbContext)]
struct Db {
    teams: MappedDbSet<TeamMap>,
    members: MappedDbSet<MemberMap>,
    people: MappedDbSet<PersonMap>,
    archives: MappedDbSet<archives::ArchiveMap>,
}

#[derive(FromRow)]
struct Count {
    n: i64,
}

#[tokio::test]
#[ignore = "requires SQL_ORM_TEST_CONNECTION_STRING"]
async fn map007_tracks_nested_edits_once_per_map() -> Result<(), OrmError> {
    let db = Db::connect(&std::env::var("SQL_ORM_TEST_CONNECTION_STRING").unwrap()).await?;
    let result = db
        .transaction(|tx| async move {
            fixture(&tx).await?;
            verify(&tx).await?;
            Err::<(), _>(OrmError::transaction("rollback MAP-007 fixture"))
        })
        .await;
    assert_eq!(result.unwrap_err().message(), "rollback MAP-007 fixture");
    db.clear_tracker();
    let mut added = db.teams.add_tracked(Team {
        id: 0,
        members: vec![Member {
            id: 0,
            team_id: None,
            lead_id: 1,
            reviewer_id: 1,
            lead: Some(Person {
                id: 1,
                name: "live".into(),
                office: 4,
            }),
            reviewer: None,
        }],
    });
    for _ in 0..2 {
        let handle = &mut added;
        let result = db
            .transaction(|tx| async move {
                fixture(&tx).await?;
                assert_eq!(tx.save_changes().await?, 2);
                let inserted = tx
                    .members
                    .query()
                    .filter(Member::team_id.eq(2_i64))
                    .count()
                    .await?;
                assert_eq!(inserted, 1);
                assert!(handle.members[0].lead.is_some());
                handle.members[0].reviewer_id = 2;
                tx.raw_exec("INSERT dbo.map007_people VALUES(2,'other',5)")
                    .execute()
                    .await?;
                assert_eq!(tx.save_changes().await?, 1);
                assert_eq!(
                    tx.members
                        .query()
                        .filter(Member::reviewer_id.eq(2_i64))
                        .count()
                        .await?,
                    1
                );
                Err::<(), _>(OrmError::transaction("retry added graph"))
            })
            .await;
        assert_eq!(result.unwrap_err().message(), "retry added graph");
        assert_eq!(added.id, 0);
        assert_eq!(added.members[0].id, 0);
        assert_eq!(added.state(), EntityState::Added);
    }
    Ok(())
}

async fn fixture(tx: &Db) -> Result<(), OrmError> {
    tx.raw_exec("CREATE TABLE dbo.map007_teams(id bigint IDENTITY PRIMARY KEY);
            CREATE TABLE dbo.map007_people(id bigint PRIMARY KEY,name nvarchar(60),office bigint,
                valid_from datetime2 GENERATED ALWAYS AS ROW START HIDDEN NOT NULL,
                valid_to datetime2 GENERATED ALWAYS AS ROW END HIDDEN NOT NULL,
                PERIOD FOR SYSTEM_TIME(valid_from, valid_to))
                WITH (SYSTEM_VERSIONING = ON (HISTORY_TABLE = dbo.map007_history));
            CREATE TABLE dbo.map007_archives(id bigint PRIMARY KEY,name nvarchar(60),office bigint);
            CREATE TABLE dbo.map007_members(id bigint IDENTITY PRIMARY KEY,team_id bigint NULL REFERENCES dbo.map007_teams(id),lead_id bigint REFERENCES dbo.map007_people(id),reviewer_id bigint REFERENCES dbo.map007_people(id));
            INSERT dbo.map007_teams DEFAULT VALUES;
            INSERT dbo.map007_people VALUES(1,'live',4);
            INSERT dbo.map007_archives VALUES(1,'archived',2);
            INSERT dbo.map007_members VALUES(1,1,1)").execute().await?;
    Ok(())
}

async fn verify(db: &Db) -> Result<(), OrmError> {
    let mut team = db
        .teams
        .query()
        .include(Team::Members.then(Member::Lead))
        .include(Team::Members.then(Member::Reviewer))
        .first_tracked()
        .await?
        .unwrap();
    let mut archived = db.archives.query().first_tracked().await?.unwrap();
    team.members[0].lead.as_mut().unwrap().name = "updated".into();
    team.members[0].reviewer.as_mut().unwrap().office = 8;
    archived.name = "historical".into();
    assert_eq!(db.save_changes().await?, 2);
    assert_eq!(team.members[0].lead.as_ref().unwrap().office, 8);
    assert_eq!(team.members[0].reviewer.as_ref().unwrap().name, "updated");
    assert_eq!(db.people.query().first().await?.unwrap().name, "updated");
    assert_eq!(
        db.archives.query().first().await?.unwrap().name,
        "historical"
    );
    assert_eq!(
        db.raw::<Count>("SELECT COUNT_BIG(*) AS n FROM dbo.map007_history")
            .first()
            .await?
            .unwrap()
            .n,
        1
    );
    assert_eq!(db.save_changes().await?, 0);
    team.members[0].lead.as_mut().unwrap().name = "first edit".into();
    team.members[0].reviewer.as_mut().unwrap().name = "incompatible".into();
    let conflict = db.save_changes().await.unwrap_err();
    assert!(conflict.message().contains("conflicting edits"));
    assert_eq!(db.people.query().first().await?.unwrap().name, "updated");
    team.members[0].reviewer.as_mut().unwrap().name = "first edit".into();
    assert_eq!(db.save_changes().await?, 1);
    team.members.push(Member {
        id: 0,
        team_id: None,
        lead_id: 1,
        reviewer_id: 1,
        lead: None,
        reviewer: None,
    });
    assert_eq!(db.save_changes().await?, 1);
    assert!(team.members[1].id > 0);
    assert_eq!(team.members[1].team_id, Some(team.id));
    team.members.pop();
    assert_eq!(db.save_changes().await?, 1);
    assert_eq!(
        db.members
            .query()
            .filter(Member::team_id.is_null())
            .count()
            .await?,
        1
    );
    Ok(())
}
