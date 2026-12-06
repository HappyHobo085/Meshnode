#!/bin/sh
set -e

UNIT=meshnode.service

case "$1" in
  0 | remove) action=remove ;;
  *) action=other ;;
esac

if [ "$action" != remove ] || ! command -v systemctl >/dev/null 2>&1; then
  exit 0
fi

if [ -d /run/systemd/system ]; then
  systemctl disable --now "$UNIT" || true
else
  systemctl disable "$UNIT" || true
fi

exit 0
