"""Measure which foreign keys PostgreSQL implements between column types.

For every pair of the types below, run against a live PostgreSQL server

    CREATE TABLE p (k <to> PRIMARY KEY);
    CREATE TABLE f (k <from> REFERENCES p);

in a transaction that is rolled back, after the declarations of the enum
types `e1` and `e2` and the domain `d_int`, and record whether the server
refuses the key, refuses the foreign key as one that "cannot be
implemented", or accepts both. Writes `matrix.json`:

    {"server": <version()>, "types": [...], "outcomes": {to: {from: outcome}}}

with the outcome `key-refused`, `incomparable` or `implemented`.

Usage: python3 -I measure.py <psql> <psql connection arguments...>
"""

import json
import subprocess
import sys

TYPES = [
    "smallint", "integer", "bigint", "numeric", "numeric(5,2)", "real",
    "double precision", "text", "character varying(10)", "character(2)",
    "boolean", "bytea", "date", "time", "timestamp",
    "timestamp with time zone", "uuid", "json", "jsonb", "e1", "e2", "d_int",
    "integer[]", "bigint[]", "text[]", "character varying[]",
    "character varying(5)[]", "d_int[]", "json[]", "e1[]",
]

DECLARATIONS = (
    "CREATE TYPE e1 AS ENUM ('a'); CREATE TYPE e2 AS ENUM ('a'); "
    "CREATE DOMAIN d_int AS integer;"
)


def run(psql, sql):
    result = subprocess.run(
        [*psql, "-v", "ON_ERROR_STOP=1", "-qAt", "-c", sql],
        capture_output=True,
        text=True,
        check=False,
    )
    return result.returncode == 0, result.stdout, result.stderr


def outcome(psql, key, referencing):
    ok, _, err = run(
        psql,
        f"BEGIN; {DECLARATIONS} CREATE TABLE p (k {key} PRIMARY KEY); "
        f"CREATE TABLE f (k {referencing} REFERENCES p); ROLLBACK;",
    )
    if ok:
        return "implemented"
    if "no default operator class" in err:
        return "key-refused"
    if "cannot be implemented" in err:
        return "incomparable"
    raise RuntimeError(f"{key} <- {referencing}: {err.strip()}")


def main():
    psql = sys.argv[1:]
    ok, version, err = run(psql, "SELECT version()")
    if not ok:
        raise RuntimeError(err)
    outcomes = {
        key: {referencing: outcome(psql, key, referencing) for referencing in TYPES}
        for key in TYPES
    }
    with open("matrix.json", "w", encoding="utf-8") as out:
        json.dump(
            {"server": version.strip(), "types": TYPES, "outcomes": outcomes},
            out,
            indent=1,
        )
        out.write("\n")


if __name__ == "__main__":
    main()
