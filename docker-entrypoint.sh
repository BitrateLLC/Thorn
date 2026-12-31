#!/bin/sh
# Starts the panel as the unprivileged user `thorn` (10001). The container itself starts as
# root only to take over volumes written by images that ran the panel as root. With
# `--user`, nothing is changed and the volume has to be writable for that user.
set -eu

panel=/usr/local/bin/thorn-panel
user=10001

if [ "$(id -u)" != 0 ]; then
    exec "$panel" "$@"
fi

# -h: never follow a link out of the volume.
if [ -n "$(find /data \( ! -user "$user" -o ! -group "$user" \) -print -quit)" ]; then
    chown -Rh "$user:$user" /data ||
        echo "thorn: could not make user $user the owner of /data; the panel may fail to write there" >&2
fi

as_thorn() {
    setpriv --reuid="$user" --regid="$user" --clear-groups --no-new-privs "$@"
}

# Paths set outside /data are not ours to change.
if [ "${THORN_DB_TYPE:-sqlite}" = sqlite ]; then
    db=${THORN_DB_PATH:-/data/thorn.db}
    dirs=$(dirname "$db")
else
    dirs=
fi
for dir in "$dirs" "${THORN_LOG_DIR:-}"; do
    if [ -n "$dir" ] && [ -d "$dir" ] && ! as_thorn test -w "$dir"; then
        echo "thorn: $dir is not writable for user $user; give that user access to it or move it under /data" >&2
    fi
done

exec setpriv --reuid="$user" --regid="$user" --clear-groups --no-new-privs "$panel" "$@"
