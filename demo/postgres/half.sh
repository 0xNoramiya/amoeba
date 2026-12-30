#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# A Postgres that can be divided. The first machine keeps all writers. A daughter has everything the first machine had
# at the cut, accepts no writes, and replicates from the first machine from there on.
#   half.sh start     the machine's program: Postgres, and in front of it one PgBouncer for writers and four for readers
#   half.sh before    before a division: creates a slot that keeps the log for the daughter, and pauses the writers
#   half.sh captured  right after the capture: resumes the writers. In the daughter they stay paused
#   half.sh after     after the division: resumes the writers if they are still paused, and keeps or drops the slot
#   half.sh settled   in the daughter: finds the cut, and replicates from there
#   half.sh gone      in the first machine when a daughter is gone: drops its slot
# The guest service tells the last five which division it is (AMOEBA_DIVISION). Read from the environment at the first
# start: WRITER_PASSWORD, READER_PASSWORD, and POOL, the most connections each PgBouncer opens to Postgres (4).
set -eu
WRITERS=6432 READERS='6433 6434 6435 6436'
home=/amoeba run=/run/half
export PGDATA=/var/lib/postgresql/data PATH=/usr/local/bin:/usr/bin:/bin:/usr/local/sbin:/usr/sbin:/sbin
say() { echo "half: $*"; }
# Runs SQL as the superuser, by the Unix socket. A daughter refuses writes by default. This script's own are exempt.
ours() { PGOPTIONS='-c default_transaction_read_only=off' su-exec postgres psql -XqAt -v ON_ERROR_STOP=1 -d app "$@"; }
first() {
	PGCONNECT_TIMEOUT=3 PGPASSWORD=$(cat $home/follower) \
		psql -XqAt -v ON_ERROR_STOP=1 -h "$AMOEBA_FIRST" -U follower -d app "$@"
}
pool() { su-exec postgres psql -XqAt -h $run -p "$1" -U pgbouncer pgbouncer -c "$2"; }

setup() {
	install -d -o postgres "$PGDATA" $home
	su-exec postgres initdb -U postgres --auth=trust >/dev/null
	cat >>"$PGDATA/postgresql.conf" <<-C
		listen_addresses = '*'
		wal_level = logical
		max_connections = 200
		# A daughter's place is kept until she is known to be gone. This is for when nobody can say.
		max_slot_wal_keep_size = 4GB
		wal_sender_timeout = 10s
		wal_receiver_timeout = 10s
		wal_retrieve_retry_interval = 1s
	C
	# From outside only a daughter connects to Postgres directly. All others go through PgBouncer. "samenet" would
	# not work, because virtax gives a machine an address without a subnet.
	printf 'local all all trust\nhost app follower all scram-sha-256\n' >"$PGDATA/pg_hba.conf"
	head -c 24 /dev/urandom | base64 >$home/follower
	chmod 600 $home/follower
	printf '"writer" "%s"\n"reader" "%s"\n' "$WRITER_PASSWORD" "$READER_PASSWORD" >$home/users
	chown postgres $home/users
	chmod 600 $home/users
	su-exec postgres pg_ctl -w -s -l $home/log start
	su-exec postgres createdb app
	ours -v follower="$(cat $home/follower)" <<-'Q'
		create role writer login;
		create role reader login;
		create role follower login replication password :'follower';
		grant create on schema public to writer;
		alter default privileges for role writer in schema public grant select on tables to reader;
		create extension pg_walinspect;
		create schema amoeba; grant usage on schema amoeba to follower;
		-- The bytes of the log from one place to another, by which two halves find where they part.
		create function amoeba.log(since pg_lsn, until pg_lsn) returns bytea
			language sql security definer set search_path = pg_catalog as $$
			with page as (
				select '0/0'::pg_lsn + n * 8192 as at
				from generate_series(div(since - '0/0', 8192), div(until - '0/0' - 1, 8192)) n
			),
			whole as (
				select string_agg(pg_read_binary_file('pg_wal/' || pg_walfile_name(at + 1),
					((at - '0/0') % (16 * 1024 * 1024))::bigint, 8192), '' order by at) as it
				from page
			)
			select substring(it from ((since - '0/0') % 8192)::int + 1 for (until - since)::int) from whole
		$$;
		revoke all on function amoeba.log from public; grant execute on function amoeba.log to follower;
	Q
	if [ -e $home/schema.sql ]; then ours -c 'set role writer' -f $home/schema.sql; fi
	# From here on a table needs a primary key for updates and deletes.
	ours -c 'create publication half for all tables'
	su-exec postgres pg_ctl -w -s stop
}

