# Mapping Money to two columns

**Design decision (MAP-017).** Defer a public multi-column mapping API. Keep the scalar converter for values such as `Email`. For a domain value such as `Money`, the unit of validation, comparison and modification is the whole value. A future mapping must preserve that unit across queries, inserts, partial updates and tracking. The current external-map macro reads one column per registered property, and its query encoder produces one SQL parameter. [Scalar conversion contract](../crates/sql-orm-core/src/conversion.rs) · [External mapping generator](../crates/sql-orm-macros/src/external_mapping.rs)

## A design for an optional price

Consider an invoice with `price: Option<Money>`. For this example, `Money::new(amount, currency)` accepts nonnegative amounts exactly representable as `decimal(19,4)` and a supported three-letter uppercase currency code. The application defines the currencies it accepts. A different money domain might allow negative balances or use a different scale.

The invoice mapping would give `price` exclusive ownership of `price_amount` and `price_currency` in the invoice row. A second price on that invoice would need its own column names. Registration must reject collisions with other properties and policy-managed columns. The pair has the same row identity and lifecycle as its invoice. Reading it needs no join or navigation.

| Stored amount | Stored currency | Materialization of optional price |
| --- | --- | --- |
| NULL | NULL | Return `None`. |
| 12.5000 | USD | Decode both components and call `Money::new`. |
| NULL | USD | Return a mapping error identifying the property and the missing amount. |
| 12.5000 | NULL | Return a mapping error identifying the property and the missing currency. |
| −1.0000 | USD | Propagate the domain constructor error with the property and column context. |

For a required `Money`, both columns would be required. A DTO projection may select only the amount for a report. A projection promising a complete `Money` must select both components, even when the property is optional.

## Schema and migrations

For an existing invoice table, the following SQL adds an optional price. Existing rows begin with both columns NULL. The constraint enforces the **presence of the pair** for every writer. The application still validates the amount and currency through its domain constructor.

```sql
ALTER TABLE [dbo].[invoices] ADD
    [price_amount] decimal(19,4) NULL,
    [price_currency] nvarchar(3) NULL;
GO

ALTER TABLE [dbo].[invoices] WITH CHECK ADD CONSTRAINT [CK_invoices_price_pair]
    CHECK (
        ([price_amount] IS NULL AND [price_currency] IS NULL)
        OR
        ([price_amount] IS NOT NULL AND [price_currency] IS NOT NULL)
    );
```

Today, map both scalar columns on an infrastructure row type and assemble `Money` in the repository. The context exporter can generate the two columns. Its table snapshot describes columns, keys, indexes and foreign keys. The pair constraint currently needs an explicit SQL migration. Review both directions: drop the constraint before dropping or changing either member column, and restore it after both columns are ready. Dropping the columns discards stored prices. [Snapshot contract](../crates/sql-orm-migrate/src/snapshot.rs) · [Migration workflow](migrations.md)

A future implementation should include the named constraint in snapshot diffs and rollbacks. When migrating existing amount-only data, backfill currency from a business-approved source before validating the constraint. To make the price required, first populate absent prices, then set both columns to `NOT NULL`. Initially, omit database defaults for the pair. A default on just one component could turn an omitted price into a partially populated one.

## Predicates and writes

Equality with a present price would bind a decimal and a currency as separate parameters. A currency code should have a canonical storage spelling, with SQL comparison rules consistent with the domain. Ordering, ranges and sums need an explicit currency scope. Comparing ten USD to ten EUR by amount alone loses the meaning of the value.

```sql
WHERE [price_amount] = @amount AND [price_currency] = @currency
```

For an absent price, the predicate is `price_amount IS NULL AND price_currency IS NULL`. For “different from this present price”, include the absent branch explicitly if the intended semantics are Rust's `None != Some(value)`. SQL's ordinary comparisons with NULL yield unknown.

| Proposed changeset for an optional price | Effect |
| --- | --- |
| `None` | Leave both columns untouched. |
| `Some(None)` | Set both columns to NULL. |
| `Some(Some(money))` | Validate and bind both components in one UPDATE. |

A tracked edit to either component would mark the price as changed. Inserts and full-model writes would encode a complete pair or two NULLs. On partial updates, both assignments must use the same key, tenant and rowversion predicate. A concurrency failure must leave both columns and the tracked original value intact. Applications using the scalar-row workaround can keep this guarantee by exposing one repository operation that updates both components in a single statement. [Mapped changesets and concurrency](api.md#insert-and-partially-update-an-externally-mapped-model)

Revisit implementation when the mapping descriptor can own several columns, the query builder can expand a typed comparison into several bound predicates, and a changeset can expand one property under a single concurrency check. Acceptance should include mixed-null legacy rows, constructor failures, renaming either column, forward and reverse migrations, and stale rowversion updates on SQL Server.
