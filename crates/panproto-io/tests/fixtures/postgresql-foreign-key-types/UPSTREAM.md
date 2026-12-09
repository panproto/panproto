# PostgreSQL foreign-key type outcomes

`matrix.json` records, for 30 column types, what PostgreSQL makes of a
foreign key from a column of each type to a primary-key column of each type:
the key refused (`key-refused`, for a type with no default B-tree operator
class), the foreign key refused as one that "cannot be implemented"
(`incomparable`), or both accepted (`implemented`). It was measured on
PostgreSQL 17.9 by `measure.py`, which runs each pair against a live server
in a transaction it rolls back:

```sh
initdb -D data -U pp --no-locale -E UTF8
pg_ctl -D data -o "-k $PWD -p 54329 -c listen_addresses=''" start
python3 -I measure.py psql -h "$PWD" -p 54329 -U pp -d postgres
```

The test `foreign_key_types_match_the_reference_and_postgresql` of
`reference_postgresql_ddl.rs` checks the reader and the reference against
every pair. The file is generated output and carries no third-party text.
