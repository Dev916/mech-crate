#!/bin/bash
# Build and run services in production mode
# Usage: ./scripts/prod.sh [service ...]
#
# What `make up` does not do, and why this exists:
#
#   * It BUILDS. `make up` starts whatever image is already tagged, and the dev
#     and production targets of a service share one tag, so `make up` straight
#     after `make dev` runs the development image (bd:mech-crate-6p7).
#   * It starts from a clean context. `make up s=<svc>` folds in the compose
#     files saved by earlier runs, which after a `make dev` include the dev
#     override. Here the running stack is taken down first (volumes are kept)
#     and only the base compose files are used.
#   * It starts every service those files define, not just the one named, so a
#     recipe's sidecars (queue worker, scheduler) come up with the app.

set -e

source ./scripts/.bashrc

# Take down whatever this project is running, in whichever mode.
if ls tmp/up/*.txt 1>/dev/null 2>&1; then
    files=$(cat tmp/up/*.txt)
    echo "docker compose -p $COMPOSE_PROJECT_NAME $files down -t0"
    docker compose -p "$COMPOSE_PROJECT_NAME" $files down -t0 --remove-orphans || true
    rm -f tmp/up/*.txt
fi

# Ensure project is initialized (network + secrets)
./scripts/init.sh >/dev/null 2>&1 || true

# Base compose files only: no dev overrides, no saved context.
files=$(compose_context_files "${1:-}" "false")

if [ -z "$files" ]; then
    if [[ -n "${1:-}" ]]; then
        echo "No service configuration found for '$1'"
    else
        echo "No services found (no compose files in docker/compose/)"
    fi
    echo ""
    echo "Add a service first:"
    echo "  mx add api --recipe=nuxt"
    exit 1
fi

# No service filter: everything the selected files define.
MECH_UP_ARGS="--build" run_service_in_context "$files" ""