# Starts a PgBouncer at port $1. With $2 `user=reader` every client is a reader, whatever user name it gives.
# The three timeouts are off. PgBouncer measures them by the wall clock, and disconnects a client whose wait began at a
# time that is now in the future. virtax sets the clock when a machine resumes after a pause, sometimes slightly back.
bouncer() {
	cat >$run/$1.ini <<-C
		[databases]
		app = host=/var/run/postgresql dbname=app $2
		[pgbouncer]
		listen_addr = *
		listen_port = $1
		unix_socket_dir = $run
		pidfile = $run/$1.pid
		auth_type = scram-sha-256
		auth_file = $home/users
		pool_mode = transaction
		default_pool_size = ${POOL:-4}
		max_client_conn = 5000
		query_wait_timeout = 0
		client_login_timeout = 0
		server_connect_timeout = 0
		log_connections = 0
		log_disconnections = 0
	C
	su-exec postgres pgbouncer -q $run/$1.ini 2>>$home/log.$1 &
}

start() {
	command -v pgbouncer >/dev/null || apk add -q --no-cache pgbouncer
	install -d -o postgres $run /var/run/postgresql
	[ -s "$PGDATA/PG_VERSION" ] || setup
	touch $home/log
	chown postgres $home/log
	for port in $READERS; do bouncer "$port" 'user=reader'; done
	bouncer $WRITERS ''
	# Postgres does not replace this shell (no exec): the PgBouncers would then be its children, and Postgres
	# restarts when any of its children is killed.
	su-exec postgres postgres >>$home/log 2>&1 &
	main=$! code=0
	trap 'kill -INT $main' INT TERM
	while kill -0 $main 2>/dev/null; do
		code=0
		wait $main || code=$?
	done
	exit $code
}

slot() { echo "half_$1"; }
# Runs twice in a successful division, and also after `before` has failed. So the writers may not be paused at all.
resume() { [ -e $home/no-pause ] || said=$(pool $WRITERS RESUME 2>&1) || case $said in *'not paused'*) ;; *)
	say "the writers do not go on: $said"
	return 1
	;;
esac }
# The output of each command goes to log.half, because the daemon reports only how the command ended.
case $1 in before | captured | after | settled | gone)
	exec >>$home/log.half 2>&1
	echo "$(date -u +%T) $1 ${AMOEBA_DIVISION-} ${AMOEBA_OUTCOME-}"
	;;
esac
drop() {
	ours -c "select pg_terminate_backend(active_pid, 3000) from pg_replication_slots where slot_name = '$1' and active" \
		>/dev/null
	ours -c "select pg_drop_replication_slot(slot_name) from pg_replication_slots where slot_name = '$1'" >/dev/null
}

case $1 in
start) start ;;
before)
	[ "$(ours -c 'select count(*) from pg_subscription')" = 0 ] || {
		say 'this one follows another, and only the first machine can be divided'
		exit 1
	}
	# Drops slots of divisions whose end was never reported. A successful division has its daughter recorded in
	# `has`. An old record for this division's number is removed first, because a family that was retired and
	# adopted again counts from one. Slots with other names are not Amoeba's.
	rm -f "$home/has/$(slot "$AMOEBA_DIVISION")"
	for left in $(
		ours -c "select slot_name from pg_replication_slots where not active and slot_name like 'half\\_%'"
	); do
		[ -e "$home/has/$left" ] || drop "$left"
	done
	# Creating the slot waits until every transaction that is running now has ended.
	ours -c "select pg_create_logical_replication_slot('$(slot "$AMOEBA_DIVISION")', 'pgoutput')" >/dev/null
	# PAUSE waits for the writers' current transactions, and holds back later ones. It comes last, so that the
	# writers wait only for the cut.
	[ -e $home/no-pause ] || pool $WRITERS PAUSE
	;;
