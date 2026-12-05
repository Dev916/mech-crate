#!/bin/bash
# Stop and remove services
# Usage: ./scripts/down.sh [service]

set -e

source ./scripts/.bashrc

# Check if we have previous run context
if ! ls tmp/up/*.txt 1>/dev/null 2>&1; then
    echo "No previous runs found. Nothing to stop."
    exit 0
fi

files=$(cat tmp/up/*.txt)

if [ -n "$1" ]; then
    # Stop only the names the saved context defines. Compose rejects a stop
    # for a service its files do not declare ("no such service"), and this
    # script is what `make dev s=<svc>` runs first: a service that has never
    # been started must not abort its own first start (bd:mech-crate-svy).
    known=$(docker compose -p "$COMPOSE_PROJECT_NAME" $files config --services 2>/dev/null || true)
    targets=""
    # Intentionally unquoted: $1 is a whitespace-separated list of names.
    for name in $1; do
        if grep -qxF -- "$name" <<<"$known"; then
            targets="$targets $name"
        fi
    done
    targets="${targets# }"
    if [ -z "$targets" ]; then
        echo "Nothing to stop for: $1"
        exit 0
    fi
    echo "docker compose -p $COMPOSE_PROJECT_NAME $files stop $targets"
    docker compose -p "$COMPOSE_PROJECT_NAME" $files stop $targets
    docker compose -p "$COMPOSE_PROJECT_NAME" $files rm -f $targets
else
    echo "docker compose -p $COMPOSE_PROJECT_NAME $files down -t0"
    docker compose -p "$COMPOSE_PROJECT_NAME" $files down -t0
    rm -rf tmp/up/*.txt
fi
