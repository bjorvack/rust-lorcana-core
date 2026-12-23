#!/bin/sh
# Container entrypoint for the lorcana-dev image (docs/docker.md).
#
# Re-creates a group/user matching HOST_UID/HOST_GID (defaults 1000/1000)
# and drops privileges for the command, so files the container writes into
# the bind-mounted repo are owned by the host user instead of root.
# Run with HOST_UID=0 (e.g. HOST_UID=0 docker compose run --rm dev ...) to
# execute as root — needed for `rustup toolchain install` and similar
# writes to RUSTUP_HOME.
set -eu

HOST_UID="${HOST_UID:-1000}"
HOST_GID="${HOST_GID:-1000}"

if ! getent group "$HOST_GID" >/dev/null 2>&1; then
    groupadd -g "$HOST_GID" dev
fi
if ! getent passwd "$HOST_UID" >/dev/null 2>&1; then
    useradd -M -u "$HOST_UID" -g "$HOST_GID" -d /home/dev -s /bin/bash dev
fi

DEV_USER="$(getent passwd "$HOST_UID" | cut -d: -f1)"
DEV_HOME="$(getent passwd "$HOST_UID" | cut -d: -f6)"

# cargo locks and writes inside CARGO_HOME (package cache, registry); the
# named-volume caches mounted under it must stay writable by the runtime
# user. Only re-chown when the top level is not already ours, so steady
# state starts stay fast.
if [ "$(stat -c %u /usr/local/cargo)" != "$HOST_UID" ]; then
    chown -R "$HOST_UID:$HOST_GID" /usr/local/cargo
fi
mkdir -p "$DEV_HOME/.cargo" /work/target
chown "$HOST_UID:$HOST_GID" "$DEV_HOME" "$DEV_HOME/.cargo" /work/target

# The repo is bind-mounted from the host; only an ownership mismatch
# (root-run or differing host user) would otherwise trip git's checks.
git config --system --replace-all safe.directory /work

export HOME="$DEV_HOME"
export USER="$DEV_USER"
export LOGNAME="$DEV_USER"

cd /work
if [ "$#" -eq 0 ]; then
    set -- bash
fi
if [ "$HOST_UID" = "0" ]; then
    exec "$@"
fi
exec gosu "$HOST_UID:$HOST_GID" "$@"
