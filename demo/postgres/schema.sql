-- SPDX-License-Identifier: Apache-2.0
-- The tables that e2e/postgres.py writes and reads. A client's `n` only grows, and `log` has a row for each step.
create table steps (client int primary key, n bigint not null);
create table log (client int, n bigint, said text not null, at timestamptz not null default clock_timestamp(), primary key (client, n));
create table accounts (id int primary key, balance bigint not null, filler text not null);
insert into steps select g, 0 from generate_series(0, 63) g;
insert into accounts select g, 0, repeat('x', 80) from generate_series(1, 100000) g;
