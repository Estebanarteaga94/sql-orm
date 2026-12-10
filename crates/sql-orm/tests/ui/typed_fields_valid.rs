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

fn by_people(query: DbSetQuery<Review>, text: &str) -> Result<DbSetQuery<Review>, OrmError> {
    let people = <Person as EntityFields>::fields();
    let review = Review::fields();
    query
        .where_has_relation(review.author, people.name.eq(text))?
        .where_has_relation(review.reviewer, people.nickname.contains(text))
}

fn after_include(
    query: DbSetQuery<Review>,
    text: &str,
) -> Result<DbSetQueryIncludeOne<Review, Person>, OrmError> {
    query.include::<Person>("author")?.where_has_relation(
        Review::fields().reviewer,
        <Person as EntityFields>::fields().name.eq(text),
    )
}

fn main() {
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
        Review::fields().reviewer.metadata().local_columns,
        &["reviewer_id"]
    );
}
