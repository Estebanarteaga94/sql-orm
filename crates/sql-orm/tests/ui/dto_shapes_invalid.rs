use sql_orm::prelude::*;

#[derive(Entity, Clone)]
struct Author {
    #[orm(primary_key)]
    id: i64,
    #[orm(has_many(Book, foreign_key = author_id))]
    books: Collection<Book>,
}

#[derive(Entity, Clone)]
struct Book {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity = Author, column = id))]
    author_id: i64,
}

#[derive(FromRow)]
struct IdRow { id: i64 }

fn invalid(authors: &DbSet<Author>) {
    let f = Author::fields();
    let _ = authors.query().include(f.books).select_as::<IdRow>(f.id);
    let _ = authors.query().select_as::<IdRow>(f.id).include(f.books);
    let _ = authors.query().select_as::<IdRow>(f.id).select_as::<IdRow>(f.id);
}

fn main() {}