captured) resume ;;
after)
	code=0
	resume || code=1
	case $AMOEBA_OUTCOME in
	divided)
		mkdir -p $home/has
		echo "$AMOEBA_DAUGHTER" >"$home/has/$(slot "$AMOEBA_DIVISION")"
		;;
	called-off) drop "$(slot "$AMOEBA_DIVISION")" ;;
	esac
	exit $code
	;;
gone)
	drop "$(slot "$AMOEBA_DIVISION")"
	rm -f "$home/has/$(slot "$AMOEBA_DIVISION")"
	;;
settled)
	mine=$(slot "$AMOEBA_DIVISION")
	work=$(mktemp -d)
	# No caller connects to the writers' port in a daughter. The first machine executes what waits in this queue.
	kill -9 "$(cat $run/$WRITERS.pid)" || true
	ours -c 'alter system set default_transaction_read_only = on' -c 'select pg_reload_conf()' \
		-c "select pg_terminate_backend(pid) from pg_stat_activity where usename in ('writer', 'follower')" \
		>/dev/null
	[ -n "$AMOEBA_FIRST" ] || {
		say 'the first machine has no second net, so nobody can follow her'
		exit 1
	}
	# Each half writes a message of its own, so that the two logs differ before either ends.
	since=$(ours -c "select restart_lsn from pg_replication_slots where slot_name = '$mine'")
	[ -n "$since" ] || {
		say "there is no slot $mine to follow from"
		exit 1
	}
	ours -c "select pg_logical_emit_message(true, 'amoeba', 'the daughter of $AMOEBA_DIVISION')" >/dev/null
	first -c "select pg_logical_emit_message(true, 'amoeba', 'the mother in $AMOEBA_DIVISION')" >/dev/null
	until=$(ours -c "select least(pg_current_wal_flush_lsn(), '$(first -c 'select pg_current_wal_flush_lsn()')')")
	log="select encode(amoeba.log('$since', '$until'), 'hex')"
	ours -c "$log" >"$work/hers"
	first -c "$log" >"$work/first"
	digit=$(cmp "$work/hers" "$work/first" | sed 's/.*\(char\|byte\) \([0-9]*\).*/\2/')
	[ -n "$digit" ] || {
		say "the two logs do not differ from $since to $until"
		exit 1
	}
	cut=$(ours -c "select min(start_lsn) from pg_get_wal_records_info('$since', pg_current_wal_flush_lsn())
		where end_lsn > '$since'::pg_lsn + ($digit - 1) / 2")
	# The daughter's copies of the first machine's slots would keep its own log for no one.
	until [ "$(ours -c 'select count(*) from pg_replication_slots')" = 0 ]; do
		for name in $(ours -c 'select slot_name from pg_replication_slots'); do
			drop "$name" 2>/dev/null || sleep 0.1
		done
	done
	rm -rf "$work" $home/has
	ours -v to="host=$AMOEBA_FIRST user=follower password=$(cat $home/follower) dbname=app connect_timeout=3" \
		-v slot="$mine" -v cut="$cut" <<-'Q' >/dev/null
			create subscription half connection :'to' publication half
				with (copy_data = false, create_slot = false, enabled = false, slot_name = :'slot');
			select pg_replication_origin_advance('pg_' || oid, :'cut') from pg_subscription;
			alter subscription half enable;
		Q
	echo "$cut" >$home/cut
	say "follows $AMOEBA_FIRST from $cut, $since was the slot's"
	;;
*)
	sed -n '3,13s/^# //p' "$0"
	exit 2
	;;
esac
