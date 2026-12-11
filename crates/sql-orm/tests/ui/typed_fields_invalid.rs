use sql_orm::prelude::*;

#[derive(Entity, Clone)]
struct Author {
    #[orm(primary_key)]
    id: i64,
}

#[derive(Entity, Clone)]
struct Article {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity = Author, column = id))]
    author_id: i64,
    #[orm(belongs_to(Author, foreign_key = author_id))]
    author: Navigation<Author>,
}

fn wrong_root(query: DbSetQuery<Author>) {
    let _ = query.where_has_relation(Article::fields().author, Author::fields().id.eq(1));
}

fn main() {
    let id = Article::fields().id;
    let _ = id.contains("1");
    let _ = id.eq("1");
    let _ = id.is_null();
}

fn disconnected_path() {
    let relation = Article::fields().author;
    let _ = relation.then(relation);
}

fn invalid_includes(query: DbSetQuery<Article>) {
    let _ = query.clone().include("author");
    let _ = query.include(Article::fields().author.joined().max_joined_rows(5));
}
