use sql_orm::prelude::*;

#[derive(Entity, Clone)]
struct Person {
    #[orm(primary_key)]
    id: i64,
    #[orm(column = "full_name")]
    name: String,
    nickname: Option<String>,
    fields: String,
    #[orm(has_many(Review, foreign_key = author_id))]
    reviews: Collection<Review>,
}

#[derive(Entity, Clone)]
struct Review {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity = Person, column = id, name = "fk_author"))]
    author_id: i64,
    #[orm(foreign_key(entity = Person, column = id, name = "fk_reviewer"))]
    reviewer_id: i64,
    #[orm(belongs_to(Person, foreign_key = author_id))]
    author: Navigation<Person>,
    #[orm(belongs_to(Person, foreign_key = reviewer_id))]
    reviewer: Navigation<Person>,
}

#[derive(Entity, Clone)]
struct Draft {
    id: i64,
    #[orm(foreign_key(entity = Person, column = id))]
    owner_id: i64,
    #[orm(belongs_to(Person, foreign_key = owner_id))]
    r#type: Navigation<Person>,
    #[orm(belongs_to(Person, foreign_key = owner_id))]
    self_: Navigation<Person>,
    #[orm(belongs_to(Person, foreign_key = owner_id))]
    assigned_to: Navigation<Person>,
    #[orm(belongs_to(Person, foreign_key = owner_id))]
    _assigned_to: Navigation<Person>,
}

fn by_people(query: DbSetQuery<Review>, text: &str) -> Result<DbSetQuery<Review>, OrmError> {
    let people = <Person as EntityFields>::fields();
    let review = Review::fields();
    query
        .where_has_relation(review.author, people.name.eq(text))?
        .where_has_relation(review.reviewer, people.nickname.contains(text))
}

fn query_and_load(query: DbSetQuery<Review>) -> Result<DbSetQueryIncludes<Review>, OrmError> {
    // The existing Author navigation keeps its name when the FK is author_id.
    Ok(query.where_has(Review::AuthorLink, Person::id.gt(0_i64))?
        .include(Review::Author))
}

fn after_include(
    query: DbSetQuery<Review>,
    text: &str,
) -> Result<DbSetQueryIncludes<Review>, OrmError> {
    query.include(Review::Author).where_has(
        Review::Reviewer,
        <Person as EntityFields>::fields().name.eq(text),
    )
}

fn main() {
    assert_eq!(Review::Author.name(), Review::fields().author.name());
    let d = Draft::fields();
    assert_eq!(Draft::Type.name(), d.r#type.name());
    assert_ne!(d.assigned_to.name(), d._assigned_to.name());
    assert_eq!(d.self_.name(), "self_");
    let p = <Person as EntityFields>::fields();
    let _: Relation<Person, Review, ToMany> = p.reviews;
    let _: Relation<Review, Person, ToOne> = Review::fields().author;
    assert_eq!(p.name.column().metadata().column_name, "full_name");
    assert_eq!(p.nickname.eq(None), Person::nickname.eq(None::<String>));
    assert_eq!(
        p.nickname.eq("name"),
        Person::nickname.eq("name".to_owned())
    );
    assert_eq!(
        p.name.aliased("p").eq("one"),
        Person::name.aliased("p").eq(String::from("one"))
    );
    assert_eq!(p.nickname.is_null(), Person::nickname.is_null());
    assert_eq!(
        Review::fields().author.metadata().local_columns,
        &["author_id"]
    );
    assert_eq!(
        Review::Reviewer.metadata().local_columns,
        &["reviewer_id"]
    );
}
