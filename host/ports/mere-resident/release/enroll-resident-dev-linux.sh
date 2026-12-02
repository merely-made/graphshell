#!/bin/bash
# Copyright 2026 Mark Alan Boykin
# SPDX-License-Identifier: MPL-2.0
# List the installed resident's development product with this host's Luggage
# dispatcher (Graphshell long-runs L5, D38 to D40). Run once as the target
# administrator, after Dramatis's redirect-fleet-updater.sh moved the update
# account to the dispatcher. The staged directory holds SHA256SUMS,
# djinn-resident-upgrade (built on this host), upgrade.json and
# djinn-resident-dev.json (its publisher key is the development key, D36).

set -euo pipefail
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
umask 077

fail() { printf '%s\n' "$*" >&2; exit 1; }

[ "$(id -u)" = 0 ] || fail 'Run as the target administrator.'
[ "$#" = 2 ] || fail 'usage: enroll-resident-dev-linux.sh STAGED_DIRECTORY CHECKSUM_LIST_SHA256'
bundle=$1
checksum_sha=$2
[[ $bundle = /* && $checksum_sha =~ ^[0-9a-f]{64}$ ]] || fail 'Invalid bundle path or checksum digest.'

user=djinn-updates
receiver=/usr/local/libexec/luggage-ssh-update
products=/etc/luggage/products.d
product=djinn-resident-dev
policy=$products/$product.json
adapter=/usr/local/libexec/djinn-resident-upgrade
config_dir=/etc/djinn-resident
config=$config_dir/upgrade.json
state=/var/lib/djinn-resident-upgrade
feed_root=/var/lib/luggage/$product
feed=$feed_root/feed

for path in "$policy" "$adapter" "$config_dir" "$state" "$feed_root"; do
    [ ! -e "$path" ] && [ ! -L "$path" ] || fail "Review the existing installation at $path."
done
[ -d "$products" ] && [ ! -L "$products" ] && [ "$(stat -c %u -- "$products")" = 0 ] ||
    fail 'Move the update account to the dispatcher first (redirect-fleet-updater.sh).'
sshd -T -C "user=$user,host=localhost,addr=127.0.0.1" |
    grep -Fxi "forcecommand /usr/bin/sudo -n $receiver --policies $products --default djinn" >/dev/null ||
    fail "The $user account does not run the dispatcher."

private=$(mktemp -d /run/djinn-resident-enroll.XXXXXXXX)
installed=()
directories=()
cleanup() {
    status=$?
    trap - EXIT
    if [ "$status" -ne 0 ]; then
        for p in "${installed[@]}"; do rm -f -- "$p"; done
        # The adapter's running-version may have made its lock file.
        if [[ " ${directories[*]} " = *" $state "* ]]; then rm -f -- "$state/lock"; fi
        for ((i=${#directories[@]}-1; i>=0; i--)); do rmdir -- "${directories[i]}" || true; done
    fi
    rm -rf -- "$private"
    exit "$status"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

files=(djinn-resident-upgrade djinn-resident-dev.json upgrade.json)
for p in SHA256SUMS "${files[@]}"; do install -m 0600 -- "$bundle/$p" "$private/$p"; done
cd "$private"
printf '%s  SHA256SUMS\n' "$checksum_sha" | sha256sum --check --status
sha256sum --check --strict --status SHA256SUMS
for p in "${files[@]}"; do
    grep -Eq "^[a-f0-9]{64}  ${p//./[.]}$" SHA256SUMS || fail "Missing pinned file $p."
done
read_field() { python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$1" "$2"; }
owner=$(read_field upgrade.json owner)
binary=$(read_field upgrade.json binary)
baseline=$(read_field upgrade.json baseline_sha256)
[[ $owner =~ ^[a-z_][a-z0-9_-]*$ ]] || fail 'Invalid resident owner.'
getent passwd "$owner" >/dev/null || fail "No account $owner."
[[ $baseline =~ ^[0-9a-f]{64}$ ]] || fail 'Invalid baseline digest.'
[ -f "$binary" ] && [ ! -L "$binary" ] && [ "$(stat -c %U -- "$binary")" = "$owner" ] ||
    fail "Expected the owner's resident binary at $binary."
printf '%s  %s\n' "$baseline" "$binary" | sha256sum --check --status ||
    fail 'The installed resident is not the baseline named in upgrade.json.'
[ "$(read_field djinn-resident-dev.json installer)" = "$adapter" ] || fail 'The policy names another installer.'
[ "$(read_field djinn-resident-dev.json feed)" = "$feed" ] || fail 'The policy names another feed.'

create_dir() {
    install -d -o root -g root -m "$2" -- "$1"
    directories+=("$1")
}
put() {
    installed+=("$3")
    install -o root -g root -m "$1" -- "$2" "$3"
}
create_dir "$config_dir" 0755
create_dir "$state" 0700
create_dir "$feed_root" 0755
create_dir "$feed" 0755
put 0755 djinn-resident-upgrade "$adapter"
put 0644 upgrade.json "$config"
put 0644 djinn-resident-dev.json "$policy"
if command -v restorecon >/dev/null; then restorecon "${installed[@]}" "${directories[@]}"; fi

# The adapter reads the running resident: its unit, status and the agent.
version=$("$adapter" running-version)
printf 'Listed %s with the Luggage dispatcher; the resident reports %s.\n' "$product" "$version"
