#!/bin/sh
set -eu

if [ "$#" -ne 2 ]; then
    printf 'Usage: sh deploy/docker/check.sh <guest-origin> <host-origin>\n' >&2
    exit 2
fi

guest_origin=${1%/}
host_origin=${2%/}
guest_address=${guest_origin%:*}
guest_port=${guest_origin##*:}
host_port=${host_origin##*:}

status() {
    curl --noproxy '*' --max-time 3 --silent --show-error --output /dev/null \
        --write-out '%{http_code}' "$1"
}

expect_status() {
    actual=$(status "$1")
    if [ "$actual" != "$2" ]; then
        printf '%s returned HTTP %s, expected %s\n' "$1" "$actual" "$2" >&2
        exit 1
    fi
}

expect_status "$guest_origin/health" 204
expect_status "$guest_origin/host" 200
expect_status "$guest_origin/host/assets/host.css" 200
expect_status "$guest_origin/library" 401
expect_status "$guest_origin/tv" 404
expect_status "$guest_origin/tv/join.svg" 404
expect_status "$guest_origin/debug/state" 404
expect_status "$host_origin/health" 204
expect_status "$host_origin/" 200
expect_status "$host_origin/admin-preview" 308
expect_status "$host_origin/tv" 200
expect_status "$host_origin/tv/join.svg" 200

if [ "$guest_port" != "$host_port" ] && status "$guest_address:$host_port/health" >/dev/null 2>&1; then
    printf 'The admin port responded on the guest address\n' >&2
    exit 1
fi

printf 'LAN Guest and Host pages respond, catalog admission is required, and TV and local Host routes stay local.\n'
